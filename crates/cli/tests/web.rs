//! What a browser gets, over real sockets.

use std::sync::Arc;
use std::time::Duration;

use remoteanything_client::secure;
use remoteanything_daemon::app::App;
use remoteanything_daemon::config::{Announce, Config};
use remoteanything_daemon::files::Dirs;
use remoteanything_daemon::input::InputHandle;
use remoteanything_daemon::{admission, server};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

struct Computer {
    app: Arc<App>,
    address: String,
    _dir: tempfile::TempDir,
}

async fn computer() -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let config = Config { discovery: Announce::Off, name: "test".into(), ..Config::default() };
    let input = InputHandle::start(Box::new(|| Err("no input here".into())));
    let app = Arc::new(App::new(&Dirs::new(Some(dir.path())).unwrap(), config, input).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(server::accept(app.clone(), listener));
    Computer { app, address, _dir: dir }
}

/// Sends a request and reads until the server closes.
async fn exchange(mut stream: impl AsyncRead + AsyncWrite + Unpin, request: &str) -> String {
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let read = stream.read_to_end(&mut answer);
    // Without a proper end of TLS there is an error, but the answer is there.
    let _ = tokio::time::timeout(Duration::from_secs(8), read).await.expect("the server never closes");
    String::from_utf8_lossy(&answer).into_owned()
}

impl Computer {
    async fn get(&self, line: &str, headers: &str) -> String {
        let (tls, fingerprint) = secure(&self.address, None).await.unwrap();
        assert_eq!(fingerprint, self.app.identity.fingerprint);
        exchange(tls, &format!("{line} HTTP/1.1\r\nConnection: close\r\n{headers}\r\n")).await
    }

    fn host(&self) -> String {
        format!("Host: {}\r\n", self.address)
    }
}

fn header<'a>(answer: &'a str, name: &str) -> Option<&'a str> {
    let head = answer.split("\r\n\r\n").next().unwrap();
    head.lines().filter_map(|l| l.split_once(": ")).find(|(k, _)| *k == name).map(|(_, v)| v)
}

#[tokio::test]
async fn the_client_is_served_with_strict_rules() {
    let pc = computer().await;
    let page = pc.get("GET /", &pc.host()).await;
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("<!doctype html>"), "{page}");
    let policy = header(&page, "content-security-policy").unwrap();
    assert!(policy.starts_with("default-src 'none'; script-src 'self';"), "{policy}");
    assert!(policy.contains(&format!("connect-src 'self' wss://{};", pc.address)), "{policy}");
    assert!(policy.contains("frame-ancestors 'none'"));
    assert_eq!(header(&page, "referrer-policy"), Some("no-referrer"));
    assert!(!page.to_lowercase().contains("access-control-"));

    let tag = header(&page, "etag").unwrap();
    let same = pc.get("GET /index.html", &format!("{}If-None-Match: {tag}\r\n", pc.host())).await;
    assert!(same.starts_with("HTTP/1.1 304") && !same.contains("doctype"), "{same}");
    let head = pc.get("HEAD /", &pc.host()).await;
    assert!(head.starts_with("HTTP/1.1 200") && !head.contains("doctype"), "{head}");
    assert!(pc.get("GET /nothing.js", &pc.host()).await.starts_with("HTTP/1.1 404"));
    assert!(pc.get("POST /", &pc.host()).await.starts_with("HTTP/1.1 405"));
}

#[tokio::test]
async fn foreign_pages_and_names_get_nothing() {
    let pc = computer().await;
    let upgrade = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    let own = pc.host();
    for (headers, status) in [
        (format!("{own}Origin: https://{}\r\n", pc.address), "101"),
        (own.clone(), "101"),
        (format!("{own}Origin: https://example.org\r\n"), "403"),
        (format!("{own}Origin: http://{}\r\n", pc.address), "403"),
        (format!("{own}Origin: null\r\n"), "403"),
        ("Host: evil.example:9797\r\nOrigin: https://evil.example:9797\r\n".into(), "403"),
        (String::new(), "403"),
    ] {
        let (mut tls, _) = secure(&pc.address, None).await.unwrap();
        tls.write_all(format!("GET / HTTP/1.1\r\n{upgrade}{headers}\r\n").as_bytes()).await.unwrap();
        let mut answer = [0; 12];
        tls.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer[9..], status.as_bytes(), "{headers}");
        // Pages are refused in the same way.
        if status == "403" {
            let page = pc.get("GET /", &headers).await;
            assert!(page.starts_with("HTTP/1.1 403") && !page.contains("doctype"), "{headers}{page}");
        }
    }
    // Not a complete WebSocket request.
    let broken = pc.get("GET /", &format!("{own}Upgrade: websocket\r\n")).await;
    assert!(broken.starts_with("HTTP/1.1 400"), "{broken}");
}

#[tokio::test]
async fn plain_http_only_leads_to_https() {
    let pc = computer().await;
    let ask = async |host: &str| {
        let stream = TcpStream::connect(&pc.address).await.unwrap();
        exchange(stream, &format!("GET /a?b HTTP/1.1\r\nHost: {host}\r\n\r\n")).await
    };
    let answer = ask(&pc.address).await;
    assert!(answer.starts_with("HTTP/1.1 308"), "{answer}");
    assert_eq!(header(&answer, "location"), Some(&*format!("https://{}/a?b", pc.address)));
    let foreign = ask("evil.example:9797").await;
    assert!(foreign.starts_with("HTTP/1.1 403") && header(&foreign, "location").is_none(), "{foreign}");
}

#[tokio::test]
async fn idle_connections_give_their_places_back() {
    let pc = computer().await;
    // Silent from the start, after the handshake, in the middle of a request and after an answer.
    let silent = TcpStream::connect(&pc.address).await.unwrap();
    let (greeted, _) = secure(&pc.address, None).await.unwrap();
    let (half, _) = secure(&pc.address, None).await.unwrap();
    let (served, _) = secure(&pc.address, None).await.unwrap();
    let whole = format!("GET / HTTP/1.1\r\n{}\r\n", pc.host());
    let start = std::time::Instant::now();
    tokio::join!(
        exchange(silent, ""),
        exchange(greeted, ""),
        exchange(half, "GET / HTTP/1.1\r\nHos"),
        exchange(served, &whole),
    );
    assert!(start.elapsed() > Duration::from_secs(4), "a page may use its connection again");
    let peer = "127.0.0.1".parse().unwrap();
    let places: Vec<_> = (0..admission::PER_ADDRESS).map(|_| pc.app.admission.enter(peer)).collect();
    assert!(places.iter().all(Result::is_ok));
}
