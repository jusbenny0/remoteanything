//! Windows, the clipboard, players and the screen in a KWin of their own, started by `scripts/test-windows.sh`.

#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use remoteanything_client::{Client, Refused, secure};
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::InputHandle;
use remoteanything_daemon::media::Target;
use remoteanything_daemon::pairing::Decision;
use remoteanything_daemon::server;
use remoteanything_protocol::computer::{Repeat, Window, WindowAction, Windows};
use remoteanything_protocol::message::{
    ErrorCode, PairMethod, Player, PlayerChange, PowerAction, Reply, Request, ServerMessage, Topic,
    VolumeChange,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zbus::zvariant::{ObjectPath, Value};

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn open(dir: &std::path::Path, title: &str) -> Program {
    let file = dir.join(format!("{title}.qml"));
    let text =
        format!("import QtQuick\nWindow {{ visible: true; width: 200; height: 100; title: \"{title}\" }}");
    std::fs::write(&file, text).unwrap();
    Program(Command::new("qml6").arg(file).spawn().unwrap())
}

async fn list(client: &mut Client) -> Windows {
    let Reply::Windows(w) = client.request(Request::WindowsList).await.unwrap() else { panic!() };
    w
}

/// Waits until a window is as it should be.
async fn until(client: &mut Client, title: &str, fits: impl Fn(Option<&Window>) -> bool) -> Windows {
    for _ in 0..100 {
        let now = list(client).await;
        if fits(now.windows.iter().find(|w| w.title == title)) {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{title}: {:#?}", list(client).await);
}

/// An agent and a phone that may do everything.
async fn desktop(dir: &std::path::Path) -> (Arc<App>, Client, String) {
    // Never the windows or the clipboard of whoever runs the tests.
    assert!(std::env::var_os("REMOTEANYTHING_OWN_KWIN").is_some(), "use scripts/test-windows.sh");
    // Nor the power of the computer.
    let config = Config { discovery: Announce::Off, power_dry_run: true, ..Config::default() };
    let input = InputHandle::start(Box::new(|| Err("no input here".into())));
    let app = Arc::new(App::new(&Dirs::new(Some(dir)).unwrap(), config, input).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(server::accept(app.clone(), listener));
    let (key, secret) = (SigningKey::from_bytes(&random()), app.pairing.open(PairMethod::Qr));
    let mut phone = Client::connect(&address, None).await.unwrap();
    phone.request_pairing(&key, "Phone", Some(&secret)).await.unwrap();
    let ask = app.pairing.wait_for_ask().await.unwrap();
    assert_eq!(app.pairing.decide_with(&ask.device_id, true, "", true), Decision::Accepted);
    phone.finish_pairing().await.unwrap();
    phone.authenticate(&key).await.unwrap();
    (app, phone, address)
}

#[tokio::test]
#[ignore = "needs KWin, see scripts/test-windows.sh"]
async fn clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone, _) = desktop(dir.path()).await;
    let get = async |phone: &mut Client| {
        let Reply::Clipboard(c) = phone.request(Request::ClipboardGet).await.unwrap() else { panic!() };
        (c.text, c.too_long)
    };
    let copy = async |args: &[&str]| {
        assert!(tokio::process::Command::new("wl-copy").args(args).status().await.unwrap().success());
    };
    // The lock is the one of the real session, there is no other.
    if !matches!(remoteanything_daemon::session::is_locked().await, Ok(false)) {
        assert!(phone.request(Request::ClipboardGet).await.is_err());
        eprintln!("the session is locked or unknown, reading was not tested");
        return;
    }
    assert_eq!(get(&mut phone).await, (None, false));
    let text = "Žluťoučký kůň\n --clear\n\n";
    phone.request(Request::ClipboardSet { text: text.into() }).await.unwrap();
    assert_eq!(get(&mut phone).await, (Some(text.into()), false));
    let long = "x".repeat(512 * 1024);
    remoteanything_daemon::clipboard::set(&long).await.unwrap();
    assert_eq!(get(&mut phone).await, (Some(long.clone()), false));
    // The second one is short enough, but not as JSON.
    for too_long in [long + "x", "\u{1}".repeat(200 * 1024)] {
        remoteanything_daemon::clipboard::set(&too_long).await.unwrap();
        assert_eq!(get(&mut phone).await, (None, true));
    }
    copy(&["--sensitive", "password"]).await;
    assert_eq!(get(&mut phone).await, (None, false));
    copy(&["--type", "image/png", "picture"]).await;
    assert_eq!(get(&mut phone).await, (None, false));
    copy(&["visible"]).await;
    assert_eq!(get(&mut phone).await, (Some("visible".into()), false));
    phone.request(Request::ClipboardSet { text: String::new() }).await.unwrap();
    assert_eq!(get(&mut phone).await, (None, false));
    assert!(!serde_json::to_string(&app.log.tail(100)).unwrap().contains("visible"));
}

#[tokio::test]
#[ignore = "needs KWin, see scripts/test-windows.sh"]
async fn windows() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone, _) = desktop(dir.path()).await;
    assert!(list(&mut phone).await.windows.is_empty());
    let _one = open(dir.path(), "One");
    until(&mut phone, "One", |w| w.is_some_and(|w| w.active)).await;
    let _two = open(dir.path(), "Two");
    let now = until(&mut phone, "Two", |w| w.is_some_and(|w| w.active)).await;
    assert_eq!(now.windows.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Two", "One"]);
    let (one, two) = (now.windows[1].id.clone(), now.windows[0].id.clone());
    let control = |window: &str, action| Request::WindowsControl { window: window.into(), action };

    phone.request(control(&one, WindowAction::Focus)).await.unwrap();
    until(&mut phone, "One", |w| w.is_some_and(|w| w.active)).await;
    let Reply::Active(active) = phone.request(Request::WindowsActive).await.unwrap() else { panic!() };
    assert_eq!(active.window.unwrap().title, "One");
    phone.request(control(&one, WindowAction::Maximize)).await.unwrap();
    until(&mut phone, "One", |w| w.is_some_and(|w| w.maximized)).await;
    phone.request(control(&one, WindowAction::Maximize)).await.unwrap();
    until(&mut phone, "One", |w| w.is_some_and(|w| !w.maximized)).await;
    phone.request(control(&one, WindowAction::Fullscreen)).await.unwrap();
    until(&mut phone, "One", |w| w.is_some_and(|w| w.fullscreen)).await;
    phone.request(control(&one, WindowAction::Fullscreen)).await.unwrap();
    phone.request(control(&one, WindowAction::Minimize)).await.unwrap();
    until(&mut phone, "One", |w| w.is_some_and(|w| w.minimized && !w.active)).await;

    // Keys for a program wait until it is in front, and stay away without it.
    let app_id = |app: &str| [app.to_string()].into();
    let own = now.windows[0].app.clone().unwrap();
    phone.request(control(&two, WindowAction::Minimize)).await.unwrap();
    until(&mut phone, "Two", |w| w.is_some_and(|w| w.minimized && !w.active)).await;
    assert_eq!(app.aim(&app_id("some.editor")).await.unwrap_err().code, ErrorCode::NotFound);
    assert!(list(&mut phone).await.windows.iter().all(|w| !w.active));
    app.aim(&app_id(&own)).await.unwrap();
    let front = list(&mut phone).await.windows.iter().find(|w| w.active).unwrap().id.clone();
    app.aim(&app_id(&own)).await.unwrap();
    assert!(list(&mut phone).await.windows.iter().all(|w| w.active == (w.id == front)));
    let toml = "format = 1\nid = \"editor\"\nname = \"Editor\"\napps = [\"some.editor\"]\nfocus = true\n\
                permissions = [\"input\"]\n[[rows]]\ncontrols = [{ type = \"button\", id = \"k\", label = \"K\", \
                actions = [{ do = \"keys\", keys = \"a\" }] }]";
    let loaded = app.remotes.import(toml).unwrap();
    app.remotes.approve("editor", &loaded.hash).unwrap();
    let run = Request::RemotesRun { remote: "editor".into(), control: "k".into(), value: None };
    let e = phone.request(run).await.unwrap_err();
    assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::NotFound);

    // What a phone made only brings windows to the front, it starts nothing.
    let made = |app: &str| {
        let toml = format!(
            "format = 1\nid = \"front\"\nname = \"Front\"\npermissions = [\"windows\"]\n[[rows]]\ncontrols = [\
             {{ type = \"button\", id = \"f\", label = \"F\", actions = [{{ do = \"focus\", app = \"{app}\" }}] }}]"
        );
        let remote = Box::new(remoteanything_protocol::remote::Remote::from_toml(&toml).unwrap());
        Request::RemotesSave { remote }
    };
    let front = || Request::RemotesRun { remote: "front".into(), control: "f".into(), value: None };
    phone.request(made(&own)).await.unwrap();
    phone.request(front()).await.unwrap();
    phone.request(made("some.editor")).await.unwrap();
    let e = phone.request(front()).await.unwrap_err();
    assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::NotApproved);

    let desktop = now.desktops.iter().find(|d| d.active).unwrap().id.clone();
    phone.request(Request::DesktopsSwitch { desktop }).await.unwrap();
    for gone in ["{00000000-0000-0000-0000-000000000000}", "x"] {
        let e = phone.request(control(gone, WindowAction::Close)).await.unwrap_err();
        assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::NotFound);
    }

    // The agent tells about a change by itself.
    let caller = app.connect_device(&app.devices.list()[0]).unwrap();
    let events = Arc::new(remoteanything_daemon::events::Latest::default());
    let _watch = app.observe(&caller.caller, vec![Topic::Windows], None, events.clone()).await.unwrap();
    let first = serde_json::to_string(&events.next().await).unwrap();
    assert!(first.contains("\"One\"") && first.contains("\"Two\""), "{first}");
    phone.request(control(&two, WindowAction::Close)).await.unwrap();
    until(&mut phone, "Two", |w| w.is_none()).await;
    let next = tokio::time::timeout(Duration::from_secs(2), events.next()).await.unwrap();
    assert!(!serde_json::to_string(&next).unwrap().contains("\"Two\""));
    app.desk.close().await;
}

