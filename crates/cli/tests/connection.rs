//! Client and daemon talking to each other over a real TLS socket.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use remoteanything_client::{Client, Refused};
use remoteanything_daemon::app::{App, PER_DEVICE};
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::layouts::Fixed;
use remoteanything_daemon::input::typing::LayoutName;
use remoteanything_daemon::input::{Engine, Event, InputHandle, Pace, Sink};
use remoteanything_daemon::pairing::Decision;
use remoteanything_daemon::{admission, server};
use remoteanything_protocol::PROTOCOL_VERSION;
use remoteanything_protocol::handshake::{self, Nonce, Transcript, encode};
use remoteanything_protocol::message::{
    Button, ErrorCode, MediaCommand, PairMethod, Permission, PowerAction, Press, Reply, Request, Saved,
    ServerMessage, Topic, VolumeChange,
};
use remoteanything_protocol::remote::Remote;

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Sink for Recorder {
    fn emit(&mut self, frame: &[Event]) -> std::io::Result<()> {
        self.0.lock().unwrap().extend_from_slice(frame);
        Ok(())
    }
}

/// A path that `sh` and TOML understand on every system.
fn plain(path: &std::path::Path) -> String {
    path.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
}

struct Computer {
    app: Arc<App>,
    address: String,
    input: Recorder,
    dir: tempfile::TempDir,
}

/// A daemon on a random loopback port whose input is only recorded.
async fn computer() -> Computer {
    computer_with(Duration::ZERO).await
}

async fn computer_with(key_pause: Duration) -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(dir.path())).unwrap();
    let input = Recorder::default();
    let sink = input.clone();
    let handle = InputHandle::start(Box::new(move || {
        let pace = Pace { key: key_pause, layout: Duration::ZERO };
        let layouts = Fixed(vec![LayoutName::parse(if cfg!(windows) { "00000405" } else { "cz" })]);
        Ok(Engine::new(Box::new(sink.clone()), Box::new(layouts), pace))
    }));
    let config =
        Config { power_dry_run: true, discovery: Announce::Off, name: "test".into(), ..Config::default() };
    let app = Arc::new(App::new(&dirs, config, handle).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let serving = app.clone();
    tokio::spawn(server::accept(serving, listener));
    Computer { app, address, input, dir }
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&random())
}

fn code(e: anyhow::Error) -> ErrorCode {
    e.downcast::<Refused>().expect("an error from the server").code
}

impl Computer {
    async fn connect(&self) -> Client {
        Client::connect(&self.address, None).await.unwrap()
    }

    /// Pairs like a phone that scanned the code, with a person accepting.
    async fn pair(&self, key: &SigningKey) -> Client {
        let secret = self.app.pairing.open(PairMethod::Qr);
        let mut c = Client::connect(&self.address, Some(self.app.identity.fingerprint)).await.unwrap();
        let shown = c.request_pairing(key, "Phone", Some(&secret)).await.unwrap();
        let ask = self.app.pairing.wait_for_ask().await.unwrap();
        assert_eq!(ask.code, Some(shown), "both screens show the same number");
        assert_eq!(ask.device_name, "Phone");
        assert_eq!(self.app.pairing.decide(&ask.device_id, true, ""), Decision::Accepted);
        assert_eq!(c.finish_pairing().await.unwrap(), ask.device_id);
        c.authenticate(key).await.unwrap();
        c
    }
}

