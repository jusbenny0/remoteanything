//! Windows and virtual desktops of KDE Plasma.
//!
//! Wayland tells no program about the windows of others, but KWin runs small
//! scripts that see them. One of them reports every change over D-Bus; short
//! ones carry out what a client asks for.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use remoteanything_protocol::computer::{Desktop, Monitor, WindowAction};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, watch};
use zbus::names::UniqueName;

use crate::error::Failure;
use crate::files;

const KWIN: &str = "org.kde.KWin";
const SCRIPT: &str = include_str!("windows.js");
const PATIENCE: Duration = Duration::from_secs(3);

/// A window as KWin describes it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Window {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Desktop file ID, often empty or different from the installed file.
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub window_class: String,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    #[serde(default)]
    pub desktops: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Windows {
    pub windows: Vec<Window>,
    pub desktops: Vec<Desktop>,
    #[serde(default)]
    pub monitors: Vec<Monitor>,
    /// What gets the keys. It may be a window that is in no list, such as a
    /// running presentation.
    #[serde(default)]
    pub front: Option<Front>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Front {
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub window_class: String,
}

/// The last report, or why there is none.
pub type Report = Result<Arc<Windows>, String>;

struct Attached {
    bus: zbus::Connection,
    /// Ends when KWin does.
    alive: tokio::task::JoinHandle<()>,
}

pub struct Desk {
    /// Name of the scripts, so that a restarted agent replaces its old one.
    name: String,
    dir: PathBuf,
    attached: Mutex<Option<Attached>>,
    report: watch::Sender<Report>,
    done: watch::Sender<(u64, bool)>,
    /// Without KWin, the report is what a test says.
    #[cfg(test)]
    pretends: bool,
}

/// Receives what the scripts send. Only KWin may.
struct Receiver {
    kwin: UniqueName<'static>,
    report: watch::Sender<Report>,
    done: watch::Sender<(u64, bool)>,
}

#[zbus::interface(name = "io.github.remoteanything.Windows")]
impl Receiver {
    async fn report(&self, #[zbus(header)] header: zbus::message::Header<'_>, json: &str) {
        if header.sender() != Some(&self.kwin) {
            return;
        }
        let new = serde_json::from_str(json).map(Arc::new).map_err(|e| format!("KWin sent nonsense: {e}"));
        self.report.send_if_modified(|old| {
            let changed = *old != new;
            *old = new;
            changed
        });
    }

    async fn done(&self, #[zbus(header)] header: zbus::message::Header<'_>, number: &str, found: bool) {
        if header.sender() == Some(&self.kwin) {
            self.done.send_replace((number.parse().unwrap_or_default(), found));
        }
    }
}

impl Desk {
    pub fn new(runtime: &Path) -> Desk {
        let hash = Sha256::digest(runtime.as_os_str().as_encoded_bytes());
        Desk {
            name: format!("remoteanything-{:02x}{:02x}{:02x}{:02x}", hash[0], hash[1], hash[2], hash[3]),
            dir: runtime.to_path_buf(),
            attached: Mutex::default(),
            report: watch::Sender::new(Err("KWin has not answered yet".into())),
            done: watch::Sender::default(),
            #[cfg(test)]
            pretends: false,
        }
    }

    #[cfg(test)]
    pub fn pretend(&mut self, windows: Windows) {
        self.pretends = true;
        let _ = self.report.send_replace(Ok(Arc::new(windows)));
    }

    /// The windows now, and every change after that.
    pub async fn watch(&self) -> Result<watch::Receiver<Report>, Failure> {
        #[cfg(test)]
        if self.pretends {
            return Ok(self.report.subscribe());
        }
        drop(self.attach().await?);
        Ok(self.report.subscribe())
    }

    pub async fn now(&self) -> Result<Arc<Windows>, Failure> {
        let receiver = self.watch().await?;
        let report = receiver.borrow().clone();
        report.map_err(Failure::unavailable)
    }

    /// The last report, without asking or waiting.
    pub fn last(&self) -> Report {
        self.report.borrow().clone()
    }

    /// Whether this desktop can tell about its windows at all.
    pub async fn is_offered(&self) -> bool {
        #[cfg(test)]
        if self.pretends {
            return true;
        }
        if self.attached.lock().await.as_ref().is_some_and(|a| !a.alive.is_finished()) {
            return true;
        }
        let owner = async {
            let bus = zbus::Connection::session().await?;
            zbus::fdo::DBusProxy::new(&bus)
                .await?
                .name_has_owner(KWIN.try_into()?)
                .await
                .map_err(zbus::Error::from)
        };
        // Whoever does not answer in time may still be there.
        !matches!(tokio::time::timeout(PATIENCE, owner).await, Ok(Ok(false)))
    }

    async fn attach(&self) -> Result<tokio::sync::MutexGuard<'_, Option<Attached>>, Failure> {
        let mut attached = self.attached.lock().await;
        if attached.as_ref().is_some_and(|a| !a.alive.is_finished()) {
            return Ok(attached);
        }
        *attached = None;
        let new = tokio::time::timeout(PATIENCE * 2, self.start()).await;
        let new = new.map_err(|_| Failure::unavailable("KWin does not answer"))??;
        *attached = Some(new);
        Ok(attached)
    }

    async fn start(&self) -> Result<Attached, Failure> {
        let missing = |e: zbus::Error| Failure::unavailable(format!("windows need KDE Plasma: {e}"));
        let bus = zbus::connection::Builder::session()
            .map_err(missing)?
            .method_timeout(PATIENCE)
            .build()
            .await
            .map_err(missing)?;
        let names = zbus::fdo::DBusProxy::new(&bus).await.map_err(missing)?;
        let mut owners = names.receive_name_owner_changed_with_args(&[(0, KWIN)]).await.map_err(missing)?;
        let kwin = names.get_name_owner(KWIN.try_into().expect("a name")).await;
        let kwin = kwin.map_err(|e| missing(e.into()))?.to_owned();

        let _ = self.report.send_replace(Err("KWin has not answered yet".into()));
        let mut reports = self.report.subscribe();
        let receiver = Receiver { kwin: kwin.into(), report: self.report.clone(), done: self.done.clone() };
        bus.object_server().at("/windows", receiver).await.map_err(missing)?;
        let own = bus.unique_name().map(|n| n.to_string()).unwrap_or_default();
        self.load(&bus, &self.name, &SCRIPT.replace("SERVICE", &own)).await?;
        let first = tokio::time::timeout(PATIENCE, reports.wait_for(Result::is_ok)).await;
        if !matches!(first, Ok(Ok(_))) {
            return Err(Failure::unavailable("KWin does not run the script that reports windows"));
        }
        let report = self.report.clone();
        let alive = tokio::spawn(async move {
            owners.next().await;
            let _ = report.send_replace(Err("KWin has ended".into()));
        });
        Ok(Attached { bus, alive })
    }

    /// Runs a script in KWin, instead of an earlier one with this name.
    async fn load(&self, bus: &zbus::Connection, name: &str, script: &str) -> Result<(), Failure> {
        let path = self.dir.join(format!("{name}.js"));
        files::write_private(&path, script.as_bytes()).map_err(Failure::failed)?;
        let scripting = proxy(bus, "/Scripting", "org.kde.kwin.Scripting").await?;
        let _: bool = scripting.call("unloadScript", &(name,)).await.map_err(Failure::unavailable)?;
        let path =
            path.to_str().ok_or_else(|| Failure::failed("the runtime directory has a strange name"))?;
        let id: i32 = scripting.call("loadScript", &(path, name)).await.map_err(Failure::unavailable)?;
        if id < 0 {
            return Err(Failure::unavailable("KWin refused the script"));
        }
        let script = proxy(bus, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script").await?;
        script.call("run", &()).await.map_err(Failure::unavailable)
    }

    pub async fn control(&self, window: &str, action: WindowAction) -> Result<(), Failure> {
        let step = match action {
            WindowAction::Focus => {
                "if (w.desktops.length && !w.desktops.includes(workspace.currentDesktop)) \
                     workspace.currentDesktop = w.desktops[0]; \
                 w.minimized = false; workspace.activeWindow = w;"
            }
            WindowAction::Close => "w.closeWindow();",
            WindowAction::Minimize => "w.minimized = true;",
            WindowAction::Maximize => "const on = w.maximizeMode !== 3; w.setMaximize(on, on);",
            WindowAction::Fullscreen => "w.fullScreen = !w.fullScreen;",
        };
        self.act("workspace.windowList().find((w) => String(w.internalId) === ID)", window, step).await
    }

    pub async fn switch(&self, desktop: &str) -> Result<(), Failure> {
        self.act("workspace.desktops.find((d) => d.id === ID)", desktop, "workspace.currentDesktop = w;")
            .await
    }

    /// Finds something by its ID and does one thing with it.
    async fn act(&self, find: &str, id: &str, step: &str) -> Result<(), Failure> {
        // They become part of a program.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || "{}-".contains(c)) {
            return Err(Failure::not_found(format!("nothing has the ID {id:?}")));
        }
        // Held until the end: one script at a time.
        let attached = self.attach().await?;
        let bus = &attached.as_ref().expect("attached before").bus;
        let number = self.done.borrow().0 + 1;
        let own = bus.unique_name().map(|n| n.to_string()).unwrap_or_default();
        let find = find.replace("ID", &format!("\"{id}\""));
        let script = format!(
            "const w = {find};\nif (w) {{ {step} }}\n\
             callDBus(\"{own}\", \"/windows\", \"io.github.remoteanything.Windows\", \"Done\", \"{number}\", !!w);\n"
        );
        let mut done = self.done.subscribe();
        let name = format!("{}-action", self.name);
        self.load(bus, &name, &script).await?;
        let answer = tokio::time::timeout(PATIENCE, done.wait_for(|d| d.0 == number)).await;
        let found = answer.map(|d| d.is_ok_and(|d| d.1));
        unload(bus, &name).await;
        match found {
            Ok(true) => Ok(()),
            Ok(false) => Err(Failure::not_found("this window or desktop is gone")),
            Err(_) => Err(Failure::failed("KWin did not do it in time")),
        }
    }

    /// Leaves nothing behind in KWin.
    pub async fn close(&self) {
        if let Some(attached) = self.attached.lock().await.take() {
            unload(&attached.bus, &self.name).await;
            attached.alive.abort();
        }
    }
}