/// Stands for the service of KDE Plasma.
struct Brightness(i32);

#[zbus::interface(name = "org.kde.Solid.PowerManagement.Actions.BrightnessControl")]
impl Brightness {
    #[zbus(name = "brightness")]
    fn now(&self) -> i32 {
        self.0
    }
    #[zbus(name = "brightnessMax")]
    fn most(&self) -> i32 {
        200
    }
    #[zbus(name = "setBrightness")]
    async fn set(&mut self, value: i32, #[zbus(signal_emitter)] e: zbus::object_server::SignalEmitter<'_>) {
        self.0 = value;
        Self::changed(&e, value).await.unwrap();
    }
    #[zbus(signal, name = "brightnessChanged")]
    async fn changed(e: &zbus::object_server::SignalEmitter<'_>, value: i32) -> zbus::Result<()>;
}

#[tokio::test]
#[ignore = "needs a bus of its own, see scripts/test-windows.sh"]
async fn power() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone, _) = desktop(dir.path()).await;
    let path = "/org/kde/Solid/PowerManagement/Actions/BrightnessControl";
    let builder = zbus::connection::Builder::session().unwrap().serve_at(path, Brightness(100)).unwrap();
    let _bus = builder.name("org.kde.Solid.PowerManagement").unwrap().build().await.unwrap();
    let Reply::PowerState(state) = phone.request(Request::PowerGet).await.unwrap() else { panic!() };
    // Also makes sure that the real screen is not touched below.
    assert_eq!(state.brightness, Some(0.5));
    assert!(!state.actions.contains(&PowerAction::LogOut), "there is no session manager here");

    let caller = app.connect_device(&app.devices.list()[0]).unwrap();
    let events = Arc::new(remoteanything_daemon::events::Latest::default());
    let _watch = app.observe(&caller.caller, vec![Topic::Power], None, events.clone()).await.unwrap();
    let next = async || {
        let event = tokio::time::timeout(Duration::from_secs(3), events.next()).await.unwrap();
        let ServerMessage::Event { data: Reply::PowerState(s) } = event else { panic!("{event:?}") };
        s.brightness.unwrap()
    };
    assert_eq!(next().await, 0.5);
    for (level, delta, expected) in [(Some(0.8), None, 0.8), (None, Some(-0.1), 0.7), (Some(0.0), None, 0.01)]
    {
        phone.request(Request::BrightnessSet { level, delta }).await.unwrap();
        while next().await != expected {}
    }
}