#[tokio::test]
async fn an_unpaired_device_can_do_nothing() {
    let pc = computer().await;
    let text = || "x".to_string();
    let everything = [
        Request::Ping,
        Request::PointerMove { dx: 1.0, dy: 1.0 },
        Request::PointerScroll { dx: 0.0, dy: 1.0 },
        Request::KeyCombo { keys: text() },
        Request::KeyEvent { key: text(), action: Press::Down },
        Request::TextType { text: text() },
        Request::MediaPlayers,
        Request::MediaControl { command: MediaCommand::Pause, player: None },
        Request::VolumeGet,
        Request::VolumeSet(VolumeChange { level: Some(0.0), ..Default::default() }),
        Request::Power { action: PowerAction::PowerOff, dry_run: true },
        Request::RemotesList,
        Request::RemotesGet { remote: text() },
        Request::RemotesRun { remote: text(), control: text(), value: None },
        Request::Watch { topics: vec![Topic::Active], remote: None },
        Request::FilesList { path: String::new(), hidden: false, after: None },
        Request::ClipboardGet,
        Request::ScreenMonitors,
    ];
    for (i, request) in everything.into_iter().enumerate() {
        // The limiter would otherwise answer from the sixth one on.
        let refused = pc.connect().await.request(request.clone()).await.unwrap_err();
        let expected = if i < 5 { ErrorCode::Unauthorized } else { ErrorCode::RateLimited };
        assert_eq!(code(refused), expected, "{request:?}");
    }
    assert!(pc.input.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_new_device_cannot_see_anything_private() {
    let pc = computer().await;
    let mut c = pc.pair(&key()).await;
    for private in [
        Request::FilesList { path: String::new(), hidden: false, after: None },
        Request::ClipboardGet,
        Request::ClipboardSet { text: "x".into() },
        Request::ScreenMonitors,
    ] {
        assert_eq!(code(c.request(private.clone()).await.unwrap_err()), ErrorCode::Forbidden, "{private:?}");
    }
    // Moving to a place works without seeing the monitor, but only to a known one.
    let place = Request::PointerMoveTo { monitor: "x".into(), x: 0.0, y: 0.0 };
    assert_eq!(code(c.request(place).await.unwrap_err()), ErrorCode::NotFound);
    assert!(pc.input.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn pairing_needs_an_open_window_and_a_person() {
    let pc = computer().await;
    let closed = pc.connect().await.request_pairing(&key(), "Phone", None).await.unwrap_err();
    assert_eq!(code(closed), ErrorCode::PairingClosed);

    pc.app.pairing.open(PairMethod::Pin);
    let device = key();
    let mut c = pc.connect().await;
    c.request_pairing(&device, "Phone", None).await.unwrap();
    let ask = pc.app.pairing.wait_for_ask().await.unwrap();
    assert_eq!(pc.app.pairing.decide(&ask.device_id, false, ""), Decision::Refused);
    assert_eq!(code(c.finish_pairing().await.unwrap_err()), ErrorCode::PairingRejected);
    assert!(pc.app.devices.list().is_empty());
    let unknown = pc.connect().await.authenticate(&device).await.unwrap_err();
    assert_eq!(code(unknown), ErrorCode::Unauthorized);
}

#[tokio::test]
async fn pairing_by_code_needs_the_code_from_the_device() {
    let pc = computer().await;
    for right in [false, true] {
        pc.app.pairing.open(PairMethod::Pin);
        let mut c = pc.connect().await;
        let shown = c.request_pairing(&key(), "Phone", None).await.unwrap();
        let ask = pc.app.pairing.wait_for_ask().await.unwrap();
        assert_eq!(ask.code, None, "whoever types it has to read it from the device");
        let typed =
            if right { shown } else { format!("{:06}", (shown.parse::<u32>().unwrap() + 1) % 1_000_000) };
        let decision = pc.app.pairing.decide(&ask.device_id, true, &typed);
        assert_eq!(decision, if right { Decision::Accepted } else { Decision::WrongCode });
        assert_eq!(c.finish_pairing().await.is_ok(), right);
        assert_eq!(pc.app.devices.list().len(), usize::from(right));
    }
}

#[tokio::test]
async fn strangers_cannot_get_ahead_of_the_phone_with_the_qr_code() {
    let pc = computer().await;
    let secret = pc.app.pairing.open(PairMethod::Qr);
    let by_code = pc.connect().await.request_pairing(&key(), "Stranger", None).await.unwrap_err();
    assert_eq!(code(by_code), ErrorCode::PairingClosed);
    // More often than a window by code would allow.
    for _ in 0..3 {
        let wrong = pc.connect().await.request_pairing(&key(), "Stranger", Some(&[0; 16])).await.unwrap_err();
        assert_eq!(code(wrong), ErrorCode::PairingRejected);
    }
    // Asking without ever proving anything does not occupy the window either.
    let mut idle = pc.connect().await;
    idle.send(raw_request(&key(), PairMethod::Qr, &[1; 32])).await.unwrap();
    assert!(matches!(idle.receive().await.unwrap(), ServerMessage::PairChallenge { .. }));

    let mut phone = pc.connect().await;
    phone.request_pairing(&key(), "Phone", Some(&secret)).await.unwrap();
    assert_eq!(pc.app.pairing.wait_for_ask().await.unwrap().device_name, "Phone");
}

fn raw_request(key: &SigningKey, method: PairMethod, committed: &Nonce) -> Request {
    Request::PairRequest {
        protocol: PROTOCOL_VERSION,
        method,
        device_name: "Phone".into(),
        device_key: encode(&key.verifying_key().to_bytes()),
        commitment: encode(&handshake::commitment(committed)),
    }
}

/// Pairs by code with a chosen signer and revealed nonce.
async fn raw_pairing(
    pc: &Computer,
    signer: Option<SigningKey>,
    revealed: Nonce,
) -> anyhow::Result<ServerMessage> {
    pc.app.pairing.open(PairMethod::Pin);
    let device = key();
    let mut c = pc.connect().await;
    c.send(raw_request(&device, PairMethod::Pin, &[1; 32])).await?;
    let ServerMessage::PairChallenge { nonce } = c.receive().await? else { panic!("expected a challenge") };
    let transcript = Transcript {
        fingerprint: &c.fingerprint,
        device_key: &device.verifying_key().to_bytes(),
        device_name: "Phone",
        client_nonce: &revealed,
        server_nonce: &handshake::decode(&nonce).unwrap(),
    }
    .hash();
    let signature = signer.as_ref().unwrap_or(&device).sign(&transcript);
    let reveal = Request::PairReveal {
        nonce: encode(&revealed),
        signature: encode(&signature.to_bytes()),
        proof: None,
    };
    c.send(reveal).await?;
    c.receive().await
}

#[tokio::test]
async fn pairing_checks_the_signature_and_the_commitment() {
    let pc = computer().await;
    assert_eq!(raw_pairing(&pc, None, [1; 32]).await.unwrap(), ServerMessage::PairPending);
    let forged = raw_pairing(&pc, Some(key()), [1; 32]).await.unwrap_err();
    assert_eq!(code(forged), ErrorCode::PairingRejected);
    let steered = raw_pairing(&pc, None, [2; 32]).await.unwrap_err();
    assert_eq!(code(steered), ErrorCode::PairingRejected);
}

#[tokio::test]
async fn authentication_checks_the_signature_of_this_connection() {
    let pc = computer().await;
    let device = key();
    drop(pc.pair(&device).await);
    let device_id = pc.app.devices.list()[0].id.clone();
    let fingerprint = pc.app.identity.fingerprint;
    let attempt = async |signer: &SigningKey, fresh: bool| {
        let mut c = pc.connect().await;
        let nonce = if fresh { c.nonce } else { [0; 32] };
        let message = handshake::auth_message(&fingerprint, &nonce, &device_id);
        let signature = encode(&signer.sign(&message).to_bytes());
        c.send(Request::Auth { protocol: PROTOCOL_VERSION, device_id: device_id.clone(), signature })
            .await
            .unwrap();
        c.receive().await
    };
    assert!(attempt(&device, true).await.is_ok());
    assert_eq!(code(attempt(&key(), true).await.unwrap_err()), ErrorCode::Unauthorized);
    assert_eq!(code(attempt(&device, false).await.unwrap_err()), ErrorCode::Unauthorized, "replayed");
}

#[tokio::test]
async fn a_paired_device_controls_the_computer() {
    let pc = computer().await;
    let mut c = pc.pair(&key()).await;
    c.send(Request::PointerMove { dx: 3.0, dy: -4.0 }).await.unwrap();
    c.request(Request::TextType { text: "ř".into() }).await.unwrap();
    let seen = pc.input.0.lock().unwrap().clone();
    assert_eq!(seen, [Event::Rel(0, 3), Event::Rel(1, -4), Event::Key(6, true), Event::Key(6, false)]);
    let e = c.request(Request::TextType { text: "a😀".into() }).await.unwrap_err();
    assert_eq!(code(e), ErrorCode::UnsupportedText);
    assert_eq!(c.request(Request::Ping).await.unwrap(), Reply::Empty);
}

#[tokio::test]
async fn keys_are_released_when_the_phone_disappears() {
    let pc = computer().await;
    let mut c = pc.pair(&key()).await;
    c.request(Request::KeyEvent { key: "shift".into(), action: Press::Down }).await.unwrap();
    drop(c);
    for _ in 0..100 {
        if pc.input.0.lock().unwrap().last() == Some(&Event::Key(42, false)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("shift is still down");
}

const SCRIPT: &str = r#"
    format = 1
    id = "long"
    name = "Long"
    permissions = ["command", "input"]
    [[rows]]
    controls = [{ type = "button", id = "go", label = "Go", actions = [
      { do = "script", interpreter = "sh", source = "sleep 0.4; touch 'MARK'" },
      { do = "text", text = "r" },
    ] }]
"#;

/// Lets a phone hold a button, run a remote and queue far more text than can
/// be typed, ends its access with `end`, and checks that everything stops.
async fn everything_stops(end: impl AsyncFnOnce(&Computer, &SigningKey, Client)) {
    let pc = computer_with(Duration::from_millis(1)).await;
    let mark = pc.dir.path().join("mark");
    let toml = SCRIPT.replace("MARK", &plain(&mark));
    let loaded = pc.app.remotes.import(&toml).unwrap();
    pc.app.remotes.approve("long", &loaded.hash).unwrap();
    let device = key();
    let mut c = pc.pair(&device).await;
    c.request(Request::PointerButton { button: Button::Left, action: Press::Down }).await.unwrap();
    c.send(Request::RemotesRun { remote: "long".into(), control: "go".into(), value: None }).await.unwrap();
    for _ in 0..100 {
        c.send(Request::TextType { text: "ř".repeat(4000) }).await.unwrap();
        c.send(Request::KeyEvent { key: "shift".into(), action: Press::Down }).await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(pc.input.0.lock().unwrap().len() > 10, "typing has started");

    end(&pc, &device, c).await;
    let at_the_end = pc.input.0.lock().unwrap().len();
    tokio::time::sleep(Duration::from_millis(600)).await;
    let events = pc.input.0.lock().unwrap().clone();
    // At most the key in progress and releasing what was held.
    assert!(events.len() <= at_the_end + 4, "{} events came later", events.len() - at_the_end);
    let mut down = std::collections::BTreeSet::new();
    for e in &events {
        match e {
            Event::Key(code, true) => drop(down.insert(*code)),
            Event::Key(code, false) => drop(down.remove(code)),
            Event::Rel(..) | Event::Abs(..) => {}
        }
    }
    assert!(down.is_empty(), "still pressed: {down:?}");
    assert!(!mark.exists(), "the script of the remote went on");
    let log = pc.app.log.tail(5);
    assert_eq!(log.iter().map(|e| (e.target.as_str(), e.ok)).collect::<Vec<_>>(), [("long/go", false)]);
}

#[tokio::test]
async fn removing_a_device_stops_everything_at_once() {
    everything_stops(async |pc, device, mut c| {
        assert!(pc.app.revoke(&pc.app.devices.list()[0].id).unwrap());
        let refused = pc.connect().await.authenticate(device).await.unwrap_err();
        assert_eq!(code(refused), ErrorCode::Unauthorized);
        let told = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match c.receive().await {
                    Err(e)
                        if e.downcast_ref::<Refused>().is_some_and(|r| r.code == ErrorCode::RateLimited) => {}
                    Err(e) => return code(e),
                    Ok(_) => {}
                }
            }
        });
        assert_eq!(told.await.unwrap(), ErrorCode::Unauthorized);
    })
    .await;
}

#[tokio::test]
async fn disconnecting_stops_everything_at_once() {
    everything_stops(async |_, _, c| {
        c.close().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
}

#[tokio::test]
async fn a_removed_device_that_does_not_read_is_cut_off_too() {
    let pc = computer_with(Duration::from_millis(1)).await;
    let mut c = pc.pair(&key()).await;
    // Answers pile up because nobody reads them.
    for i in 0..20_000 {
        let bad = Request::KeyCombo { keys: "x".repeat(2000) };
        let sent = tokio::time::timeout(Duration::from_millis(100), c.send(bad)).await;
        if sent.is_err() {
            assert!(i > 100);
            break;
        }
    }
    pc.app.revoke(&pc.app.devices.list()[0].id).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(pc.app.status().connected_devices, 0);
}

#[tokio::test]
async fn one_address_cannot_take_all_places() {
    let pc = computer().await;
    let device = key();
    drop(pc.pair(&device).await);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let open = async |from: String| {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(format!("{from}:0").parse().unwrap()).unwrap();
        socket.connect(pc.address.parse().unwrap()).await.unwrap()
    };
    // The server never speaks first in TLS, so an answer means refused.
    let refused = async |stream: &mut tokio::net::TcpStream, wait| {
        let read = tokio::io::AsyncReadExt::read_u8(stream);
        tokio::time::timeout(Duration::from_millis(wait), read).await.is_ok()
    };
    let mut held = Vec::new();
    for host in 2..5 {
        let mut streams = Vec::new();
        for _ in 0..=admission::PER_ADDRESS {
            streams.push(open(format!("127.0.0.{host}")).await);
        }
        assert!(refused(streams.last_mut().unwrap(), 1000).await, "one too many from host {host}");
        for stream in &mut streams[..admission::PER_ADDRESS] {
            assert!(!refused(stream, 5).await, "a connection from host {host}");
        }
        held.push(streams);
    }
    assert!(refused(&mut open("127.0.0.9".into()).await, 1000).await, "all places for strangers are taken");
    // The paired phone comes from an address that authenticated before.
    pc.connect().await.authenticate(&device).await.unwrap();
}

#[tokio::test]
async fn one_device_has_a_limited_number_of_connections() {
    let pc = computer().await;
    let device = key();
    let mut held = vec![pc.pair(&device).await];
    for _ in 1..PER_DEVICE {
        let mut c = pc.connect().await;
        c.authenticate(&device).await.unwrap();
        held.push(c);
    }
    assert_eq!(code(pc.connect().await.authenticate(&device).await.unwrap_err()), ErrorCode::RateLimited);
}

#[tokio::test]
async fn public_senders_get_no_answer() {
    let pc = computer().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let app = pc.app.clone();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let _ = server::serve(app, stream, "203.0.113.9".parse().unwrap()).await;
    });
    assert!(Client::connect(&address, None).await.is_err());
}

#[tokio::test]
async fn too_large_messages_end_the_connection() {
    let pc = computer().await;
    let mut c = pc.pair(&key()).await;
    let text = |n| Request::RemotesGet { remote: "x".repeat(n) };
    assert_eq!(code(c.request(text(60 * 1024)).await.unwrap_err()), ErrorCode::NotFound);
    let ended = c.request(text(70 * 1024)).await.unwrap_err();
    assert!(ended.downcast_ref::<Refused>().is_none(), "answered: {ended}");
}

#[tokio::test]
async fn redirects_are_not_followed() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let pc = computer().await;
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let first = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (from, to) = (first.local_addr().unwrap(), target.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s, _) = first.accept().await.unwrap();
        let _ = s.read(&mut [0; 2048]).await;
        let answer = format!("HTTP/1.1 302 Found\r\nLocation: http://{to}/\r\nContent-Length: 0\r\n\r\n");
        s.write_all(answer.as_bytes()).await.unwrap();
    });
    let toml = format!(
        r#"
        format = 1
        id = "web"
        name = "Web"
        permissions = ["http"]
        http_hosts = ["127.0.0.1"]
        [[rows]]
        controls = [{{ type = "button", id = "go", label = "Go", actions = [
          {{ do = "http", method = "GET", url = "http://{from}/" }},
        ] }}]
        "#
    );
    let loaded = pc.app.remotes.import(&toml).unwrap();
    pc.app.remotes.approve("web", &loaded.hash).unwrap();
    let assistant = pc.app.connect_assistant();
    let run = pc.app.run(&assistant.caller, "web", "go", None);
    tokio::select! {
        _ = target.accept() => panic!("the redirect was followed"),
        result = run => { result.unwrap(); }
    }
}

// On Windows the tests of `remoteanything-local` look at this.
#[cfg(unix)]
#[tokio::test]
async fn files_and_sockets_belong_to_the_user_only() {
    use std::os::unix::fs::PermissionsExt;
    let pc = computer().await;
    let dirs = Dirs::new(Some(pc.dir.path())).unwrap();
    remoteanything_daemon::local::start(pc.app.clone(), &dirs).await.unwrap();
    drop(pc.pair(&key()).await);
    let assistant = pc.app.connect_assistant();
    let _ = pc.app.run(&assistant.caller, "nothing", "go", None).await;
    pc.app.remotes.import(&SCRIPT.replace("MARK", "x")).unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    for dir in [&dirs.state, &dirs.runtime, &dirs.config, &dirs.remotes()] {
        assert_eq!(mode(dir), 0o700, "{}", dir.display());
    }
    let state = ["server.key", "server.crt", "devices.json", "approvals.json", "runs.jsonl"];
    let files = state.iter().map(|f| dirs.state.join(f));
    for file in files.chain([dirs.remotes().join("long.toml"), dirs.host_socket(), dirs.agent_socket()]) {
        assert_eq!(mode(&file), 0o600, "{}", file.display());
    }
}

#[tokio::test]
async fn missing_permissions_are_refused_also_through_a_remote() {
    let pc = computer().await;
    let device = key();
    drop(pc.pair(&device).await);
    let mut record = pc.app.devices.list().remove(0);
    record.permissions = vec![Permission::Input];
    pc.app.devices.add(record).unwrap();

    let toml = r#"
        format = 1
        id = "sh"
        name = "Shell"
        permissions = ["command"]
        [[rows]]
        controls = [{ type = "button", id = "go", label = "Go", actions = [{ do = "command", argv = ["echo", "hi"] }] }]
    "#;
    let loaded = pc.app.remotes.import(toml).unwrap();
    let run = || Request::RemotesRun { remote: "sh".into(), control: "go".into(), value: None };
    let mut c = pc.connect().await;
    c.authenticate(&device).await.unwrap();
    assert_eq!(code(c.request(run()).await.unwrap_err()), ErrorCode::NotApproved);
    pc.app.remotes.approve("sh", &loaded.hash).unwrap();
    assert_eq!(code(c.request(run()).await.unwrap_err()), ErrorCode::Forbidden);
    assert_eq!(code(c.request(Request::VolumeGet).await.unwrap_err()), ErrorCode::Forbidden);

    let mut full = pc.pair(&key()).await;
    let Reply::Run(report) = full.request(run()).await.unwrap() else { panic!("expected a run report") };
    assert_eq!(report.output, "hi\n");
    let log = pc.app.log.tail(10);
    assert_eq!(log.iter().map(|e| e.ok).collect::<Vec<_>>(), [false, false, true]);
}

#[tokio::test]
async fn a_different_certificate_is_refused() {
    let pc = computer().await;
    assert!(Client::connect(&pc.address, Some([0; 32])).await.is_err());
}

/// Releasing is never refused, however much waits before it.
#[tokio::test]
async fn a_release_is_performed_behind_a_full_queue() {
    let pc = computer_with(Duration::from_millis(1)).await;
    let mut c = pc.pair(&key()).await;
    c.send(Request::PointerButton { button: Button::Left, action: Press::Down }).await.unwrap();
    c.send(Request::KeyEvent { key: "ctrl".into(), action: Press::Down }).await.unwrap();
    c.send(Request::TextType { text: "ř".repeat(500) }).await.unwrap();
    for _ in 0..400 {
        c.send(Request::PointerMove { dx: 1.0, dy: 0.5 }).await.unwrap();
    }
    // Movements were merged; these really fill the queue.
    for _ in 0..400 {
        c.send(Request::KeyCombo { keys: "a".into() }).await.unwrap();
    }
    c.send(Request::PointerButton { button: Button::Left, action: Press::Up }).await.unwrap();
    // Another name of the same key.
    c.send(Request::KeyEvent { key: "Control".into(), action: Press::Up }).await.unwrap();
    let mut refused = 0;
    while let Ok(answer) = tokio::time::timeout(Duration::from_secs(4), c.receive()).await {
        assert_eq!(code(answer.unwrap_err()), ErrorCode::RateLimited);
        refused += 1;
    }
    assert!(refused > 50, "the queue was full, {refused} refused");
    let events = pc.input.0.lock().unwrap().clone();
    assert!(events.contains(&Event::Key(0x110, false)), "the button is still down");
    assert!(events.contains(&Event::Key(29, false)), "ctrl is still down");
    let sum = |axis| {
        events
            .iter()
            .filter_map(|e| if let Event::Rel(a, v) = e { (*a == axis).then_some(*v) } else { None })
            .sum::<i32>()
    };
    assert_eq!((sum(0), sum(1)), (400, 200), "no movement was lost");
}

/// A phone that lost its signal, or whose page is frozen, lets go. One that
/// still says something may hold for long.
#[tokio::test]
async fn silence_releases_what_is_held() {
    let pc = computer_with(Duration::from_millis(1)).await;
    let mut typist = pc.pair(&key()).await;
    let mut quiet = pc.pair(&key()).await;
    let mut frozen = pc.pair(&key()).await;
    let mut live = pc.pair(&key()).await;
    quiet.request(Request::PointerButton { button: Button::Left, action: Press::Down }).await.unwrap();
    live.request(Request::KeyEvent { key: "f1".into(), action: Press::Down }).await.unwrap();
    frozen.request(Request::KeyEvent { key: "f2".into(), action: Press::Down }).await.unwrap();
    // Keeps the input thread busy for longer than this test takes.
    for _ in 0..3 {
        typist.send(Request::TextType { text: "ř".repeat(4000) }).await.unwrap();
    }
    // Sent, but the button goes up only after its own text, so it still counts as held.
    quiet.send(Request::TextType { text: "ř".repeat(4000) }).await.unwrap();
    quiet.send(Request::PointerButton { button: Button::Left, action: Press::Up }).await.unwrap();
    // Receiving answers pings, as a browser does by itself.
    let frozen = tokio::spawn(async move { frozen.receive().await });
    let speaking = async {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            live.request(Request::Ping).await.unwrap();
        }
    };
    assert!(tokio::time::timeout(Duration::from_secs(9), speaking).await.is_err());
    assert!(frozen.await.unwrap().is_err(), "the frozen one was disconnected");
    let events = pc.input.0.lock().unwrap().clone();
    assert!(events.contains(&Event::Key(0x110, false)), "the button is still down");
    assert!(events.contains(&Event::Key(60, false)), "the frozen connection still holds its key");
    assert!(!events.contains(&Event::Key(59, false)), "the living connection lost its key");
    live.request(Request::KeyEvent { key: "f1".into(), action: Press::Up }).await.unwrap();
    let events = pc.input.0.lock().unwrap().clone();
    assert!(events.contains(&Event::Key(59, false)) && events.len() < 24_000, "the text still goes on");
}

