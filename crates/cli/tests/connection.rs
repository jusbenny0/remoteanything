//! Client and daemon talking to each other over a real TLS socket.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::SigningKey;
use remoteanything_client::{Client, Refused};
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::Config;
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::layouts::Fixed;
use remoteanything_daemon::input::typing::LayoutName;
use remoteanything_daemon::input::{Engine, Event, InputHandle, Pace, Sink};
use remoteanything_daemon::server;
use remoteanything_protocol::handshake::{decode, encode};
use remoteanything_protocol::message::{
    ErrorCode, MediaCommand, Permission, PowerAction, Press, Reply, Request, VolumeChange,
};

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Sink for Recorder {
    fn emit(&mut self, frame: &[Event]) -> std::io::Result<()> {
        self.0.lock().unwrap().extend_from_slice(frame);
        Ok(())
    }
}

struct Computer {
    app: Arc<App>,
    address: String,
    input: Recorder,
    _dir: tempfile::TempDir,
}

/// A daemon on a random loopback port whose input is only recorded.
async fn computer() -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(dir.path())).unwrap();
    let input = Recorder::default();
    let sink = input.clone();
    let handle = InputHandle::start(Box::new(move || {
        let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
        let layouts = Fixed(vec![LayoutName::parse("cz")]);
        Ok(Engine::new(Box::new(sink.clone()), Box::new(layouts), pace))
    }));
    let config = Config { power_dry_run: true, discovery: false, name: "test".into(), ..Config::default() };
    let app = Arc::new(App::new(&dirs, config, handle).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let serving = app.clone();
    tokio::spawn(async move {
        while let Ok((stream, peer)) = listener.accept().await {
            tokio::spawn(server::serve(serving.clone(), stream, peer.ip()));
        }
    });
    Computer { app, address, input, _dir: dir }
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
        let secret = self.app.pairing.open();
        let mut c = Client::connect(&self.address, Some(self.app.identity.fingerprint)).await.unwrap();
        let shown = c.request_pairing(key, "Phone", Some(&secret)).await.unwrap();
        let ask = self.app.pairing.wait_for_ask().await.unwrap();
        assert_eq!((ask.code.as_str(), ask.device_name.as_str()), (shown.as_str(), "Phone"));
        assert!(self.app.pairing.decide(&ask.device_id, true));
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
        Request::RemotesRun { remote: text(), control: text() },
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
async fn pairing_needs_an_open_window_the_secret_and_a_person() {
    let pc = computer().await;
    let closed = pc.connect().await.request_pairing(&key(), "Phone", None).await.unwrap_err();
    assert_eq!(code(closed), ErrorCode::PairingClosed);

    pc.app.pairing.open();
    let wrong = pc.connect().await.request_pairing(&key(), "Phone", Some(&[0; 16])).await.unwrap_err();
    assert_eq!(code(wrong), ErrorCode::PairingRejected);

    let device = key();
    let mut c = pc.connect().await;
    c.request_pairing(&device, "Phone", None).await.unwrap();
    let ask = pc.app.pairing.wait_for_ask().await.unwrap();
    assert!(pc.app.pairing.decide(&ask.device_id, false));
    assert_eq!(code(c.finish_pairing().await.unwrap_err()), ErrorCode::PairingRejected);
    assert!(pc.app.devices.list().is_empty());
    let unknown = pc.connect().await.authenticate(&device).await.unwrap_err();
    assert_eq!(code(unknown), ErrorCode::Unauthorized);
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

#[tokio::test]
async fn revoking_ends_the_connection_and_the_access() {
    let pc = computer().await;
    let device = key();
    let mut c = pc.pair(&device).await;
    let id = pc.app.devices.list()[0].id.clone();
    assert!(pc.app.revoke(&id).unwrap());
    let ended = tokio::time::timeout(Duration::from_secs(2), c.receive()).await.unwrap().unwrap_err();
    assert_eq!(code(ended), ErrorCode::Unauthorized);
    assert_eq!(code(pc.connect().await.authenticate(&device).await.unwrap_err()), ErrorCode::Unauthorized);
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
    let run = || Request::RemotesRun { remote: "sh".into(), control: "go".into() };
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

#[tokio::test]
async fn encodings_have_fixed_sizes() {
    assert!(decode::<32>(&encode(&[1; 31])).is_err());
}