/// A player of the test, on its own bus.
struct Fake {
    art: String,
    position: i64,
    shuffle: bool,
    volume: f64,
}

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Fake"
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Fake {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        "Playing"
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&str, Value<'_>> {
        HashMap::from([
            ("mpris:trackid", ObjectPath::try_from("/track/1").unwrap().into()),
            ("mpris:artUrl", self.art.as_str().into()),
            ("xesam:title", "Title".into()),
            ("xesam:album", "Album".into()),
        ])
    }
    #[zbus(property)]
    fn position(&self) -> i64 {
        self.position
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.shuffle
    }
    #[zbus(property)]
    fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.volume
    }
    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        self.volume = volume;
    }
    async fn set_position(
        &mut self,
        track: ObjectPath<'_>,
        position: i64,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) {
        assert_eq!(track.as_str(), "/track/1");
        self.position = position;
        Self::seeked(&emitter, position).await.unwrap();
    }
    #[zbus(signal)]
    async fn seeked(emitter: &zbus::object_server::SignalEmitter<'_>, position: i64) -> zbus::Result<()>;
}

#[tokio::test]
#[ignore = "needs a bus of its own, see scripts/test-windows.sh"]
async fn players() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone, address) = desktop(dir.path()).await;
    let art = dir.path().join("a cover.jpg");
    std::fs::write(&art, b"\xff\xd8\xffpicture").unwrap();
    let caller = app.connect_device(&app.devices.list()[0]).unwrap();
    let events = Arc::new(remoteanything_daemon::events::Latest::default());
    let _watch = app.observe(&caller.caller, vec![Topic::Players], None, events.clone()).await.unwrap();
    let next = async || {
        let event = tokio::time::timeout(Duration::from_secs(3), events.next()).await.unwrap();
        let ServerMessage::Event { data: Reply::Players(players) } = event else { panic!("{event:?}") };
        players
    };
    assert_eq!(next().await, []);
    let url = format!("file://{}", art.display()).replace(' ', "%20");
    let fake = Fake { art: url, position: 5_000_000, shuffle: false, volume: 0.5 };
    let bus = zbus::connection::Builder::session()
        .unwrap()
        .serve_at("/org/mpris/MediaPlayer2", fake)
        .unwrap()
        .serve_at("/org/mpris/MediaPlayer2", Root)
        .unwrap()
        .name("org.mpris.MediaPlayer2.fake")
        .unwrap()
        .build()
        .await
        .unwrap();
    let seen = next().await.remove(0);
    let art_url = seen.art_url.clone().unwrap();
    let expected = Player {
        id: "fake".into(),
        name: "Fake".into(),
        status: "playing".into(),
        title: Some("Title".into()),
        album: Some("Album".into()),
        position_ms: Some(5000),
        art_url: Some(art_url),
        shuffle: Some(false),
        volume: Some(0.5),
        can_seek: true,
        ..Default::default()
    };
    assert_eq!(seen, expected);

    let set = |change| Request::MediaSet { player: Some("fake".into()), change };
    // Nothing happens if one of the changes is not possible.
    let both = PlayerChange { shuffle: Some(true), repeat: Some(Repeat::All), ..Default::default() };
    let e = phone.request(set(both)).await.unwrap_err();
    assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::Unavailable);
    let change = PlayerChange { shuffle: Some(true), volume: Some(0.25), ..Default::default() };
    phone.request(set(change)).await.unwrap();
    let mut now = next().await.remove(0);
    while now.volume != Some(0.25) {
        now = next().await.remove(0);
    }
    assert_eq!(now.shuffle, Some(true));
    phone.request(set(PlayerChange { position_ms: Some(60_000), ..Default::default() })).await.unwrap();
    while now.position_ms != Some(60_000) {
        now = next().await.remove(0);
    }

    for (delta, volume) in [(0.5, 0.75), (0.5, 1.0), (-0.25, 0.75)] {
        let set = VolumeChange { delta: Some(delta), ..Default::default() };
        app.media.volume(Target::App("fake"), &set).await.unwrap();
        while now.volume != Some(volume) {
            now = next().await.remove(0);
        }
    }

    let Reply::Players(players) = phone.request(Request::MediaPlayers).await.unwrap() else { panic!() };
    let art_url = players[0].art_url.clone().unwrap();
    let get = async || {
        let (mut tls, _) = secure(&address, None).await.unwrap();
        let request = format!("GET {art_url} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tls.read_to_end(&mut answer).await;
        String::from_utf8_lossy(&answer).into_owned()
    };
    let picture = get().await;
    assert!(picture.contains("image/jpeg") && picture.ends_with("picture"), "{picture}");
    std::fs::write(&art, "secret").unwrap();
    assert!(get().await.starts_with("HTTP/1.1 404"));
    bus.close().await.unwrap();
    while !next().await.is_empty() {}
}

