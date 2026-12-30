//! Files of a made up folder. Alone in its file, because it changes the
//! environment of the whole process.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed25519_dalek::SigningKey;
use remoteanything_client::{Client, Refused, secure};
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::{Dirs, random};
use remoteanything_daemon::input::InputHandle;
use remoteanything_daemon::pairing::Decision;
use remoteanything_daemon::server;
use remoteanything_protocol::computer::Transfer;
use remoteanything_protocol::message::{ErrorCode, PairMethod, Permission, Reply, Request};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Windows allows no quotation marks in names.
const TEXT: &str = if cfg!(windows) { "žluťoučký 'kůň'.txt" } else { "žluťoučký \"kůň\".txt" };
const BIG: u64 = 48 * 1024 * 1024;

#[test]
fn files() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("Shared");
    std::fs::create_dir_all(shared.join("sub")).unwrap();
    std::fs::create_dir(dir.path().join("bin")).unwrap();
    std::fs::write(shared.join(TEXT), "0123456789").unwrap();
    std::fs::write(shared.join("tool.sh"), "").unwrap();
    std::fs::File::create(shared.join("big")).unwrap().set_len(BIG).unwrap();
    #[cfg(unix)]
    pretend_desktop(dir.path());
    tokio::runtime::Runtime::new().unwrap().block_on(check(dir.path()));
}

/// Stands for the desktop: notes what it is asked to open.
#[cfg(unix)]
#[allow(unsafe_code)]
fn pretend_desktop(dir: &Path) {
    let open = dir.join("bin/xdg-open");
    std::fs::write(&open, format!("#!/bin/sh\necho \"$@\" >>{}/opened\n", dir.display())).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: no other thread exists yet.
    unsafe { std::env::set_var("PATH", format!("{}:/usr/bin:/bin", dir.join("bin").display())) };
}

/// Free bytes where a folder is, as somebody else sees it.
fn free(dir: &Path) -> u64 {
    let script = format!("(Get-Item -LiteralPath '{}').PSDrive.Free", dir.display());
    let out = if cfg!(windows) {
        std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output()
    } else {
        std::process::Command::new("df").args(["-B1", "--output=avail"]).arg(dir).output()
    };
    let text = String::from_utf8(out.unwrap().stdout).unwrap();
    text.lines().last().unwrap().trim().parse().unwrap()
}

async fn answer(phone: &mut Client, request: Request) -> Result<Reply, ErrorCode> {
    phone.request(request).await.map_err(|e| e.downcast::<Refused>().unwrap().code)
}

async fn transfer(phone: &mut Client, request: Request) -> Transfer {
    let Ok(Reply::Transfer(t)) = answer(phone, request).await else { panic!("no transfer") };
    t
}

/// Sends a request and leaves the rest of the connection to the caller.
async fn begin(address: &str, method: &str, path: &str, more: &str) -> impl AsyncRead + AsyncWrite + Unpin {
    let (mut tls, _) = secure(address, None).await.unwrap();
    let head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{more}\r\n");
    tls.write_all(head.as_bytes()).await.unwrap();
    tls
}

async fn rest(mut stream: impl AsyncRead + Unpin) -> Vec<u8> {
    let mut all = Vec::new();
    let _ = stream.read_to_end(&mut all).await;
    all
}

