//! What a client sees of the desktop, and telling it when that changes.

use std::collections::{BTreeMap, BTreeSet};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{FutureExt, Stream, StreamExt};
use remoteanything_protocol::computer::{self, Active};
use remoteanything_protocol::handshake::encode;
use remoteanything_protocol::message::{ErrorCode, Permission, Player, Reply, ServerMessage, Topic};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, Notify, watch};
use tokio::task::JoinSet;

use crate::app::{App, Caller, missing};
use crate::apps::{self, Applications};
use crate::error::Failure;
use crate::remotes::Loaded;
use crate::windows::{Report, Window, Windows, belongs};
use crate::{audio, brightness};

/// Shortest time between two events of one topic.
const PACE: Duration = Duration::from_millis(100);
/// How long the list of applications is good enough for naming windows.
const FRESH: Duration = Duration::from_secs(60);

/// How long a window may take to come to the front.
const IN_FRONT: Duration = Duration::from_secs(2);

/// More windows than this are left out, and longer titles are cut.
const MAX_WINDOWS: usize = 300;
const MAX_TITLE: usize = 300;

/// Events that wait until the connection has time: the newest of each topic.
#[derive(Default)]
pub struct Latest {
    /// Which `watch` they belong to, and the events.
    waiting: std::sync::Mutex<(u64, BTreeMap<Topic, Reply>)>,
    ready: Notify,
}

impl Latest {
    /// Forgets what was watched before. Whoever still reports that is ignored.
    fn restart(&self) -> u64 {
        let mut waiting = self.waiting.lock().unwrap();
        *waiting = (waiting.0 + 1, BTreeMap::new());
        waiting.0
    }

    fn put(&self, watch: u64, topic: Topic, data: Reply) {
        let mut waiting = self.waiting.lock().unwrap();
        if waiting.0 == watch {
            waiting.1.insert(topic, data);
            self.ready.notify_one();
        }
    }

    pub async fn next(&self) -> ServerMessage {
        loop {
            let ready = self.ready.notified();
            if let Some((_, data)) = self.waiting.lock().unwrap().1.pop_first() {
                return ServerMessage::Event { data };
            }
            ready.await;
        }
    }
}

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
    owner_of(window.names(), known)
}

fn owner_of<'a>(window: [&'a str; 2], known: &'a Applications) -> Option<&'a str> {
    if known.contains_key(window[0]) {
        return Some(window[0]);
    }
    let fits =
        |(id, app): &(&String, &apps::Application)| belongs(window, id) || belongs(window, &app.window_class);
    known.iter().find(fits).map(|(id, _)| id.as_str())
}

/// The window to bring to the front before keys for these applications are
/// pressed, or `None` if one of theirs is there.
fn target<'a>(
    now: &'a Windows,
    apps: &BTreeSet<String>,
    known: &Applications,
) -> Result<Option<&'a Window>, Failure> {
    let theirs = |names: [&str; 2]| {
        let owner = owner_of(names, known);
        apps.iter().any(|app| belongs(names, app) || owner.is_some_and(|id| belongs([id, ""], app)))
    };
    if now.front.as_ref().is_some_and(|front| theirs(front.names())) {
        return Ok(None);
    }
    // The last used one is the first.
    let window = now.windows.iter().find(|w| theirs(w.names()));
    let missing = || {
        let names = apps.iter().map(String::as_str).collect::<Vec<_>>().join(" or ");
        Failure::not_found(format!("no window of {names} is open, so nothing was pressed"))
    };
    window.map(Some).ok_or_else(missing)
}