/// The removal may come between the check of the signature and the session.
#[tokio::test]
async fn a_device_removed_while_it_authenticates_stays_out() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let device = pc.app.devices.list()[0].clone();
    assert!(pc.app.revoke(&device.id).unwrap());
    assert!(phone.request(Request::Ping).await.is_err());
    let refused = pc.app.connect_device(&device).err().expect("the device is gone");
    assert_eq!(refused.code, ErrorCode::Unauthorized);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(pc.app.status().connected_devices, 0);
}

#[tokio::test]
async fn permissions_change_at_once() {
    let pc = computer().await;
    let device = key();
    let mut phone = pc.pair(&device).await;
    let id = pc.app.devices.list()[0].id.clone();
    let private = [Permission::Files, Permission::Input];
    assert!(pc.app.permit(&id, &private, true).unwrap() && !pc.app.permit("nobody", &private, true).unwrap());
    assert!(phone.request(Request::Ping).await.is_err(), "the old permissions are still in use");
    let connect = async || {
        let mut c = pc.connect().await;
        c.authenticate(&device).await.unwrap();
        c
    };
    let list = || Request::FilesList { path: "no such folder".into(), hidden: false, after: None };
    assert_eq!(code(connect().await.request(list()).await.unwrap_err()), ErrorCode::NotFound);
    assert!(pc.app.permit(&id, &private, false).unwrap());
    let mut c = connect().await;
    assert_eq!(code(c.request(list()).await.unwrap_err()), ErrorCode::Forbidden);
    let press = Request::KeyCombo { keys: "a".into() };
    assert_eq!(code(c.request(press).await.unwrap_err()), ErrorCode::Forbidden);

    // Checked with what was valid before the change.
    let old = pc.app.devices.list()[0].clone();
    pc.app.permit(&id, &private, true).unwrap();
    assert_eq!(pc.app.connect_device(&old).err().unwrap().code, ErrorCode::Failed);
}

