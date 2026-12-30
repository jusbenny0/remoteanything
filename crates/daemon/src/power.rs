//! Locks the session or asks logind to change the power state, now or later.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use remoteanything_protocol::computer::{PowerState, Scheduled};
use remoteanything_protocol::message::{ErrorCode, Permission, PowerAction, PowerReport};
use tokio::sync::watch;
use tokio::time::Instant;
use zbus::zvariant::OwnedObjectPath;

use crate::app::{App, Caller};
use crate::brightness;
use crate::error::Failure;
use crate::process;
use crate::remotes::on_path;

const EVERY: [PowerAction; 7] = [
    PowerAction::Lock,
    PowerAction::ScreenOff,
    PowerAction::LogOut,
    PowerAction::Suspend,
    PowerAction::Hibernate,
    PowerAction::Reboot,
    PowerAction::PowerOff,
];

async fn system_bus() -> Result<zbus::Connection, Failure> {
    let bus = zbus::connection::Builder::system().map_err(Failure::unavailable)?;
    let bus = bus.method_timeout(Duration::from_secs(5)).build().await;
    bus.map_err(|e| Failure::unavailable(format!("no system bus: {e}")))
}

pub async fn run(action: PowerAction, dry_run: bool) -> Result<PowerReport, Failure> {
    if matches!(action, PowerAction::LogOut | PowerAction::ScreenOff) {
        plasma(action, dry_run).await?;
        return Ok(PowerReport { action, performed: !dry_run, allowed: "yes".into() });
    }
    let bus = system_bus().await?;
    let manager = zbus::Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .map_err(Failure::unavailable)?;
    let method = match action {
        PowerAction::Lock => {
            let session = session(&manager).await?;
            if !dry_run {
                bus.call_method(
                    Some("org.freedesktop.login1"),
                    session.as_str(),
                    Some("org.freedesktop.login1.Session"),
                    "Lock",
                    &(),
                )
                .await
                .map_err(Failure::failed)?;
            }
            return Ok(PowerReport { action, performed: !dry_run, allowed: "yes".into() });
        }
        PowerAction::Suspend => "Suspend",
        PowerAction::Hibernate => "Hibernate",
        PowerAction::Reboot => "Reboot",
        PowerAction::PowerOff => "PowerOff",
        PowerAction::LogOut | PowerAction::ScreenOff => unreachable!("handled above"),
    };
    let allowed: String = manager.call(format!("Can{method}"), &()).await.map_err(Failure::unavailable)?;
    if !dry_run {
        if allowed != "yes" {
            return Err(Failure::unavailable(format!("the system does not allow {method}: {allowed}")));
        }
        // `false`: never wait for a password dialog nobody may see.
        let _: () = manager.call(method, &(false,)).await.map_err(Failure::failed)?;
    }
    Ok(PowerReport { action, performed: !dry_run, allowed })
}

/// What only the desktop can do. Written for KDE Plasma so far.
async fn plasma(action: PowerAction, dry_run: bool) -> Result<(), Failure> {
    let bus = brightness::session_bus().await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.map_err(Failure::unavailable)?;
    let runs = async |name: &'static str| {
        let name = zbus::names::BusName::from_static_str(name).expect("a valid name");
        dbus.name_has_owner(name).await.unwrap_or(false)
    };
    if action == PowerAction::LogOut {
        // Started on demand, so the session manager tells whether it works.
        if !runs("org.kde.ksmserver").await {
            return Err(Failure::unavailable("logging out needs KDE Plasma"));
        }
        if !dry_run {
            let name = Some("org.kde.Shutdown");
            bus.call_method(name, "/Shutdown", name, "logout", &()).await.map_err(Failure::failed)?;
        }
        return Ok(());
    }
    if !runs("org.kde.KWin").await {
        return Err(Failure::unavailable("turning the screen off needs KDE Plasma"));
    }
    screen_off("kscreen-doctor", dry_run).await
}

/// A dry run only looks for the program: it knows no harmless option that every
/// version accepts.
async fn screen_off(program: &str, dry_run: bool) -> Result<(), Failure> {
    if !on_path(program) {
        return Err(Failure::unavailable(format!("turning the screen off needs {program}")));
    }
    if !dry_run {
        process::run(&[program, "--dpms", "off"], Duration::from_secs(5)).await?;
    }
    Ok(())
}

pub async fn set_panel(name: &str, value: u32) -> Result<(), Failure> {
    let bus = system_bus().await?;
    let service = Some("org.freedesktop.login1");
    let path = "/org/freedesktop/login1/session/auto";
    let args = ("backlight", name, value);
    let interface = Some("org.freedesktop.login1.Session");
    bus.call_method(service, path, interface, "SetBrightness", &args).await.map_err(Failure::failed)?;
    Ok(())
}

struct Plan {
    id: u64,
    action: PowerAction,
    at: Instant,
    /// Who wanted it. Empty for an assistant.
    device: String,
    task: tokio::task::AbortHandle,
}

/// What happens later, at most one thing. It is forgotten when the agent ends,
/// and time in which the computer sleeps does not count.
pub struct Later {
    plan: Mutex<Option<Plan>>,
    next: AtomicU64,
    /// Tells those who watch.
    changed: watch::Sender<()>,
}

impl Default for Later {
    fn default() -> Later {
        Later { plan: Mutex::default(), next: AtomicU64::new(1), changed: watch::channel(()).0 }
    }
}