async fn unload(bus: &zbus::Connection, name: &str) {
    if let Ok(scripting) = proxy(bus, "/Scripting", "org.kde.kwin.Scripting").await {
        let _: Result<bool, _> = scripting.call("unloadScript", &(name,)).await;
    }
}

async fn proxy<'a>(bus: &zbus::Connection, path: &str, interface: &str) -> Result<zbus::Proxy<'a>, Failure> {
    zbus::Proxy::new(bus, KWIN, path.to_string(), interface.to_string()).await.map_err(Failure::unavailable)
}

/// Whether an application, named by its desktop file ID or window class, owns
/// a window that says this about itself.
pub fn belongs(own: [&str; 2], app: &str) -> bool {
    !app.is_empty() && own.iter().any(|own| own.eq_ignore_ascii_case(app) || is_snap_of(own, app))
}

/// Snap calls Firefox `firefox_firefox`.
pub fn is_snap_of(id: &str, app: &str) -> bool {
    id.split_once('_').is_some_and(|(snap, name)| snap == name && name.eq_ignore_ascii_case(app))
}

impl Window {
    pub fn names(&self) -> [&str; 2] {
        [&self.app, &self.window_class]
    }

    pub fn belongs_to(&self, app: &str) -> bool {
        belongs(self.names(), app)
    }
}

impl Front {
    pub fn names(&self) -> [&str; 2] {
        [&self.app, &self.window_class]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reports() {
        let json = r#"{"windows":[{"id":"{a-1}","title":"T","app":"org.kde.kate","window_class":"kate",
            "active":true,"minimized":false,"maximized":false,"fullscreen":false,"desktops":["d"]}],
            "desktops":[{"id":"d","name":"One","active":true}]}"#;
        let report: Windows = serde_json::from_str(json).unwrap();
        let window = &report.windows[0];
        assert!(window.belongs_to("org.kde.kate") && window.belongs_to("Kate"));
        assert!(!window.belongs_to("") && !window.belongs_to("kde"));
    }

    #[tokio::test]
    async fn ids_cannot_become_part_of_the_program() {
        let desk = Desk::new(Path::new("/nonexistent"));
        for id in ["", "\" + x + \"", "a b", "a;b", "a\nb"] {
            let e = desk.control(id, WindowAction::Close).await.unwrap_err();
            assert_eq!(e.code, remoteanything_protocol::message::ErrorCode::NotFound, "{id:?}");
        }
    }
}