/// A Home Assistant with one lamp. Tells what it was asked for.
async fn home_assistant() -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::<Mutex<Vec<String>>>::default();
    let log = asked.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            while stream.read_line(&mut head).await.unwrap_or(0) > 2 {
                let last = head.lines().last().unwrap().to_lowercase();
                length = last.strip_prefix("content-length: ").map_or(length, |n| n.parse().unwrap());
            }
            stream.read_exact(&mut vec![0; length]).await.unwrap();
            let path = head.split(' ').nth(1).unwrap_or_default().to_string();
            let body = if path == "/api/states" {
                r#"[{"entity_id":"light.desk","state":"on","attributes":{"friendly_name":"Desk"}}]"#
            } else {
                "[]"
            };
            log.lock().unwrap().push(path);
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.get_mut().write_all(answer.as_bytes()).await;
        }
    });
    (address, asked)
}

#[tokio::test]
async fn lights_are_for_devices_that_may_use_them() {
    use remoteanything_protocol::light::{LightChange, Secret};
    let pc = computer().await;
    let device = key();
    let mut phone = pc.pair(&device).await;
    let set = || Request::LightsSet {
        light: "ha:light.desk".into(),
        change: LightChange { on: Some(false), ..Default::default() },
    };
    let (address, asked) = home_assistant().await;
    let offered = || pc.app.features().contains(&"lights".to_string());
    assert!(!offered());
    pc.app.lights.use_home_assistant(&address, &Secret("very-secret".into()), false).await.unwrap();
    assert!(offered());
    asked.lock().unwrap().clear();
    // Pairing alone does not give them, and nothing reaches the lamp.
    for request in [Request::LightsList, set()] {
        assert_eq!(code(phone.request(request).await.unwrap_err()), ErrorCode::Forbidden);
    }
    assert!(asked.lock().unwrap().is_empty());

    let id = pc.app.devices.list()[0].id.clone();
    pc.app.permit(&id, &[Permission::Lights], true).unwrap();
    let mut phone = pc.connect().await;
    phone.authenticate(&device).await.unwrap();
    let answer = phone.request(Request::LightsList).await.unwrap();
    let Reply::Lights(lights) = &answer else { panic!("{answer:?}") };
    assert!(lights.len() == 1 && lights[0].name == "Desk" && lights[0].on);
    assert!(!format!("{answer:?}").contains("very-secret"));
    let Reply::Light(light) = phone.request(set()).await.unwrap() else { panic!() };
    assert!(light.available && !light.on);
    assert_eq!(asked.lock().unwrap().last().unwrap(), "/api/services/light/turn_off");
    let nothing = Request::LightsSet { light: "ha:light.desk".into(), change: LightChange::default() };
    assert_eq!(code(phone.request(nothing).await.unwrap_err()), ErrorCode::BadRequest);
}