/// Stands for the desktop that asks the person which monitors to share.
#[derive(Default)]
struct Portal {
    /// The present source. It ends with whoever looks, so each start makes one.
    source: Option<Program>,
    size: (i32, i32),
    refuses: Arc<std::sync::atomic::AtomicBool>,
    tokens: Arc<std::sync::Mutex<Vec<Option<String>>>>,
}

type Options = HashMap<String, zbus::zvariant::OwnedValue>;

/// Answers a request a moment later, as the real one does.
fn respond(
    bus: &zbus::Connection,
    header: &zbus::message::Header<'_>,
    options: &Options,
    code: u32,
    results: HashMap<&'static str, Value<'static>>,
) -> zbus::zvariant::OwnedObjectPath {
    let sender = header.sender().unwrap().trim_start_matches(':').replace('.', "_");
    let token = <&str>::try_from(&options["handle_token"]).unwrap();
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let (bus, to, own) = (bus.clone(), header.sender().unwrap().to_owned(), path.clone());
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let interface = "org.freedesktop.portal.Request";
        bus.emit_signal(Some(to), own, interface, "Response", &(code, results)).await.unwrap();
    });
    path.try_into().unwrap()
}

#[zbus::interface(name = "org.freedesktop.portal.ScreenCast")]
impl Portal {
    #[zbus(property)]
    fn available_cursor_modes(&self) -> u32 {
        7
    }
    async fn create_session(
        &self,
        options: Options,
        #[zbus(connection)] bus: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> zbus::zvariant::OwnedObjectPath {
        respond(bus, &header, &options, 0, HashMap::from([("session_handle", "/session/try".into())]))
    }
    async fn select_sources(
        &self,
        _session: ObjectPath<'_>,
        options: Options,
        #[zbus(connection)] bus: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> zbus::zvariant::OwnedObjectPath {
        let token = options.get("restore_token").map(|t| <&str>::try_from(t).unwrap().to_string());
        self.tokens.lock().unwrap().push(token);
        respond(bus, &header, &options, 0, HashMap::new())
    }
    async fn start(
        &mut self,
        _session: ObjectPath<'_>,
        _parent: &str,
        options: Options,
        #[zbus(connection)] bus: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> zbus::zvariant::OwnedObjectPath {
        let refused = self.refuses.load(std::sync::atomic::Ordering::Relaxed);
        self.source = None;
        let (source, node) = moving_picture().await;
        self.source = Some(source);
        let about: HashMap<&str, Value<'_>> =
            HashMap::from([("position", (0i32, 0i32).into()), ("size", self.size.into())]);
        let results =
            HashMap::from([("streams", vec![(node, about)].into()), ("restore_token", "again".into())]);
        respond(bus, &header, &options, refused.into(), results)
    }
    async fn open_pipe_wire_remote(
        &self,
        _session: ObjectPath<'_>,
        _options: Options,
    ) -> zbus::zvariant::OwnedFd {
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        let socket = std::os::unix::net::UnixStream::connect(format!("{runtime}/pipewire-0")).unwrap();
        std::os::fd::OwnedFd::from(socket).into()
    }
}