fn describe(window: &Window, known: &Applications, secret: &str) -> computer::Window {
    let app = owner(window, known);
    let installed = app.and_then(|id| known.get(id));
    let icon = installed.filter(|i| !i.icon.is_empty()).and(app);
    computer::Window {
        id: window.id.clone(),
        title: window.title.chars().take(MAX_TITLE).collect(),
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

/// Sources of what does not come from KWin.
enum Other {
    Players(Pin<Box<dyn Stream<Item = bool> + Send>>),
    Power(watch::Receiver<()>),
    State(Box<Loaded>),
    Sound(Topic, watch::Receiver<Option<audio::State>>),
}

impl App {
    pub async fn windows(&self, caller: &Caller, now: &Windows) -> computer::Windows {
        let (known, secret) = (self.known.get().await, encode(&caller.secret));
        computer::Windows {
            windows: now.windows.iter().take(MAX_WINDOWS).map(|w| describe(w, &known, &secret)).collect(),
            desktops: now.desktops.clone(),
        }
    }

    pub async fn active(&self, caller: &Caller, now: &Windows) -> Active {
        let Some(window) = now.windows.iter().find(|w| w.active) else { return Active::default() };
        let known = self.known.get().await;
        let app = owner(window, &known);
        let fits = |wanted: &String| window.belongs_to(wanted) || app == Some(wanted);
        let remotes =
            self.remotes.list("").into_iter().filter(|r| r.approved && r.apps.iter().any(fits)).map(|r| r.id);
        Active { remotes: remotes.collect(), window: Some(describe(window, &known, &encode(&caller.secret))) }
    }

    /// Brings the last used window of an application to the front, or starts it
    /// if the caller may do that too.
    pub async fn focus(&self, caller: &Caller, app: &str, may_start: bool) -> Result<(), Failure> {
        let (now, known) = (self.desk.now().await?, self.known.get().await);
        let mine = |w: &&Window| w.belongs_to(app) || owner(w, &known) == Some(app);
        match now.windows.iter().find(mine) {
            Some(w) => self.desk.control(&w.id, computer::WindowAction::Focus).await,
            None if !may_start => {
                let text = format!(
                    "no window of {app} is open, and only a remote approved on the computer starts it"
                );
                Err(Failure::new(ErrorCode::NotApproved, text))
            }
            None if caller.permissions.contains(&Permission::Launch) => apps::launch(app).await,
            None => Err(missing(Permission::Launch)),
        }
    }

    /// Makes sure that the next keys go to one of these applications. A desktop
    /// that does not tell about windows leaves that to the person.
    pub async fn aim(&self, apps: &BTreeSet<String>) -> Result<(), Failure> {
        if !self.desk.is_offered().await {
            return Ok(());
        }
        let mut reports = self.desk.watch().await?;
        let known = self.known.get().await;
        let now = reports.borrow().clone().map_err(Failure::unavailable)?;
        let Some(window) = target(&now, apps, &known)? else { return Ok(()) };
        self.desk.control(&window.id, computer::WindowAction::Focus).await?;
        let there = |r: &Report| r.as_ref().is_ok_and(|now| matches!(target(now, apps, &known), Ok(None)));
        match tokio::time::timeout(IN_FRONT, reports.wait_for(there)).await {
            Ok(Ok(_)) => Ok(()),
            _ => Err(Failure::failed("the window did not come to the front, so nothing was pressed")),
        }
    }

    /// Players, with addresses of their pictures that this caller can open.
    pub async fn players(&self, caller: &Caller) -> Result<Vec<Player>, Failure> {
        let mut players = self.media.players().await?;
        for p in &mut players {
            // Another title gets another address, so that no old picture stays.
            // The ID is part of a D-Bus name and needs no escaping.
            p.art_url = p.art_url.take().map(|url| {
                let what = Sha256::digest(format!("{url} {:?} {:?}", p.title, p.album));
                format!("/t/{}/art/{}?{}", encode(&caller.secret), p.id, encode(&what[..6]))
            });
        }
        Ok(players)
    }

    /// Starts reporting these topics. Dropping the result ends it.
    pub async fn observe(
        self: &Arc<Self>,
        caller: &Caller,
        topics: Vec<Topic>,
        remote: Option<String>,
        events: Arc<Latest>,
    ) -> Result<JoinSet<()>, Failure> {
        // Everything is checked before anything starts.
        for topic in &topics {
            let needed = match topic {
                Topic::Active | Topic::Windows => Permission::Windows,
                Topic::Players => Permission::Media,
                Topic::Volume | Topic::Audio => Permission::Audio,
                Topic::Power => Permission::Power,
                // Checked below with everything that the remote declares.
                Topic::State => continue,
            };
            if !caller.permissions.contains(&needed) {
                return Err(missing(needed));
            }
        }
        let (mut sources, mut others) = (Vec::new(), Vec::new());
        for topic in BTreeSet::from_iter(topics) {
            match topic {
                Topic::Active | Topic::Windows => sources.push((topic, self.desk.watch().await?)),
                Topic::Players => others.push(Other::Players(Box::pin(self.media.changes().await?))),
                Topic::Power => others.push(Other::Power(self.later.changes())),
                Topic::State => {
                    let remote = remote.as_deref();
                    let remote = remote.ok_or_else(|| Failure::bad_request("state needs a remote"))?;
                    others.push(Other::State(Box::new(self.may_show(caller, remote)?)));
                }
                _ => others.push(Other::Sound(topic, self.sounds.watch())),
            }
        }
        let watch = events.restart();
        let mut tasks = JoinSet::new();
        for (topic, mut desk) in sources {
            let (app, caller, events) = (self.clone(), caller.clone(), events.clone());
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
                        events.put(watch, topic, data.clone());
                        last = Some(data);
                    }
                    tokio::time::sleep(PACE).await;
                    if desk.changed().await.is_err() {
                        return;
                    }
                }
            });
        }
        for other in others {
            let (app, caller, events) = (self.clone(), caller.clone(), events.clone());
            match other {
                Other::Players(mut changes) => tasks.spawn(async move {
                    let (mut last, mut jumped) = (None, true);
                    loop {
                        // Everything up to now is covered by reading once.
                        while let Some(Some(jump)) = changes.next().now_or_never() {
                            jumped |= jump;
                        }
                        let players = app.players(&caller).await.unwrap_or_default();
                        let mut still = players.clone();
                        still.iter_mut().for_each(|p| p.position_ms = None);
                        if jumped || last.as_ref() != Some(&still) {
                            events.put(watch, Topic::Players, Reply::Players(players));
                            last = Some(still);
                        }
                        tokio::time::sleep(PACE).await;
                        let Some(jump) = changes.next().await else { return };
                        jumped = jump;
                    }
                }),
                Other::State(loaded) => tasks.spawn(async move {
                    app.show(*loaded, |state| events.put(watch, Topic::State, Reply::State(state))).await;
                }),
                Other::Power(plans) => tasks.spawn(watch_power_with(
                    app,
                    watch,
                    events,
                    plans,
                    brightness::changes(),
                    crate::power::available_actions,
                    brightness::get,
                )),
                Other::Sound(topic, mut sounds) => tasks.spawn(async move {
                    let mut last = None;
                    loop {
                        let now = sounds.borrow_and_update().clone();
                        let data = match topic {
                            Topic::Volume => now.and_then(|n| n.volume).map(Reply::Volume),
                            _ => now.map(|n| Reply::Audio(n.audio)),
                        };
                        if let Some(data) = data.filter(|d| last.as_ref() != Some(d)) {
                            events.put(watch, topic, data.clone());
                            last = Some(data);
                        }
                        tokio::time::sleep(PACE).await;
                        if sounds.changed().await.is_err() {
                            return;
                        }
                    }
                }),
            };
        }
        Ok(tasks)
    }
}