/// Sends what a program with other types would send.
async fn raw(client: &mut Client, text: &str) {
    use futures_util::SinkExt;
    client.socket.send(tokio_tungstenite::tungstenite::Message::text(text)).await.unwrap();
}

#[tokio::test]
async fn other_versions_are_told_so_in_both_directions() {
    let pc = computer().await;
    let secret = pc.app.pairing.open(PairMethod::Qr);
    let mut old = pc.connect().await;
    let Request::PairRequest { method, device_name, device_key, commitment, .. } =
        raw_request(&key(), PairMethod::Qr, &[1; 32])
    else {
        unreachable!()
    };
    old.send(Request::PairRequest { protocol: 1, method, device_name, device_key, commitment })
        .await
        .unwrap();
    assert_eq!(code(old.receive().await.unwrap_err()), ErrorCode::UnsupportedProtocol);
    let mut old = pc.connect().await;
    old.send(Request::Auth { protocol: 1, device_id: "x".into(), signature: "x".into() }).await.unwrap();
    assert_eq!(code(old.receive().await.unwrap_err()), ErrorCode::UnsupportedProtocol);
    // It was no attempt to guess, and the code still works for a new client.
    assert_eq!(pc.app.pairing.secret(PairMethod::Qr), Ok(secret));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let tls = tokio_rustls::TlsAcceptor::from(pc.app.identity.tls.clone());
    tokio::spawn(async move {
        use futures_util::SinkExt;
        let stream = tls.accept(listener.accept().await.unwrap().0).await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        let hello = format!(
            r#"{{"type":"hello","protocol":1,"server_id":"a","server_name":"old","nonce":"{}"}}"#,
            encode(&[0; 32])
        );
        socket.send(tokio_tungstenite::tungstenite::Message::text(hello)).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let refused = Client::connect(&address, None).await.err().unwrap().to_string();
    assert!(refused.contains("protocol 1"), "{refused}");
}

#[tokio::test]
async fn a_device_sees_remotes_without_their_actions() {
    let pc = computer().await;
    let mut c = pc.pair(&key()).await;
    let toml = r#"
        format = 1
        id = "demo"
        name = "Demo"
        permissions = ["command", "input"]
        [[rows]]
        controls = [
          { type = "button", id = "a", label = "A", actions = [{ do = "command", argv = ["true", "SECRET"] }] },
          { type = "button", id = "b", label = "B", hold = "w" },
        ]
    "#;
    let loaded = pc.app.remotes.import(toml).unwrap();
    let get = Request::RemotesGet { remote: "demo".into() };
    assert_eq!(code(c.request(get.clone()).await.unwrap_err()), ErrorCode::NotApproved);
    pc.app.remotes.approve("demo", &loaded.hash).unwrap();
    let Reply::Remote(view) = c.request(get).await.unwrap() else { panic!() };
    assert_eq!(view.rows[0].controls.len(), 2);
    assert!(!serde_json::to_string(&view).unwrap().contains("SECRET"));

    let run =
        |control: &str| Request::RemotesRun { remote: "demo".into(), control: control.into(), value: None };
    assert!(matches!(c.request(run("a")).await.unwrap(), Reply::Run(r) if r.steps == 1));
    assert_eq!(code(c.request(run("b")).await.unwrap_err()), ErrorCode::BadRequest, "holds a key");

    // Out of range, and refused before anybody asks whether it is written yet.
    raw(&mut c, r#"{"id": 900, "type": "power.schedule", "action": "power_off", "after_s": 86401}"#).await;
    assert_eq!(code(c.receive().await.unwrap_err()), ErrorCode::BadRequest);
}

#[cfg(unix)]
#[tokio::test]
async fn processes_are_listed_and_ended() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let mut child = std::process::Command::new("sleep").arg("60").spawn().unwrap();
    let list = Request::ProcessesList { search: "sleep".into() };
    let Reply::Processes(found) = phone.request(list).await.unwrap() else { panic!() };
    let process = found.processes.iter().find(|p| p.pid == child.id()).unwrap().id.clone();
    phone.request(Request::ProcessesEnd { process: process.clone(), force: false }).await.unwrap();
    assert!(!child.wait().unwrap().success());
    let again = phone.request(Request::ProcessesEnd { process, force: true }).await.unwrap_err();
    assert_eq!(code(again), ErrorCode::NotFound);
    let log = pc.app.log.tail(2);
    assert!(log.iter().all(|e| e.target == "processes/end") && log[0].ok && !log[1].ok);
}

#[tokio::test]
async fn power_is_scheduled_cancelled_and_given_up() {
    let pc = computer().await;
    // Everything is only pretended here.
    assert!(pc.app.config.power_dry_run);
    let mut phone = pc.pair(&key()).await;
    let Reply::PowerState(state) = phone.request(Request::PowerGet).await.unwrap() else { panic!() };
    let Some(&action) = state.actions.iter().find(|a| **a == PowerAction::PowerOff) else {
        eprintln!("this computer cannot be turned off, scheduling was not tested");
        return;
    };
    let schedule = |after_s| Request::PowerSchedule { action, after_s };
    let scheduled = async |phone: &mut Client| {
        let Reply::PowerState(s) = phone.request(Request::PowerGet).await.unwrap() else { panic!() };
        s.scheduled
    };
    let count = || pc.app.log.tail(100).iter().filter(|e| e.target == "power/power_off").count();
    assert_eq!(code(phone.request(schedule(0)).await.unwrap_err()), ErrorCode::BadRequest);
    phone.request(schedule(5000)).await.unwrap();
    phone.request(schedule(1)).await.unwrap();
    assert_eq!(scheduled(&mut phone).await.unwrap().in_s, 1);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!((scheduled(&mut phone).await, count()), (None, 1));

    phone.request(schedule(1)).await.unwrap();
    phone.request(Request::PowerCancel).await.unwrap();
    phone.request(schedule(1)).await.unwrap();
    let id = pc.app.devices.list()[0].id.clone();
    assert!(pc.app.revoke(&id).unwrap());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(count(), 1);
}

#[tokio::test]
async fn controls_take_values_and_show_them() {
    use remoteanything_protocol::remote::{RemoteState, Value};
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| plain(&dir.path().join(name));
    std::fs::write(file("lamp"), "off").unwrap();
    std::fs::write(file("rooms"), "k\tKitchen\nb\tBath").unwrap();
    let (lamp, rooms, log) = (file("lamp"), file("rooms"), file("log"));
    let toml = format!(
        r#"
        format = 1
        id = "home"
        name = "Home"
        permissions = ["command"]
        [[rows]]
        controls = [
          {{ type = "toggle", id = "lamp", label = "Lamp", state = {{ from = "command", argv = ["cat", "{lamp}"], every_s = 3600 }},
             on = [{{ do = "script", interpreter = "sh", source = "echo on >{lamp}" }}],
             off = [{{ do = "script", interpreter = "sh", source = "echo off >{lamp}" }}] }},
          {{ type = "slider", id = "level", label = "Level", min = 0, max = 1, step = 0.1,
             actions = [{{ do = "command", argv = ["tee", "{log}"] }}, {{ do = "command", argv = ["echo", "level {{value}}"] }}] }},
          {{ type = "list", id = "room", label = "Room", source = {{ from = "command", argv = ["cat", "{rooms}"] }},
             actions = [{{ do = "script", interpreter = "sh", source = "echo \"$VALUE\"" }}] }},
          {{ type = "field", id = "say", label = "Say", actions = [{{ do = "command", argv = ["printf", "%s", "{{value}}"] }}] }},
          {{ type = "value", id = "text", state = {{ from = "command", argv = ["cat", "{lamp}"], every_s = 3600 }} }},
          {{ type = "value", id = "broken", state = {{ from = "command", argv = ["cat", "/secret/path"] }} }},
        ]
        "#
    );
    let run =
        |control: &str, value| Request::RemotesRun { remote: "home".into(), control: control.into(), value };
    let loaded = pc.app.remotes.import(&toml).unwrap();
    let watch = || Request::Watch { topics: vec![Topic::State], remote: Some("home".into()) };
    assert_eq!(code(phone.request(watch()).await.unwrap_err()), ErrorCode::NotApproved);
    pc.app.remotes.approve("home", &loaded.hash).unwrap();
    let nothing = Request::Watch { topics: vec![Topic::State], remote: None };
    assert_eq!(code(phone.request(nothing).await.unwrap_err()), ErrorCode::BadRequest);

    let text = |t: &str| Some(Value::Text(t.into()));
    for (control, value, expected) in [
        ("level", Some(Value::Number(0.1 + 0.2)), "level 0.3\n"),
        ("room", text("b"), "b\n"),
        ("say", text("$(id); --x"), "$(id); --x"),
    ] {
        let Reply::Run(report) = phone.request(run(control, value)).await.unwrap() else { panic!() };
        assert_eq!(report.output, expected);
    }
    for (control, value) in [
        ("level", Some(Value::Number(0.25))),
        ("level", Some(Value::Number(2.0))),
        ("level", None),
        ("room", text("garden")),
        ("say", text("two\nlines")),
        ("lamp", text("on")),
        ("text", None),
    ] {
        let e = phone.request(run(control, value.clone())).await.unwrap_err();
        assert_eq!(code(e), ErrorCode::BadRequest, "{control} {value:?}");
    }
    assert_eq!(code(phone.request(run("none", None)).await.unwrap_err()), ErrorCode::NotFound);

    let caller = pc.app.connect_device(&pc.app.devices.list()[0]).unwrap();
    let events = Arc::new(remoteanything_daemon::events::Latest::default());
    let topics = vec![Topic::State];
    let _watch = pc.app.observe(&caller.caller, topics, Some("home".into()), events.clone()).await.unwrap();
    let until = async |fits: &dyn Fn(&RemoteState) -> bool| {
        let work = async {
            loop {
                let event = events.next().await;
                let ServerMessage::Event { data: Reply::State(s) } = event else { panic!("{event:?}") };
                if fits(&s) {
                    return s;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(5), work).await.expect("this state does not come")
    };
    let first = until(&|s| s.errors.contains_key("broken")).await;
    assert_eq!(first.values["lamp"], Value::Bool(false));
    assert_eq!(first.values["text"], Value::Text("off".into()));
    assert_eq!(first.items["room"][1].label, "Bath");
    assert!(!first.errors["broken"].contains("secret"), "{first:?}");
    // Read again at once after an action, although it is not due for an hour.
    phone.request(run("lamp", Some(Value::Bool(true)))).await.unwrap();
    let now = until(&|s| s.values.get("lamp") == Some(&Value::Bool(true))).await;
    assert_eq!(now.errors.len(), 1);
    // Nothing is read any more once the approval is gone.
    pc.app.remotes.disable("home").unwrap();
    phone.request(run("lamp", Some(Value::Bool(false)))).await.unwrap_err();
    let end = until(&|s| s.values.is_empty()).await;
    assert_eq!(end.errors["lamp"], "not approved");
}

#[tokio::test]
async fn computers_to_wake_are_kept() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let add = |mac: &str| Request::WakeAdd { name: "Server".into(), mac: mac.into() };
    assert_eq!(code(phone.request(add("x")).await.unwrap_err()), ErrorCode::BadRequest);
    let Reply::Wake(list) = phone.request(add("02:00:00:00:00:01")).await.unwrap() else { panic!() };
    let machine = list.machines[0].id.clone();
    // It listens nowhere but on loopback, so nothing is sent.
    let e = phone.request(Request::WakeSend { machine: machine.clone() }).await.unwrap_err();
    assert_eq!(code(e), ErrorCode::Unavailable);
    phone.request(Request::WakeRemove { machine: machine.clone() }).await.unwrap();
    assert_eq!(code(phone.request(Request::WakeSend { machine }).await.unwrap_err()), ErrorCode::NotFound);
}

impl Computer {
    /// Uses a link like a shortcut on a phone. Returns the status and the body.
    async fn run(&self, body: &str) -> (u16, String) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut tls, _) = remoteanything_client::secure(&self.address, None).await.unwrap();
        let head = format!("POST /run HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n", self.address);
        let request = format!("{head}Content-Length: {}\r\n\r\n{body}", body.len());
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tls.read_to_end(&mut answer).await;
        let answer = String::from_utf8(answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), body.into())
    }
}

