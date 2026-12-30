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

    let fixed = format!("{}.remoteanything.internal", pc.app.identity.server_id());
    let page = pc.get("GET /", &format!("Host: {fixed}\r\n")).await;
    let policy = header(&page, "content-security-policy").unwrap();
    assert!(policy.contains(&format!("connect-src 'self' wss://{fixed};")), "{policy}");
    let page = pc.get("GET /", &pc.host()).await;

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
    let fixed = format!("{}.remoteanything.internal", pc.app.identity.server_id());
    for (headers, status) in [
        (format!("Host: {fixed}\r\nOrigin: https://{fixed}\r\n"), "101"),
        (format!("Host: {fixed}\r\nOrigin: https://{}\r\n", pc.address), "403"),
        (format!("Host: 0{fixed}\r\n"), "403"),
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

/// Stands for the local Tailscale service.
#[cfg(unix)]
async fn tailscale(socket: std::path::PathBuf, pem: String) {
    let listener = tokio::net::UnixListener::bind(socket).unwrap();
    loop {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = vec![0; 1024];
        let n = stream.read(&mut request).await.unwrap();
        let request = String::from_utf8_lossy(&request[..n]).into_owned();
        let body = if request.starts_with("GET /localapi/v0/status") {
            r#"{"BackendState":"Running","Self":{"DNSName":"desk.example.ts.net.","TailscaleIPs":["127.0.0.1"]},"CertDomains":["desk.example.ts.net"]}"#
        } else {
            assert!(request.starts_with("GET /localapi/v0/cert/desk.example.ts.net?type=pair "), "{request}");
            &pem
        };
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
        stream.write_all((head + body).as_bytes()).await.unwrap();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn the_tailscale_name_gets_a_trusted_certificate() {
    use remoteanything_daemon::tailscale;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("tailscaled.sock");
    let name = "desk.example.ts.net";
    let made = rcgen::generate_simple_self_signed(vec![name.to_string()]).unwrap();
    // The key comes first, as from the real one.
    tokio::spawn(self::tailscale(socket.clone(), made.signing_key.serialize_pem() + &made.cert.pem()));
    while !socket.exists() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let config = Config { discovery: Announce::Off, tailscale_socket: socket.clone(), ..Config::default() };
    let port = config.port;
    let input = InputHandle::start(Box::new(|| Err("no input here".into())));
    let app = Arc::new(App::new(&Dirs::new(Some(&dir.path().join("root"))).unwrap(), config, input).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server::accept(app.clone(), listener));

    let own = tailscale::read(&socket).await.unwrap();
    *app.tailscale.lock().unwrap() = Some(own.clone());
    *app.listening.lock().unwrap() = vec![address.ip()];
    assert!(app.pairing_address(Some(name)).is_ok() && !app.is_trusted(&format!("{name}:{port}")));

    let mut roots = rustls::RootCertStore::empty();
    roots.add(made.cert.der().clone()).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut browser = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    // Every visit looks at the certificate again.
    browser.resumption = rustls::client::Resumption::disabled();
    let browser = tokio_rustls::TlsConnector::from(Arc::new(browser));
    let visit = async || {
        let tcp = TcpStream::connect(address).await.unwrap();
        browser.connect(name.try_into().unwrap(), tcp).await
    };
    assert!(visit().await.is_err(), "only the own certificate so far");
    tailscale::certify(&app, &own).await.unwrap();
    let request = format!("GET / HTTP/1.1\r\nHost: {name}:{}\r\nConnection: close\r\n\r\n", address.port());
    assert!(exchange(visit().await.unwrap(), &request).await.starts_with("HTTP/1.1 200"));
    assert_eq!(app.pairing_address(None).unwrap(), format!("{name}:{port}"));
    // Whoever pins still sees the certificate that was paired.
    assert_eq!(secure(&address.to_string(), None).await.unwrap().1, app.identity.fingerprint);

    let forbidden = tailscale::Tailscale { certificate: false, ..own };
    assert!(tailscale::certify(&app, &forbidden).await.is_err());
    assert!(visit().await.is_err() && app.identity.trusted_name().is_none());
}

/// Until the networks have been looked at, "not connected" would be a guess
/// that stays for ten minutes.
#[tokio::test]
async fn the_certificate_waits_for_the_first_look_at_tailscale() {
    let pc = computer().await;
    tokio::spawn(remoteanything_daemon::tailscale::keep_certificate(pc.app.clone()));
    let problem = || pc.app.certificate_problem.lock().unwrap().clone();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(problem(), None);
    pc.app.looked.notify_one();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(problem().as_deref(), Some("Tailscale is not connected"));
}