type PendingBrightness = Pin<Box<dyn Future<Output = Result<f64, Failure>> + Send>>;

async fn read_power<AF, BF>(
    app: &App,
    actions: &mut impl FnMut() -> AF,
    brightness: &mut impl FnMut() -> BF,
) -> (remoteanything_protocol::computer::PowerState, Option<PendingBrightness>)
where
    AF: Future<Output = Vec<remoteanything_protocol::message::PowerAction>>,
    BF: Future<Output = Result<f64, Failure>> + Send + 'static,
{
    let mut read_brightness = Box::pin(brightness());
    let (actions, first) = tokio::join!(actions(), async {
        tokio::select! {
            outcome = &mut read_brightness => Some(outcome),
            _ = tokio::time::sleep(crate::power::BRIGHTNESS_WAIT) => None,
        }
    });
    let (brightness, pending) = match first {
        Some(outcome) => (app.take_brightness(outcome), None),
        None => (app.later.brightness(), Some(read_brightness as PendingBrightness)),
    };
    let state = remoteanything_protocol::computer::PowerState {
        actions,
        scheduled: app.later.scheduled(),
        brightness,
    };
    (state, pending)
}

async fn next_pending(pending: &mut Option<PendingBrightness>) -> Result<f64, Failure> {
    match pending {
        Some(fut) => fut.await,
        None => std::future::pending().await,
    }
}