#[tokio::test]
async fn links_press_one_button_until_something_changes() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let device = pc.app.devices.list()[0].id.clone();
    let toml = |label: &str| {
        format!(
            "format = 1\nid = \"keys\"\nname = \"Keys\"\npermissions = [\"input\"]\n[[rows]]\ncontrols = [\
             {{ type = \"button\", id = \"a\", label = \"{label}\", actions = [{{ do = \"keys\", keys = \"a\" }}] }}]"
        )
    };
    let approve = |label: &str| {
        let loaded = pc.app.remotes.import(&toml(label)).unwrap();
        pc.app.remotes.approve("keys", &loaded.hash).unwrap();
        pc.app.check_links();
    };
    approve("A");
    let create = |control: &str| Request::LinksCreate {
        name: "Door".into(),
        remote: "keys".into(),
        control: control.into(),
        value: None,
        valid_s: 3600,
    };
    assert_eq!(code(phone.request(create("none")).await.unwrap_err()), ErrorCode::NotFound);
    let Reply::Link(link) = phone.request(create("a")).await.unwrap() else { panic!() };
    let secret = link.url.unwrap().strip_prefix("/#run?s=").unwrap().to_string();
    let (look, press) =
        (format!(r#"{{"secret":"{secret}"}}"#), format!(r#"{{"secret":"{secret}","press":true}}"#));

    let (status, body) = pc.run(&look).await;
    assert!(status == 200 && body.contains("\"Door\"") && !body.contains("keys"), "{body}");
    assert!(pc.input.0.lock().unwrap().is_empty(), "looking presses nothing");
    assert_eq!(pc.run(&press).await.0, 200);
    assert!(!pc.input.0.lock().unwrap().is_empty());
    let Reply::Links(list) = phone.request(Request::LinksList).await.unwrap() else { panic!() };
    assert!(list[0].last_used.is_some() && list[0].url.is_none() && !list[0].broken);
    let stored = std::fs::read_to_string(pc.dir.path().join("state/links.json")).unwrap();
    assert!(!stored.contains(&secret));
    assert!(pc.app.log.tail(5).iter().any(|e| e.target == "keys/a" && e.actor.contains("Door")));

    // Changed and changed back.
    pc.input.0.lock().unwrap().clear();
    approve("B");
    approve("A");
    for _ in 0..6 {
        assert_eq!(pc.run(&press).await.0, 404, "a broken link blocks nobody");
    }

    // Lost a permission and got it back.
    let Reply::Link(link) = phone.request(create("a")).await.unwrap() else { panic!() };
    let second = link.url.unwrap().replace("/#run?s=", "");
    let second = format!(r#"{{"secret":"{second}","press":true}}"#);
    pc.app.permit(&device, &[Permission::Input], false).unwrap();
    pc.app.permit(&device, &[Permission::Input], true).unwrap();
    assert_eq!(pc.run(&second).await.0, 404);
    assert!(pc.input.0.lock().unwrap().is_empty());

    assert_eq!(pc.run("{}").await.0, 400);
    assert_eq!(pc.run(&"x".repeat(5000)).await.0, 400);
    let guess = format!(r#"{{"secret":"{}"}}"#, encode(&random::<32>()));
    for _ in 0..5 {
        assert_eq!(pc.run(&guess).await.0, 404);
    }
    assert_eq!(pc.run(&guess).await.0, 429);
    pc.app.revoke(&device).unwrap();
    assert_eq!(std::fs::read_to_string(pc.dir.path().join("state/links.json")).unwrap(), "[]");
}

/// A remote called `mine` with the button `a`.
fn mine(head: &str, actions: &str) -> Box<Remote> {
    let toml = format!(
        "format = 1\nid = \"mine\"\nname = \"Mine\"\n{head}\n[[rows]]\ncontrols = [\
         {{ type = \"button\", id = \"a\", label = \"A\", actions = [{actions}] }}]"
    );
    Box::new(Remote::from_toml(&toml).unwrap())
}

const PRESS_A: &str = r#"{ do = "keys", keys = "a" }"#;

fn save(remote: &Remote) -> Request {
    Request::RemotesSave { remote: Box::new(remote.clone()) }
}

fn run_mine() -> Request {
    Request::RemotesRun { remote: "mine".into(), control: "a".into(), value: None }
}

#[tokio::test]
async fn a_phone_makes_a_remote_that_waits_for_approval() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let mut other = pc.pair(&key()).await;
    let command = r#"{ do = "command", argv = ["true"] }"#;
    let remote = mine("permissions = [\"input\", \"command\"]", &format!("{PRESS_A}, {command}"));
    let waiting = Reply::Saved(Saved { approved: false, waits_for: [Permission::Command].into() });
    assert_eq!(phone.request(save(&remote)).await.unwrap(), waiting);
    assert_eq!(code(phone.request(run_mine()).await.unwrap_err()), ErrorCode::NotApproved);
    let draft = || Request::RemotesDraft { remote: "mine".into() };
    assert_eq!(phone.request(draft()).await.unwrap(), Reply::Draft(remote.clone()));
    assert_eq!(code(other.request(save(&remote)).await.unwrap_err()), ErrorCode::Forbidden);

    let approve = || pc.app.remotes.approve("mine", &pc.app.remotes.get("mine").unwrap().hash).unwrap();
    approve();
    phone.request(run_mine()).await.unwrap();
    // It still belongs to the phone, but the approval does not follow a change.
    let mut renamed = remote.clone();
    renamed.name = "Better".into();
    assert_eq!(phone.request(save(&renamed)).await.unwrap(), waiting);
    assert_eq!(code(phone.request(run_mine()).await.unwrap_err()), ErrorCode::NotApproved);
    approve();
    assert_eq!(code(other.request(save(&remote)).await.unwrap_err()), ErrorCode::Forbidden);
    assert_eq!(code(other.request(draft()).await.unwrap_err()), ErrorCode::NotFound);
    let remove = || Request::RemotesRemove { remote: "mine".into() };
    assert_eq!(code(other.request(remove()).await.unwrap_err()), ErrorCode::NotFound);
    phone.request(remove()).await.unwrap();
    assert_eq!(code(phone.request(run_mine()).await.unwrap_err()), ErrorCode::NotFound);
}

#[tokio::test]
async fn a_simple_remote_of_a_phone_works_at_once() {
    let pc = computer().await;
    let (first, second) = (key(), key());
    let mut phone = pc.pair(&first).await;
    let author = pc.app.devices.list()[0].id.clone();
    let mut other = pc.pair(&second).await;
    let reader = pc.app.devices.list().into_iter().find(|d| d.id != author).unwrap().id;
    let simple = mine("permissions = [\"input\"]", PRESS_A);
    let works = Reply::Saved(Saved { approved: true, ..Default::default() });
    assert_eq!(phone.request(save(&simple)).await.unwrap(), works);
    phone.request(run_mine()).await.unwrap();
    other.request(run_mine()).await.unwrap();
    for (client, own) in [(&mut phone, true), (&mut other, false)] {
        let Reply::Remotes(all) = client.request(Request::RemotesList).await.unwrap() else { panic!() };
        assert!(all[0].approved && all[0].unreviewed && all[0].own == own);
    }

    // Nobody gets more through it: not another phone, an assistant or a link.
    pc.app.permit(&reader, &[Permission::Input], false).unwrap();
    let mut other = pc.connect().await;
    other.authenticate(&second).await.unwrap();
    assert_eq!(code(other.request(run_mine()).await.unwrap_err()), ErrorCode::Forbidden);
    let assistant = pc.app.connect_assistant();
    let run = pc.app.run(&assistant.caller, "mine", "a", None).await;
    assert_eq!(run.unwrap_err().code, ErrorCode::NotApproved);
    let link = Request::LinksCreate {
        name: "Door".into(),
        remote: "mine".into(),
        control: "a".into(),
        value: None,
        valid_s: 3600,
    };
    assert_eq!(code(phone.request(link).await.unwrap_err()), ErrorCode::NotApproved);

    // A command that is added later waits.
    let mut more = simple.clone();
    more.permissions.insert(Permission::Command);
    assert_ne!(phone.request(save(&more)).await.unwrap(), works);
    assert_eq!(code(phone.request(run_mine()).await.unwrap_err()), ErrorCode::NotApproved);
    assert_eq!(phone.request(save(&simple)).await.unwrap(), works);

    // What is switched off at the computer stays off.
    pc.app.remotes.disable("mine").unwrap();
    assert_eq!(code(phone.request(run_mine()).await.unwrap_err()), ErrorCode::NotApproved);
    assert_eq!(code(phone.request(save(&simple)).await.unwrap_err()), ErrorCode::Forbidden);
}

#[tokio::test]
async fn keys_for_a_window_need_the_permission_for_windows() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let author = pc.app.devices.list()[0].id.clone();
    let second = key();
    pc.pair(&second).await;
    let reader = pc.app.devices.list().into_iter().find(|d| d.id != author).unwrap().id;
    pc.app.permit(&reader, &[Permission::Windows], false).unwrap();
    let mut other = pc.connect().await;
    other.authenticate(&second).await.unwrap();
    let head = "permissions = [\"input\"]\napps = [\"some.editor\"]";
    phone.request(save(&mine(head, PRESS_A))).await.unwrap();
    other.request(run_mine()).await.unwrap();
    phone.request(save(&mine(&format!("{head}\nfocus = true"), PRESS_A))).await.unwrap();
    assert_eq!(code(other.request(run_mine()).await.unwrap_err()), ErrorCode::Forbidden);
}

#[tokio::test]
async fn a_run_ends_when_the_remote_changes() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let mut other = pc.pair(&key()).await;
    let slow =
        mine("permissions = [\"input\"]", &format!("{PRESS_A}, {{ do = \"wait\", ms = 600 }}, {PRESS_A}"));
    phone.request(save(&slow)).await.unwrap();
    let mut renamed = slow.clone();
    renamed.name = "Better".into();
    let (run, saved) = tokio::join!(other.request(run_mine()), async {
        tokio::time::sleep(Duration::from_millis(250)).await;
        phone.request(save(&renamed)).await
    });
    assert_eq!(saved.unwrap(), Reply::Saved(Saved { approved: true, ..Default::default() }));
    assert_eq!(code(run.unwrap_err()), ErrorCode::NotApproved);
    other.request(run_mine()).await.unwrap();
}

