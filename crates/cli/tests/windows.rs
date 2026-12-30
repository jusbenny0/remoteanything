//! Windows and the clipboard in a KWin of their own, started by `scripts/test-windows.sh`.

use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use remoteanything_client::{Client, Refused};
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::InputHandle;
use remoteanything_daemon::pairing::Decision;
use remoteanything_daemon::server;
use remoteanything_protocol::computer::{Window, WindowAction, Windows};
use remoteanything_protocol::message::{ErrorCode, PairMethod, Reply, Request, Topic};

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
async fn desktop(dir: &std::path::Path) -> (Arc<App>, Client) {
    // Never the windows or the clipboard of whoever runs the tests.
    assert!(std::env::var_os("REMOTEANYTHING_OWN_KWIN").is_some(), "use scripts/test-windows.sh");
    let config = Config { discovery: Announce::Off, ..Config::default() };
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
    (app, phone)
}

#[tokio::test]
#[ignore = "needs KWin, see scripts/test-windows.sh"]
async fn clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut phone) = desktop(dir.path()).await;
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
    let (app, mut phone) = desktop(dir.path()).await;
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

    let desktop = now.desktops.iter().find(|d| d.active).unwrap().id.clone();
    phone.request(Request::DesktopsSwitch { desktop }).await.unwrap();
    for gone in ["{00000000-0000-0000-0000-000000000000}", "x"] {
        let e = phone.request(control(gone, WindowAction::Close)).await.unwrap_err();
        assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::NotFound);
    }

    // The agent tells about a change by itself.
    let caller = app.connect_device(&app.devices.list()[0]).unwrap();
    let events = Arc::new(remoteanything_daemon::events::Latest::default());
    let _watch = app.observe(&caller.caller, vec![Topic::Windows], events.clone()).await.unwrap();
    let first = serde_json::to_string(&events.next().await).unwrap();
    assert!(first.contains("\"One\"") && first.contains("\"Two\""), "{first}");
    phone.request(control(&two, WindowAction::Close)).await.unwrap();
    until(&mut phone, "Two", |w| w.is_none()).await;
    let next = tokio::time::timeout(Duration::from_secs(2), events.next()).await.unwrap();
    assert!(!serde_json::to_string(&next).unwrap().contains("\"Two\""));
    app.desk.close().await;
}