async fn watch_power_with<S, CF, AF, BF>(
    app: Arc<App>,
    watch: u64,
    events: Arc<Latest>,
    mut plans: watch::Receiver<()>,
    changes: CF,
    mut actions: impl FnMut() -> AF,
    mut brightness: impl FnMut() -> BF,
) where
    S: Stream<Item = ()> + Send + Unpin + 'static,
    CF: Future<Output = Option<S>>,
    AF: Future<Output = Vec<remoteanything_protocol::message::PowerAction>>,
    BF: Future<Output = Result<f64, Failure>> + Send + 'static,
{
    let mut changes = std::pin::pin!(changes.fuse());
    let mut screen = futures_util::stream::pending().boxed();
    let mut wait_changes = true;
    let mut watch_screen = false;

    let (mut last_sent, mut pending_brightness) = read_power(&app, &mut actions, &mut brightness).await;
    plans.mark_unchanged();
    events.put(watch, Topic::Power, Reply::PowerState(last_sent.clone()));

    loop {
        tokio::time::sleep(PACE).await;
        let next_state = tokio::select! {
            changed = plans.changed() => {
                if changed.is_err() { return; }
                plans.mark_unchanged();
                let (state, pending) = read_power(&app, &mut actions, &mut brightness).await;
                pending_brightness = pending;
                Some(state)
            }
            outcome = next_pending(&mut pending_brightness), if pending_brightness.is_some() => {
                pending_brightness = None;
                Some(remoteanything_protocol::computer::PowerState {
                    actions: last_sent.actions.clone(),
                    scheduled: app.later.scheduled(),
                    brightness: app.take_brightness(outcome),
                })
            }
            found = &mut changes, if wait_changes => {
                wait_changes = false;
                if let Some(stream) = found {
                    screen = stream.boxed();
                    watch_screen = true;
                    if pending_brightness.is_none() {
                        let (state, pending) = read_power(&app, &mut actions, &mut brightness).await;
                        pending_brightness = pending;
                        Some(state)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            next = screen.next(), if watch_screen => {
                if next.is_none() {
                    watch_screen = false;
                    None
                } else {
                    while screen.next().now_or_never().flatten().is_some() {}
                    let (state, pending) = read_power(&app, &mut actions, &mut brightness).await;
                    pending_brightness = pending;
                    Some(state)
                }
            }
        };
        if let Some(state) = next_state
            && state != last_sent
        {
            last_sent = state.clone();
            events.put(watch, Topic::Power, Reply::PowerState(state));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_to_the_program_they_are_for() {
        let window = |app: &str| Window {
            id: app.into(),
            title: String::new(),
            app: app.into(),
            window_class: String::new(),
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
            desktops: Vec::new(),
        };
        let mut now = Windows { windows: vec![window("editor"), window("VLC")], ..Windows::default() };
        let class = apps::Application {
            name: "VLC".into(),
            description: String::new(),
            icon: String::new(),
            window_class: "Strange".into(),
            listed: true,
        };
        let known = [("vlc".to_string(), class)].into();
        let front = |app: &str| Some(crate::windows::Front { app: app.into(), window_class: String::new() });
        let (vlc, other) = ([String::from("vlc")].into(), [String::from("mpv")].into());
        assert_eq!(target(&now, &vlc, &known).unwrap().unwrap().id, "VLC");
        now.front = front("editor");
        assert_eq!(target(&now, &vlc, &known).unwrap().unwrap().id, "VLC");
        assert!(target(&now, &other, &known).is_err());
        // Also a window that no list has, by the class its application declares.
        now.front = front("strange");
        assert!(target(&now, &vlc, &known).unwrap().is_none());
        // Snap, whether the window or only its application says so.
        now.windows.push(window("vlc_vlc"));
        now.windows.remove(1);
        now.front = None;
        assert_eq!(target(&now, &vlc, &known).unwrap().unwrap().id, "vlc_vlc");
        // Of several windows the one used last, which is the first of the list.
        let mut two = now.clone();
        two.windows.push(window("vlc"));
        assert_eq!(target(&two, &vlc, &known).unwrap().unwrap().id, "vlc_vlc");
        let known = [("mpv_mpv".to_string(), known["vlc"].clone())].into();
        now.front = front("strange");
        assert!(target(&now, &other, &known).unwrap().is_none());
    }

    /// Remembers which keys went down.
    struct Keys(Arc<std::sync::Mutex<Vec<u16>>>);

    impl crate::input::Sink for Keys {
        fn emit(&mut self, frame: &[crate::input::Event]) -> std::io::Result<()> {
            let down = frame.iter().filter_map(|event| match event {
                crate::input::Event::Key(code, true) => Some(*code),
                _ => None,
            });
            self.0.lock().unwrap().extend(down);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_button_looks_for_its_program_before_it_presses() {
        use crate::input::{Engine, InputHandle, Pace, layouts::Fixed, typing::LayoutName};
        let dir = tempfile::tempdir().unwrap();
        let pressed = Arc::new(std::sync::Mutex::new(Vec::new()));
        let keys = pressed.clone();
        let input = InputHandle::start(Box::new(move || {
            let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
            let us = Fixed(vec![LayoutName::parse(if cfg!(windows) { "00000409" } else { "us" })]);
            Ok(Engine::new(Box::new(Keys(keys.clone())), Box::new(us), pace))
        }));
        let dirs = crate::files::Dirs::new(Some(dir.path())).unwrap();
        let app = App::new(&dirs, crate::config::Config::default(), input).unwrap();
        let caller = Caller {
            owner: 1,
            name: "Phone".into(),
            device: "phone".into(),
            permissions: [Permission::Input].into(),
            gone: Default::default(),
            secret: [0; 32],
        };
        for (id, focus) in [("aimed", true), ("anywhere", false)] {
            let toml = format!(
                r#"
                format = 1
                id = "{id}"
                name = "Editor"
                apps = ["some.editor"]
                focus = {focus}
                permissions = ["input"]
                [[rows]]
                controls = [
                  {{ type = "button", id = "key", label = "K", actions = [{{ do = "keys", keys = "f5" }}] }},
                  {{ type = "button", id = "text", label = "T", actions = [{{ do = "text", text = "a" }}] }},
                ]"#
            );
            let loaded = app.remotes.import(&toml).unwrap();
            app.remotes.approve(id, &loaded.hash).unwrap();
        }
        let front = |app: &str| Windows {
            front: Some(crate::windows::Front { app: app.into(), window_class: String::new() }),
            ..Windows::default()
        };
        app.desk.pretend(front("other"));
        for control in ["key", "text"] {
            let e = app.run(&caller, "aimed", control, None).await.unwrap_err();
            assert_eq!(e.code, remoteanything_protocol::message::ErrorCode::NotFound);
            assert!(pressed.lock().unwrap().is_empty(), "{control}");
        }
        // The keyboard of the phone asks for the same window before it types.
        let e = app.aim_remote(&caller, "aimed").await.unwrap_err();
        assert_eq!(e.code, remoteanything_protocol::message::ErrorCode::NotFound);
        app.aim_remote(&caller, "anywhere").await.unwrap();
        app.run(&caller, "anywhere", "key", None).await.unwrap();
        app.desk.pretend(front("some.editor"));
        app.aim_remote(&caller, "aimed").await.unwrap();
        app.run(&caller, "aimed", "key", None).await.unwrap();
        app.run(&caller, "aimed", "text", None).await.unwrap();
        assert_eq!(*pressed.lock().unwrap(), [63, 63, 30]);
    }

    #[tokio::test]
    async fn only_the_newest_state_waits() {
        let latest = Latest::default();
        let volume = |level| Reply::Volume(remoteanything_protocol::message::Volume { level, muted: false });
        let old = latest.restart();
        latest.put(old, Topic::Volume, volume(0.1));
        let new = latest.restart();
        latest.put(old, Topic::Volume, volume(0.2));
        for level in [0.3, 0.4] {
            latest.put(new, Topic::Volume, volume(level));
        }
        assert_eq!(latest.next().await, ServerMessage::Event { data: volume(0.4) });
        assert!(latest.next().now_or_never().is_none());
    }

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

    #[tokio::test(start_paused = true)]
    async fn slow_brightness_does_not_delay_the_first_power_event() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = crate::files::Dirs::new(Some(dir.path())).unwrap();
        let no_input = crate::input::InputHandle::start(Box::new(|| Err("none".into())));
        let app = Arc::new(App::new(&dirs, crate::config::Config::default(), no_input).unwrap());
        let events = Arc::new(Latest::default());
        let watch = events.restart();
        let (_tx, rx) = watch::channel(());
        let changes = async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            None::<futures_util::stream::Empty<()>>
        };
        let task = tokio::spawn(watch_power_with(
            app,
            watch,
            events.clone(),
            rx,
            changes,
            || async { vec![remoteanything_protocol::message::PowerAction::Lock] },
            || async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                Ok(0.75)
            },
        ));
        let first = tokio::time::timeout(Duration::from_millis(500), events.next())
            .await
            .expect("first power event timed out waiting for slow brightness");
        let ServerMessage::Event { data: Reply::PowerState(state) } = first else { panic!("{first:?}") };
        assert_eq!(state.actions, vec![remoteanything_protocol::message::PowerAction::Lock]);
        assert_eq!(state.brightness, None);

        let second = tokio::time::timeout(Duration::from_secs(6), events.next())
            .await
            .expect("brightness update never arrived");
        let ServerMessage::Event { data: Reply::PowerState(state) } = second else { panic!("{second:?}") };
        assert_eq!(state.brightness, Some(0.75));
        task.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn slow_brightness_stays_present_across_updates_and_updates_when_ready() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = crate::files::Dirs::new(Some(dir.path())).unwrap();
        let no_input = crate::input::InputHandle::start(Box::new(|| Err("none".into())));
        let app = Arc::new(App::new(&dirs, crate::config::Config::default(), no_input).unwrap());
        let events = Arc::new(Latest::default());
        let watch = events.restart();
        let (plans_tx, plans_rx) = watch::channel(());
        let level = Arc::new(std::sync::Mutex::new(0.6_f64));
        let level_for_watch = level.clone();
        let changes = std::future::ready(None::<futures_util::stream::Empty<()>>);
        let task = tokio::spawn(watch_power_with(
            app.clone(),
            watch,
            events.clone(),
            plans_rx,
            changes,
            || async { vec![remoteanything_protocol::message::PowerAction::Lock] },
            move || {
                let value = *level_for_watch.lock().unwrap();
                async move {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    Ok(value)
                }
            },
        ));

        let next_state = async || {
            let msg = tokio::time::timeout(Duration::from_secs(5), events.next()).await.unwrap();
            let ServerMessage::Event { data: Reply::PowerState(state) } = msg else { panic!("{msg:?}") };
            state
        };

        assert_eq!(next_state().await.brightness, None);
        assert_eq!(next_state().await.brightness, Some(0.6));

        *level.lock().unwrap() = 0.85;
        plans_tx.send_replace(());
        loop {
            let state = next_state().await;
            assert!(state.brightness.is_some(), "brightness disappeared: {state:?}");
            if state.brightness == Some(0.85) {
                break;
            }
            assert_eq!(state.brightness, Some(0.6));
        }

        let direct = app
            .power_state_from(async { vec![remoteanything_protocol::message::PowerAction::Lock] }, async {
                tokio::time::sleep(Duration::from_secs(1)).await;
                Ok(0.95)
            })
            .await;
        assert_eq!(direct.brightness, Some(0.85));
        task.abort();
    }
}