impl Later {
    fn scheduled(&self) -> Option<Scheduled> {
        let plan = self.plan.lock().unwrap();
        let left = |p: &Plan| p.at.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u32;
        plan.as_ref().map(|p| Scheduled { action: p.action, in_s: left(p) })
    }

    pub fn cancel(&self) {
        self.drop_if(|_| true);
    }

    /// The device was removed or has other permissions now.
    pub fn stop(&self, device: &str) {
        self.drop_if(|p| p.device == device);
    }

    /// The time of a plan has come. False if another one has replaced it just
    /// now: that one stays, and the old one must not happen.
    fn due(&self, id: u64) -> bool {
        let due = self.plan.lock().unwrap().take_if(|p| p.id == id).is_some();
        if due {
            self.changed.send_replace(());
        }
        due
    }

    fn drop_if(&self, fits: impl Fn(&Plan) -> bool) {
        if let Some(plan) = self.plan.lock().unwrap().take_if(|p| fits(p)) {
            plan.task.abort();
            self.changed.send_replace(());
        }
    }

    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }
}

impl App {
    pub async fn power_state(&self) -> PowerState {
        let checks = EVERY.map(async |action| {
            let answer = run(action, true).await;
            answer.is_ok_and(|r| r.allowed == "yes").then_some(action)
        });
        let actions = futures_util::future::join_all(checks).await;
        PowerState {
            actions: actions.into_iter().flatten().collect(),
            scheduled: self.later.scheduled(),
            brightness: brightness::get().await.ok(),
        }
    }

    pub async fn schedule(
        self: &Arc<Self>,
        caller: &Caller,
        action: PowerAction,
        after_s: u32,
    ) -> Result<(), Failure> {
        // Better to hear now that it is not possible.
        let allowed = run(action, true).await?.allowed;
        if allowed != "yes" {
            return Err(Failure::unavailable(format!("the system does not allow this: {allowed}")));
        }
        let at = Instant::now() + Duration::from_secs(after_s.into());
        let (app, caller) = (Arc::downgrade(self), caller.clone());
        let device = caller.device.clone();
        let id = self.later.next.fetch_add(1, Ordering::Relaxed);
        let mut plan = self.later.plan.lock().unwrap();
        // It waits for this lock, so it cannot come before its plan.
        let task = tokio::spawn(async move {
            tokio::time::sleep_until(at).await;
            let Some(app) = app.upgrade() else { return };
            if !app.later.due(id) {
                return;
            }
            // From here on nothing cancels it.
            let known = app.devices.get(&caller.device);
            let may = known.is_some_and(|d| d.permissions.contains(&Permission::Power));
            let result = if may || caller.device.is_empty() {
                run(action, app.config.power_dry_run).await
            } else {
                Err(Failure::new(ErrorCode::Forbidden, "the device may not do this any more"))
            };
            app.record_power(&caller, action, std::time::Instant::now(), &result);
        });
        let new = Plan { id, action, at, device, task: task.abort_handle() };
        if let Some(old) = plan.replace(new) {
            old.task.abort();
        }
        drop(plan);
        self.later.changed.send_replace(());
        Ok(())
    }
}

/// The graphical session of this user. The daemon itself runs outside of it.
async fn session(manager: &zbus::Proxy<'_>) -> Result<OwnedObjectPath, Failure> {
    manager
        .call("GetSession", &("auto",))
        .await
        .map_err(|e| Failure::unavailable(format!("no graphical session: {e}")))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[tokio::test]
    async fn looking_for_the_screen_switch_does_not_start_it() {
        let dir = tempfile::tempdir().unwrap();
        let (tool, log) = (dir.path().join("tool"), dir.path().join("log"));
        let text = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\n[ \"$1\" != --version ] || {{ echo 'Unknown option' >&2; exit 1; }}\n",
            log.display()
        );
        std::fs::write(&tool, text).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tool = tool.to_str().unwrap();
        screen_off(tool, true).await.unwrap();
        assert!(!log.exists());
        screen_off(tool, false).await.unwrap();
        assert_eq!(std::fs::read_to_string(log).unwrap(), "--dpms off\n");
        let missing = screen_off("remoteanything-no-such-tool", true).await;
        assert_eq!(missing.unwrap_err().code, ErrorCode::Unavailable);
    }

    #[tokio::test(start_paused = true)]
    async fn one_plan_at_a_time() {
        let later = Later::default();
        let plan = |device: &str, s| Plan {
            id: s,
            action: PowerAction::Suspend,
            at: Instant::now() + Duration::from_secs(s),
            device: device.into(),
            task: tokio::spawn(std::future::pending::<()>()).abort_handle(),
        };
        let mut changes = later.changes();
        *later.plan.lock().unwrap() = Some(plan("a", 60));
        tokio::time::advance(Duration::from_millis(10_500)).await;
        assert_eq!(later.scheduled(), Some(Scheduled { action: PowerAction::Suspend, in_s: 50 }));
        later.stop("b");
        assert!(later.scheduled().is_some() && !changes.has_changed().unwrap());
        later.stop("a");
        assert!(later.scheduled().is_none() && changes.has_changed().unwrap());
        changes.mark_unchanged();
        later.cancel();
        assert!(!changes.has_changed().unwrap());

        // The timer of the first one had already gone off when it was replaced.
        *later.plan.lock().unwrap() = Some(plan("a", 1));
        *later.plan.lock().unwrap() = Some(plan("a", 2));
        assert!(!later.due(1) && later.scheduled().is_some());
        assert!(later.due(2) && later.scheduled().is_none());
    }
}
