//! Changes the power state, now or later.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use remoteanything_protocol::computer::{PowerState, Scheduled};
use remoteanything_protocol::message::{ErrorCode, Permission, PowerAction};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::app::{App, Caller};
use crate::brightness;
use crate::error::Failure;
pub use crate::sys::power::run;

const EVERY: [PowerAction; 7] = [
    PowerAction::Lock,
    PowerAction::ScreenOff,
    PowerAction::LogOut,
    PowerAction::Suspend,
    PowerAction::Hibernate,
    PowerAction::Reboot,
    PowerAction::PowerOff,
];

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
    /// Last known screen brightness, kept across slow reads until an error clears it.
    brightness: Mutex<Option<f64>>,
    /// Tells those who watch.
    changed: watch::Sender<()>,
}

impl Default for Later {
    fn default() -> Later {
        Later {
            plan: Mutex::default(),
            next: AtomicU64::new(1),
            brightness: Mutex::default(),
            changed: watch::channel(()).0,
        }
    }
}

impl Later {
    pub(crate) fn scheduled(&self) -> Option<Scheduled> {
        let plan = self.plan.lock().unwrap();
        let left = |p: &Plan| p.at.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u32;
        plan.as_ref().map(|p| Scheduled { action: p.action, in_s: left(p) })
    }

    pub(crate) fn brightness(&self) -> Option<f64> {
        *self.brightness.lock().unwrap()
    }

    pub(crate) fn set_brightness(&self, value: Option<f64>) {
        *self.brightness.lock().unwrap() = value;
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

/// How long `power_state` waits for a slow brightness check before returning actions.
pub(crate) const BRIGHTNESS_WAIT: Duration = Duration::from_millis(200);

pub(crate) async fn available_actions() -> Vec<PowerAction> {
    let checks = EVERY.map(async |action| {
        let answer = run(action, true).await;
        answer.is_ok_and(|r| r.allowed == "yes").then_some(action)
    });
    futures_util::future::join_all(checks).await.into_iter().flatten().collect()
}

impl App {
    pub async fn power_state(&self) -> PowerState {
        self.power_state_from(available_actions(), brightness::get()).await
    }

    pub(crate) fn take_brightness(&self, outcome: Result<f64, Failure>) -> Option<f64> {
        let value = outcome.ok();
        self.later.set_brightness(value);
        value
    }

    pub(crate) async fn power_state_from(
        &self,
        actions: impl Future<Output = Vec<PowerAction>>,
        brightness: impl Future<Output = Result<f64, Failure>>,
    ) -> PowerState {
        let (actions, brightness) = tokio::join!(actions, async {
            match tokio::time::timeout(BRIGHTNESS_WAIT, brightness).await {
                Ok(outcome) => self.take_brightness(outcome),
                Err(_) => self.later.brightness(),
            }
        });
        PowerState { actions, scheduled: self.later.scheduled(), brightness }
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[tokio::test(start_paused = true)]
    async fn slow_brightness_does_not_hold_up_actions() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = crate::files::Dirs::new(Some(dir.path())).unwrap();
        let no_input = crate::input::InputHandle::start(Box::new(|| Err("none".into())));
        let app = App::new(&dirs, crate::config::Config::default(), no_input).unwrap();
        let actions = async { vec![PowerAction::Lock, PowerAction::PowerOff] };
        let slow_brightness = async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(0.5)
        };
        let state =
            tokio::time::timeout(Duration::from_millis(500), app.power_state_from(actions, slow_brightness))
                .await
                .expect("power_state timed out waiting for slow brightness");
        assert_eq!(state.actions, vec![PowerAction::Lock, PowerAction::PowerOff]);
        assert_eq!(state.brightness, None);
    }
}
