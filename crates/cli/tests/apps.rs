//! Applications of a made up desktop. Alone in its file, because it changes
//! the environment of the whole process.

#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use remoteanything_client::{Client, Refused, secure};
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::InputHandle;
use remoteanything_daemon::pairing::Decision;
use remoteanything_daemon::server;
use remoteanything_protocol::message::{ErrorCode, PairMethod, Permission, Reply, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
#[allow(unsafe_code)]
fn applications() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let picture = dir.path().join("icon.svg");
    write("icon.svg", "<svg/>");
    let entry = |more: &str| format!("[Desktop Entry]\nType=Application\nName=Try\n{more}\n");
    write("data/applications/try.desktop", &entry(&format!("Icon={}", picture.display())));
    write("data/applications/secret.desktop", &entry("NoDisplay=true"));
    // Stands for the desktop: notes what it is asked to start.
    write("bin/kstart", &format!("#!/bin/sh\necho \"$@\" >>{}/started\n", dir.path().display()));
    // SAFETY: no other thread exists yet.
    unsafe {
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", dir.path().join("bin").display()));
        std::env::set_var("XDG_DATA_HOME", dir.path().join("data"));
        std::env::set_var("XDG_DATA_DIRS", dir.path().join("none"));
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("none"));
    }
    tokio::runtime::Runtime::new().unwrap().block_on(check(dir.path()));
}

async fn check(dir: &std::path::Path) {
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
    assert_eq!(app.devices.list()[0].permissions, Permission::ALL, "everything was allowed");

    let Reply::Apps(apps) = phone.request(Request::AppsList).await.unwrap() else { panic!() };
    assert_eq!(apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["try"]);
    let icon = apps[0].icon_url.clone().unwrap();

    phone.request(Request::AppsStart { app: "try".into() }).await.unwrap();
    for unknown in ["secret", "--help", "../try", ""] {
        let e = phone.request(Request::AppsStart { app: unknown.into() }).await.unwrap_err();
        assert_eq!(e.downcast::<Refused>().unwrap().code, ErrorCode::NotFound, "{unknown:?}");
    }
    assert_eq!(std::fs::read_to_string(dir.join("started")).unwrap(), "--application=try\n");
    assert_eq!(app.log.tail(5).last().unwrap().target, "apps/try");

    let get = async |path: &str, more: &str| {
        let (mut tls, _) = secure(&address, None).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{more}\r\n");
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tls.read_to_end(&mut answer).await;
        String::from_utf8_lossy(&answer).into_owned()
    };
    let picture = get(&icon, "").await;
    assert!(picture.starts_with("HTTP/1.1 200") && picture.ends_with("<svg/>"), "{picture}");
    assert!(picture.contains("sandbox") && picture.contains("cross-origin-resource-policy: same-origin"));
    let other = icon.replace("/app/try", "/app/secret");
    let guessed = format!("/t/{}/app/try", "A".repeat(43));
    for wrong in [other.as_str(), &guessed, "/t/", "/t/x", "/t/x/app/try"] {
        assert!(get(wrong, "").await.starts_with("HTTP/1.1 404"), "{wrong}");
    }
    assert!(get(&icon, "Origin: https://example.org\r\n").await.starts_with("HTTP/1.1 403"));

    // The address dies with the permission or the connection.
    phone.close().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(get(&icon, "").await.starts_with("HTTP/1.1 404"));
}