#[tokio::test]
async fn a_remote_stops_when_its_author_loses_the_permission() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let author = pc.app.devices.list()[0].id.clone();
    let mut other = pc.pair(&key()).await;
    let slow =
        mine("permissions = [\"input\"]", &format!("{PRESS_A}, {{ do = \"wait\", ms = 600 }}, {PRESS_A}"));
    phone.request(save(&slow)).await.unwrap();
    let pressed = || pc.input.0.lock().unwrap().len();
    other.request(run_mine()).await.unwrap();
    let whole = pressed();
    // While another phone is in the middle of it.
    let (run, ()) = tokio::join!(other.request(run_mine()), async {
        tokio::time::sleep(Duration::from_millis(250)).await;
        pc.app.permit(&author, &[Permission::Input], false).unwrap();
    });
    assert_eq!(code(run.unwrap_err()), ErrorCode::NotApproved);
    assert_eq!(pressed(), whole + whole / 2, "the second key was not pressed");
    pc.app.permit(&author, &[Permission::Input], true).unwrap();
    other.request(run_mine()).await.unwrap();
    pc.app.revoke(&author).unwrap();
    assert_eq!(code(other.request(run_mine()).await.unwrap_err()), ErrorCode::NotApproved);
}

fn enable(remote: &str) -> Request {
    Request::CatalogueEnable { remote: remote.into() }
}

