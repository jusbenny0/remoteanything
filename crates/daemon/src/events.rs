//! What a client sees of the desktop, and telling it when that changes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use remoteanything_protocol::computer::{self, Active};
use remoteanything_protocol::handshake::encode;
use remoteanything_protocol::message::{Permission, Reply, ServerMessage, Topic};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinSet;

use crate::app::{App, Caller, missing, missing_feature};
use crate::apps::{self, Applications};
use crate::error::Failure;
use crate::windows::{Window, Windows};

/// Shortest time between two events of one topic.
const PACE: Duration = Duration::from_millis(100);
/// How long the list of applications is good enough for naming windows.
const FRESH: Duration = Duration::from_secs(60);

/// Applications as they were a moment ago.
#[derive(Default)]
pub struct Known(Mutex<Option<(Instant, Arc<Applications>)>>);

impl Known {
    async fn get(&self) -> Arc<Applications> {
        let mut known = self.0.lock().await;
        if let Some((read, apps)) = &*known
            && read.elapsed() < FRESH
        {
            return apps.clone();
        }
        let apps = Arc::new(tokio::task::spawn_blocking(apps::installed).await.unwrap_or_default());
        *known = Some((Instant::now(), apps.clone()));
        apps
    }
}

/// ID of the installed application that owns a window.
fn owner<'a>(window: &'a Window, known: &'a Applications) -> Option<&'a str> {
    if known.contains_key(&window.app) {
        return Some(&window.app);
    }
    let fits = |(id, app): &(&String, &apps::Application)| {
        window.belongs_to(id) || window.belongs_to(&app.window_class)
    };
    known.iter().find(fits).map(|(id, _)| id.as_str())
}

fn describe(window: &Window, known: &Applications, secret: &str) -> computer::Window {
    let app = owner(window, known);
    let installed = app.and_then(|id| known.get(id));
    let icon = installed.filter(|i| !i.icon.is_empty()).and(app);
    computer::Window {
        id: window.id.clone(),
        title: window.title.clone(),
        app: app.map(str::to_string).or_else(|| Some(window.app.clone()).filter(|a| !a.is_empty())),
        app_name: installed.map(|i| i.name.clone()),
        icon_url: icon.map(|id| format!("/t/{secret}/app/{id}")),
        active: window.active,
        minimized: window.minimized,
        maximized: window.maximized,
        fullscreen: window.fullscreen,
        desktops: window.desktops.clone(),
    }
}

impl App {
    pub async fn windows(&self, caller: &Caller, now: &Windows) -> computer::Windows {
        let (known, secret) = (self.known.get().await, encode(&caller.secret));
        computer::Windows {
            windows: now.windows.iter().map(|w| describe(w, &known, &secret)).collect(),
            desktops: now.desktops.clone(),
        }
    }

    pub async fn active(&self, caller: &Caller, now: &Windows) -> Active {
        let Some(window) = now.windows.iter().find(|w| w.active) else { return Active::default() };
        let known = self.known.get().await;
        let app = owner(window, &known);
        let fits = |wanted: &String| window.belongs_to(wanted) || app == Some(wanted);
        let remotes = self.remotes.list().into_iter().filter(|r| r.apps.iter().any(fits)).map(|r| r.id);
        Active { remotes: remotes.collect(), window: Some(describe(window, &known, &encode(&caller.secret))) }
    }

    /// Brings the last used window of an application to the front, or starts it
    /// if the caller may do that too.
    pub async fn focus(&self, caller: &Caller, app: &str) -> Result<(), Failure> {
        let (now, known) = (self.desk.now().await?, self.known.get().await);
        let mine = |w: &&Window| w.belongs_to(app) || owner(w, &known) == Some(app);
        match now.windows.iter().find(mine) {
            Some(w) => self.desk.control(&w.id, computer::WindowAction::Focus).await,
            None if caller.permissions.contains(&Permission::Launch) => apps::launch(app).await,
            None => Err(missing(Permission::Launch)),
        }
    }

    /// Starts reporting these topics. Dropping the result ends it.
    pub async fn observe(
        self: &Arc<Self>,
        caller: &Caller,
        topics: Vec<Topic>,
        out: mpsc::Sender<ServerMessage>,
    ) -> Result<JoinSet<()>, Failure> {
        // Everything is checked before anything starts.
        for topic in &topics {
            let needed = match topic {
                Topic::Active | Topic::Windows => Permission::Windows,
                _ => return Err(missing_feature("this topic")),
            };
            if !caller.permissions.contains(&needed) {
                return Err(missing(needed));
            }
        }
        let mut tasks = JoinSet::new();
        for topic in std::collections::BTreeSet::from_iter(topics) {
            let mut desk = self.desk.watch().await?;
            let (app, caller, out) = (self.clone(), caller.clone(), out.clone());
            tasks.spawn(async move {
                let mut last = None;
                loop {
                    // An error means that KWin has ended: then there are no windows.
                    let now = desk.borrow_and_update().clone().unwrap_or_default();
                    let data = match topic {
                        Topic::Active => Reply::Active(app.active(&caller, &now).await),
                        _ => Reply::Windows(app.windows(&caller, &now).await),
                    };
                    if last.as_ref() != Some(&data) {
                        if out.send(ServerMessage::Event { data: data.clone() }).await.is_err() {
                            return;
                        }
                        last = Some(data);
                    }
                    tokio::time::sleep(PACE).await;
                    if desk.changed().await.is_err() {
                        return;
                    }
                }
            });
        }
        Ok(tasks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_find_their_application() {
        let app = |class: &str| apps::Application {
            name: "Name".into(),
            description: String::new(),
            icon: "icon".into(),
            window_class: class.into(),
            listed: true,
        };
        let known = Applications::from([
            ("org.kde.kate".into(), app("")),
            ("firefox".into(), app("")),
            ("com.example.Player".into(), app("player-bin")),
        ]);
        let window = |app: &str, class: &str| {
            let json = format!(
                r#"{{"id":"1","app":{app:?},"window_class":{class:?},"active":true,"minimized":false,"maximized":false,"fullscreen":false}}"#
            );
            serde_json::from_str::<Window>(&json).unwrap()
        };
        assert_eq!(owner(&window("org.kde.kate", "kate"), &known), Some("org.kde.kate"));
        assert_eq!(owner(&window("", "Firefox"), &known), Some("firefox"));
        assert_eq!(owner(&window("other", "player-bin"), &known), Some("com.example.Player"));
        assert_eq!(owner(&window("", ""), &known), None);
        let unknown = describe(&window("own.tool", "tool"), &known, "s");
        assert_eq!(
            (unknown.app.as_deref(), unknown.app_name, unknown.icon_url),
            (Some("own.tool"), None, None)
        );
        let kate = describe(&window("org.kde.kate", ""), &known, "s");
        assert_eq!(kate.icon_url.as_deref(), Some("/t/s/app/org.kde.kate"));
    }
}