/// A moving picture in the PipeWire of the test, and its number there.
async fn moving_picture() -> (Program, u32) {
    let line = "videotestsrc is-live=true pattern=ball ! video/x-raw,width=640,height=480,framerate=30/1 ! \
                pipewiresink stream-properties=props,media.class=Video/Source,node.name=try";
    let program = Program(Command::new("gst-launch-1.0").arg("-q").args(line.split(' ')).spawn().unwrap());
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let about =
            tokio::process::Command::new("pw-cli").args(["info", "try"]).output().await.unwrap().stdout;
        let about = String::from_utf8_lossy(&about).into_owned();
        if let Some(node) = about.lines().find_map(|l| l.trim().strip_prefix("id: ")?.parse().ok()) {
            return (program, node);
        }
    }
    panic!("there is no moving picture");
}

#[tokio::test]
#[ignore = "needs a PipeWire of its own, see scripts/test-windows.sh"]
async fn screen() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone, address) = desktop(dir.path()).await;
    let start = |monitor: &str| Request::ScreenStart { monitor: monitor.into(), max_width: 320, quality: 60 };
    let Reply::Monitors(monitors) = phone.request(Request::ScreenMonitors).await.unwrap() else { panic!() };
    let [monitor] = monitors.as_slice() else { panic!("{monitors:?}") };
    if !matches!(remoteanything_daemon::session::is_locked().await, Ok(false)) {
        assert!(phone.request(start(&monitor.id)).await.is_err());
        eprintln!("the session is locked or unknown, the screen was not tested");
        return;
    }
    let size = (monitor.width as i32, monitor.height as i32);
    let portal = Portal { size, ..Default::default() };
    let (refuses, tokens) = (portal.refuses.clone(), portal.tokens.clone());
    let path = "/org/freedesktop/portal/desktop";
    let builder = zbus::connection::Builder::session().unwrap().serve_at(path, portal).unwrap();
    let bus = builder.name("org.freedesktop.portal.Desktop").unwrap().build().await.unwrap();

    let refused = async |phone: &mut Client, monitor: &str| {
        phone.request(start(monitor)).await.unwrap_err().downcast::<Refused>().unwrap().code
    };
    assert_eq!(refused(&mut phone, "none").await, ErrorCode::NotFound);
    refuses.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(refused(&mut phone, &monitor.id).await, ErrorCode::Forbidden);
    refuses.store(false, std::sync::atomic::Ordering::Relaxed);

    let get = async |url: &str, key: &str, after: u64| {
        let (mut tls, _) = secure(&address, None).await.unwrap();
        let request = format!(
            "GET {url}?after={after} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nX-Key: {key}\r\n\r\n"
        );
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tls.read_to_end(&mut answer).await;
        let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let head = String::from_utf8_lossy(&answer[..end]).to_lowercase();
        let number = head.split("x-frame: ").nth(1).map(|n| n.lines().next().unwrap().parse().unwrap());
        (head[9..12].to_string(), number.unwrap_or(0u64), answer.split_off(end))
    };
    let Reply::Screen(s) = phone.request(start(&monitor.id)).await.unwrap() else { panic!() };
    assert_eq!(s.width, 320);
    let mut last = 0;
    for _ in 0..5 {
        let (status, number, picture) = get(&s.url, &s.key, last).await;
        assert_eq!(status, "200");
        assert!(number > last && picture.starts_with(b"\xff\xd8") && picture.ends_with(b"\xff\xd9"));
        last = number;
    }
    // The address alone shows nothing.
    assert_eq!(get(&s.url, "", 0).await.0, "404");
    assert_eq!(get(&s.url, &"A".repeat(43), 0).await.0, "404");

    // Another start replaces the first one, and the answer was remembered.
    let Reply::Screen(second) = phone.request(start(&monitor.id)).await.unwrap() else { panic!() };
    assert_eq!(get(&s.url, &s.key, 0).await.0, "404");
    assert_eq!(get(&second.url, &second.key, last).await.0, "200");
    assert_eq!(*tokens.lock().unwrap(), [None, None, Some("again".to_string())]);
    phone.request(Request::ScreenStop).await.unwrap();
    assert_eq!(get(&second.url, &second.key, 0).await.0, "404");

    // The person ends it at the computer.
    let Reply::Screen(third) = phone.request(start(&monitor.id)).await.unwrap() else { panic!() };
    assert_eq!(get(&third.url, &third.key, 0).await.0, "200");
    let session = "org.freedesktop.portal.Session";
    bus.emit_signal(None::<&str>, "/session/try", session, "Closed", &()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(get(&third.url, &third.key, 0).await.0, "404");

    // It ends with the connection.
    phone.request(start(&monitor.id)).await.unwrap();
    let encoders = || {
        let all = Command::new("pgrep").args(["-f", "gst-launch.*pipewiresrc fd=0"]).output().unwrap();
        String::from_utf8(all.stdout).unwrap().lines().count()
    };
    assert_eq!(encoders(), 1);
    phone.close().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(encoders(), 0);
    app.desk.close().await;
}