async fn http(address: &str, method: &str, path: &str, more: &str, body: &str) -> String {
    let mut stream = begin(address, method, path, more).await;
    let _ = stream.write_all(body.as_bytes()).await;
    String::from_utf8_lossy(&rest(stream).await).into_owned()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

async fn check(dir: &Path) {
    let folders = Some(vec![dir.join("Shared").display().to_string()]);
    let config = Config { discovery: Announce::Off, folders, ..Config::default() };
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
    let id = app.devices.list()[0].id.clone();

    // Looking and opening.
    let list = Request::FilesList { path: "Shared".into(), hidden: false, after: None };
    let Ok(Reply::Folder(folder)) = answer(&mut phone, list).await else { panic!() };
    assert_eq!(folder.entries.len(), 4);
    let text = format!("Shared/{TEXT}");
    for (path, expected) in [
        #[cfg(unix)]
        (text.as_str(), None),
        #[cfg(unix)]
        ("Shared/sub", None),
        ("Shared/tool.sh", Some(ErrorCode::Forbidden)),
        ("Shared/../bin/xdg-open", Some(ErrorCode::NotFound)),
    ] {
        assert_eq!(
            answer(&mut phone, Request::FilesOpen { path: path.into() }).await.err(),
            expected,
            "{path}"
        );
    }
    #[cfg(unix)]
    {
        let opened = std::fs::read_to_string(dir.join("opened")).unwrap();
        let real = dir.canonicalize().unwrap().join("Shared");
        assert_eq!(opened, format!("{}\n{}\n", dir.join(&text).display(), real.join("sub").display()));
    }

    // Downloads.
    let get = |path: &str| Request::FilesDownload { path: path.into(), version: None };
    let t = transfer(&mut phone, get(&text)).await;
    assert_eq!((t.size, t.name.as_str()), (10, TEXT));
    assert!(http(&address, "PUT", &t.url, "", "").await.starts_with("HTTP/1.1 405"));
    let foreign = http(&address, "GET", &t.url, "Origin: https://example.org\r\n", "").await;
    assert!(foreign.starts_with("HTTP/1.1 403"));
    let got = http(&address, "GET", &t.url, "", "").await;
    assert!(got.starts_with("HTTP/1.1 200") && got.ends_with("\r\n\r\n0123456789"), "{got}");
    for header in [
        "cache-control: no-store",
        "nosniff",
        "attachment; filename*=UTF-8''%C5%BElu",
        if cfg!(windows) { "%27k" } else { "%22k" },
    ] {
        assert!(got.contains(header), "{header} in {got}");
    }
    assert!(http(&address, "GET", &t.url, "", "").await.starts_with("HTTP/1.1 404"), "it works once");

    let again = Request::FilesDownload { path: text.clone(), version: t.version.clone() };
    let part = transfer(&mut phone, again.clone()).await.url;
    let got = http(&address, "GET", &part, "Range: bytes=7-\r\n", "").await;
    assert!(got.starts_with("HTTP/1.1 206") && got.ends_with("\r\n\r\n789"), "{got}");
    assert!(got.contains("content-range: bytes 7-9/10"), "{got}");
    let part = transfer(&mut phone, again.clone()).await.url;
    assert!(http(&address, "GET", &part, "Range: bytes=10-\r\n", "").await.starts_with("HTTP/1.1 416"));
    std::fs::write(dir.join(&text), "something else").unwrap();
    assert_eq!(answer(&mut phone, again).await.unwrap_err(), ErrorCode::Failed);

    // Uploads.
    let put =
        |name: &str, size| Request::FilesUpload { folder: "Shared/sub".into(), name: name.into(), size };
    for name in ["../x", "a/b", ".bashrc", "", "a\nb", ".."] {
        assert_eq!(answer(&mut phone, put(name, 1)).await.unwrap_err(), ErrorCode::BadRequest, "{name:?}");
    }
    assert_eq!(answer(&mut phone, put("huge", 1 << 60)).await.unwrap_err(), ErrorCode::Failed);
    // Each of these would fit, but not both. The first one is never sent.
    let most = (free(dir) - (1 << 30)) / 10 * 6;
    transfer(&mut phone, put("one", most)).await;
    assert_eq!(answer(&mut phone, put("two", most)).await.unwrap_err(), ErrorCode::Failed);
    let sub = dir.join("Shared/sub");
    let new = transfer(&mut phone, put("new.txt", 5)).await.url;
    let twin = transfer(&mut phone, put("new.txt", 5)).await.url;
    let done = http(&address, "PUT", &new, "Content-Length: 5\r\n", "hello").await;
    assert!(done.starts_with("HTTP/1.1 201"), "{done}");
    assert_eq!(std::fs::read_to_string(sub.join("new.txt")).unwrap(), "hello");
    #[cfg(unix)]
    assert_eq!(sub.join("new.txt").metadata().unwrap().permissions().mode() & 0o133, 0, "not a program");
    let late = http(&address, "PUT", &twin, "Content-Length: 5\r\n", "other").await;
    assert!(late.starts_with("HTTP/1.1 400") && late.contains(r#""code":"failed""#), "{late}");
    assert_eq!(std::fs::read_to_string(sub.join("new.txt")).unwrap(), "hello");
    assert_eq!(answer(&mut phone, put("new.txt", 5)).await.unwrap_err(), ErrorCode::Failed);
    for (more, body) in [
        ("Content-Length: 4\r\n", "four"),
        ("Transfer-Encoding: chunked\r\n", "4\r\nfour\r\n0\r\n\r\n"),
        ("Transfer-Encoding: chunked\r\n", "6\r\nsixsix\r\n0\r\n\r\n"),
    ] {
        let url = transfer(&mut phone, put("wrong", 5)).await.url;
        let got = http(&address, "PUT", &url, more, body).await;
        assert!(got.starts_with("HTTP/1.1 400"), "{got}");
    }
    let empty = transfer(&mut phone, put("empty", 0)).await.url;
    assert!(http(&address, "PUT", &empty, "Content-Length: 0\r\n", "").await.starts_with("HTTP/1.1 201"));
    // The phone disappears in the middle.
    let url = transfer(&mut phone, put("half", 5)).await.url;
    let mut stream = begin(&address, "PUT", &url, "Content-Length: 5\r\n").await;
    stream.write_all(b"he").await.unwrap();
    stream.flush().await.unwrap();
    wait(|| names(&sub).len() == 3).await;
    drop(stream);
    wait(|| names(&sub) == ["empty", "new.txt"]).await;

    // Two at a time; the third may try again later with the same address.
    let mut urls = Vec::new();
    for _ in 0..5 {
        urls.push(transfer(&mut phone, get("Shared/big")).await.url);
    }
    let mut first = begin(&address, "GET", &urls[0], "").await;
    let mut second = begin(&address, "GET", &urls[1], "").await;
    for stream in [&mut first, &mut second] {
        stream.read_exact(&mut [0; 1000]).await.unwrap();
    }
    let third = http(&address, "GET", &urls[2], "", "").await;
    assert!(third.starts_with("HTTP/1.1 429") && third.contains("rate_limited"), "{third}");

    // One that has started goes on without the connection, others do not start.
    phone.close().await;
    wait(|| app.status().connected_devices == 0).await;
    assert!(rest(first).await.len() as u64 + 1000 > BIG);
    assert!(http(&address, "GET", &urls[3], "", "").await.starts_with("HTTP/1.1 404"));

    // Without the permission it stops at once.
    assert!(app.permit(&id, &[Permission::Files], false).unwrap());
    let started = Instant::now();
    assert!((rest(second).await.len() as u64) < BIG / 2);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(names(&dir.join("Shared")).len(), 4);
    let log: Vec<_> = app.log.tail(100).into_iter().map(|e| e.target).collect();
    for target in ["files/open", "files/download", "files/upload"] {
        assert!(log.iter().any(|t| t == target), "{target}");
    }
}

async fn wait(done: impl Fn() -> bool) {
    for _ in 0..100 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("this did not happen in five seconds");
}