fn disable(remote: &str) -> Request {
    Request::CatalogueDisable { remote: remote.into() }
}

async fn ids(phone: &mut Client) -> Vec<String> {
    let Reply::Remotes(all) = phone.request(Request::RemotesList).await.unwrap() else { panic!() };
    assert!(all.iter().all(|r| r.approved));
    all.into_iter().map(|r| r.id).collect()
}

fn run(remote: &str, control: &str) -> Request {
    Request::RemotesRun { remote: remote.into(), control: control.into(), value: None }
}

#[tokio::test]
async fn ready_made_remotes_need_one_yes_on_the_computer() {
    let pc = computer().await;
    let mut phone = pc.pair(&key()).await;
    let offered = || pc.app.features().contains(&"catalogue".to_string());
    for allowed in [None, Some(false)] {
        if let Some(allowed) = allowed {
            pc.app.remotes.allow_ready(allowed).unwrap();
        }
        assert!(!offered() && ids(&mut phone).await.is_empty());
        for request in [Request::CatalogueList, enable("projector"), disable("projector")] {
            assert_eq!(code(phone.request(request).await.unwrap_err()), ErrorCode::Unavailable);
        }
        let get = Request::RemotesGet { remote: "projector".into() };
        assert_eq!(code(phone.request(get).await.unwrap_err()), ErrorCode::NotApproved);
        assert_eq!(code(phone.request(run("projector", "next")).await.unwrap_err()), ErrorCode::NotApproved);
    }
    pc.app.remotes.allow_ready(true).unwrap();
    assert!(offered());

    // Which are on by themselves depends on the computer that runs the test.
    phone.request(enable("projector")).await.unwrap();
    assert!(ids(&mut phone).await.contains(&"projector".into()));
    phone.request(run("projector", "next")).await.unwrap();
    assert!(!pc.input.0.lock().unwrap().is_empty());
    let Reply::Catalogue(all) = phone.request(Request::CatalogueList).await.unwrap() else { panic!() };
    let projector = all.iter().find(|r| r.id == "projector").unwrap();
    assert!(projector.on && projector.missing_programs.is_empty());
    assert!(projector.translations["cs"].contains_key(&projector.name));
    assert!(all.iter().all(|r| r.id != "hue"), "nothing to turn on before it is filled in");
    let bytes = serde_json::to_vec(&all).unwrap().len();
    assert!(bytes < remoteanything_protocol::MAX_MESSAGE_BYTES * 3 / 4, "{bytes}");

    phone.request(disable("projector")).await.unwrap();
    assert!(!ids(&mut phone).await.contains(&"projector".into()));
    assert_eq!(code(phone.request(run("projector", "next")).await.unwrap_err()), ErrorCode::NotApproved);
    assert_eq!(code(phone.request(enable("hue")).await.unwrap_err()), ErrorCode::Unavailable);
    assert_eq!(code(phone.request(enable("nothing")).await.unwrap_err()), ErrorCode::NotFound);

    // Taking the yes back ends all of them at once.
    phone.request(enable("projector")).await.unwrap();
    pc.app.remotes.allow_ready(false).unwrap();
    assert_eq!(code(phone.request(run("projector", "next")).await.unwrap_err()), ErrorCode::NotApproved);
}

#[tokio::test]
async fn a_ready_made_remote_gives_no_permission() {
    // Reads something about the computer, or presses a key where that is not there.
    let (offered, control) = if cfg!(windows) { ("slides", "next") } else { ("performance", "load") };
    let pc = computer().await;
    pc.app.remotes.allow_ready(true).unwrap();
    let mut full = pc.pair(&key()).await;
    for id in [offered, "projector"] {
        full.request(enable(id)).await.unwrap();
    }
    let hue = pc.app.remotes.get("hue").unwrap();
    pc.app.remotes.approve("hue", &hue.hash).unwrap();

    let device = key();
    drop(pc.pair(&device).await);
    let id = handshake::device_id(device.verifying_key().as_bytes());
    let mut record = pc.app.devices.get(&id).unwrap();
    record.permissions = vec![Permission::Audio];
    pc.app.devices.add(record).unwrap();
    let mut phone = pc.connect().await;
    phone.authenticate(&device).await.unwrap();

    // It sees what is on, and can change and use none of it.
    assert!(ids(&mut phone).await.contains(&offered.into()));
    for request in [Request::CatalogueList, enable("vlc"), disable("projector")] {
        assert_eq!(code(phone.request(request).await.unwrap_err()), ErrorCode::Forbidden);
    }
    for (remote, control) in [(offered, control), ("hue", "read"), ("projector", "next")] {
        assert_eq!(code(phone.request(run(remote, control)).await.unwrap_err()), ErrorCode::Forbidden);
        let state = Request::Watch { topics: vec![Topic::State], remote: Some(remote.into()) };
        assert_eq!(code(phone.request(state).await.unwrap_err()), ErrorCode::Forbidden);
    }
    assert!(pc.input.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_file_cannot_pass_for_a_ready_made_remote() {
    let pc = computer().await;
    pc.app.remotes.allow_ready(true).unwrap();
    let mut phone = pc.pair(&key()).await;
    phone.request(enable("projector")).await.unwrap();

    // Neither saved nor written into the folder by other means.
    let mut remote = pc.app.remotes.get("projector").unwrap().remote;
    remote.name = "Mine".into();
    let save = Request::RemotesSave { remote: Box::new(remote.clone()) };
    assert_eq!(code(phone.request(save).await.unwrap_err()), ErrorCode::Forbidden);
    let file = Dirs::new(Some(pc.dir.path())).unwrap().remotes().join("projector.toml");
    std::fs::write(&file, remote.to_toml().unwrap()).unwrap();
    assert_eq!(code(phone.request(run("projector", "next")).await.unwrap_err()), ErrorCode::NotApproved);
    for request in [enable("projector"), disable("projector")] {
        assert_eq!(code(phone.request(request).await.unwrap_err()), ErrorCode::Forbidden);
    }
    assert!(!pc.app.remotes.get("projector").unwrap().approved);
    let Reply::Catalogue(all) = phone.request(Request::CatalogueList).await.unwrap() else { panic!() };
    assert!(all.iter().all(|r| r.id != "projector"), "the version of the person is in the other list");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), remote.to_toml().unwrap());

    std::fs::remove_file(&file).unwrap();
    phone.request(run("projector", "next")).await.unwrap();
}

#[tokio::test]
async fn the_active_application_brings_only_approved_remotes() {
    use remoteanything_daemon::windows::{Window, Windows};
    let pc = computer().await;
    let toml = "format = 1\nid = \"mine\"\nname = \"Mine\"\napps = [\"some.editor\"]\n[[rows]]\n\
                controls = [{ type = \"label\", text = \"hi\" }]";
    let loaded = pc.app.remotes.import(toml).unwrap();
    let window = Window {
        id: "1".into(),
        title: "Text".into(),
        app: "some.editor".into(),
        window_class: String::new(),
        active: true,
        minimized: false,
        maximized: false,
        fullscreen: false,
        desktops: Vec::new(),
    };
    let now = Windows { windows: vec![window], ..Windows::default() };
    let assistant = pc.app.connect_assistant();
    assert!(pc.app.active(&assistant.caller, &now).await.remotes.is_empty());
    pc.app.remotes.approve("mine", &loaded.hash).unwrap();
    assert_eq!(pc.app.active(&assistant.caller, &now).await.remotes, ["mine"]);
}
