//! Serves the window to a browser on this computer, and to nobody else:
//!
//! - it listens on 127.0.0.1 only, and takes connections only from programs of
//!   the same person (`owner`);
//! - a page has to know a secret that works once and is given to the browser that
//!   the program itself opens. In exchange it gets a token, which it sends in a
//!   header. There are no cookies, because those do not tell ports apart;
//! - `Host` has to be the exact address, so a name that somebody points here (DNS
//!   rebinding) gets nothing, and `Origin` keeps out pages of others.

use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use futures_util::StreamExt;
use http_body_util::{BodyExt, Full, Limited, StreamBody, combinators::UnsyncBoxBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, Request, StatusCode, service::service_fn};
use hyper_util::rt::TokioIo;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::sync::watch;

type Body = UnsyncBoxBody<Bytes, Infallible>;
type Response = hyper::Response<Body>;

/// Larger than any choice of a person.
const MAX_BODY: usize = 64 * 1024;
/// How often a page that is gone without a word is noticed.
const HEARTBEAT: Duration = Duration::from_secs(5);

/// What the pages show and send.
pub trait Window: Send + Sync + 'static {
    /// The state as one line of JSON, always the newest.
    fn state(&self) -> watch::Receiver<String>;
    /// Something a person chose. `false` when it makes no sense.
    fn chosen(self: &Arc<Self>, action: &[u8]) -> bool;
}

pub struct Server {
    address: SocketAddr,
    door: Mutex<Door>,
    /// Counts the pages that were let in. Only the newest is served.
    newest: watch::Sender<u64>,
    /// Pages that are open now.
    pages: watch::Sender<usize>,
}

#[derive(Default)]
struct Door {
    secret: Option<String>,
    token: Option<String>,
}

fn secret() -> String {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("the system provides random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn same(known: Option<&String>, given: &[u8]) -> bool {
    known.is_some_and(|known| bool::from(known.as_bytes().ct_eq(given)))
}

impl Server {
    pub async fn start<W: Window>(window: Arc<W>) -> Result<Arc<Server>> {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.context("cannot listen on 127.0.0.1")?;
        let server = Arc::new(Server {
            address: listener.local_addr()?,
            door: Mutex::default(),
            newest: watch::Sender::new(0),
            pages: watch::Sender::new(0),
        });
        let served = server.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, peer)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                if !crate::owner::is_mine(peer, served.address) {
                    continue;
                }
                let (server, window) = (served.clone(), window.clone());
                let service = service_fn(move |request| {
                    let (server, window) = (server.clone(), window.clone());
                    async move { Ok::<_, Infallible>(server.answer(&window, request).await) }
                });
                tokio::spawn(async move {
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Ok(server)
    }

    /// An address for one more page. The one before it no longer works.
    pub fn invite(&self) -> String {
        let secret = secret();
        self.door.lock().unwrap().secret = Some(secret.clone());
        // Browsers keep the part after # to themselves.
        format!("http://{}/#{secret}", self.address)
    }

    pub fn pages(&self) -> usize {
        *self.pages.borrow()
    }

    /// How many pages were let in until now.
    pub fn let_in(&self) -> u64 {
        *self.newest.borrow()
    }

    async fn answer<W: Window>(self: &Arc<Self>, window: &Arc<W>, request: Request<Incoming>) -> Response {
        let mut response = self.route(window, request).await;
        protect(response.headers_mut());
        response
    }

    async fn route<W: Window>(self: &Arc<Self>, window: &Arc<W>, request: Request<Incoming>) -> Response {
        let host = self.address.to_string();
        if !is_own(request.headers(), &host, request.method() == Method::POST) {
            return plain(StatusCode::FORBIDDEN);
        }
        let known = self.is_known(request.headers());
        match (request.method().as_str(), request.uri().path()) {
            ("GET", "/") => file("text/html; charset=utf-8", include_str!("../page/index.html")),
            ("GET", "/page.js") => file("text/javascript; charset=utf-8", include_str!("../page/page.js")),
            ("GET", "/page.css") => file("text/css; charset=utf-8", include_str!("../page/page.css")),
            ("GET", "/icon.svg") => {
                file("image/svg+xml", include_str!("../../../packaging/remoteanything.svg"))
            }
            ("POST", "/begin") => match read(request).await.and_then(|given| self.begin(&given)) {
                Some(token) => hyper::Response::new(whole(token)),
                None => plain(StatusCode::FORBIDDEN),
            },
            ("GET", "/state") if known => self.follow(window.state()),
            ("POST", "/do") if known => match read(request).await {
                Some(action) if window.chosen(&action) => plain(StatusCode::NO_CONTENT),
                _ => plain(StatusCode::BAD_REQUEST),
            },
            (_, "/state" | "/do") => plain(StatusCode::UNAUTHORIZED),
            _ => plain(StatusCode::NOT_FOUND),
        }
    }

    /// Exchanges the secret for a token and sends the page before this one away.
    fn begin(&self, given: &[u8]) -> Option<String> {
        let mut door = self.door.lock().unwrap();
        if !same(door.secret.as_ref(), given) {
            return None;
        }
        let token = secret();
        *door = Door { secret: None, token: Some(token.clone()) };
        self.newest.send_modify(|n| *n += 1);
        Some(token)
    }

    fn is_known(&self, headers: &HeaderMap) -> bool {
        let given = headers.get(header::AUTHORIZATION).and_then(|v| v.as_bytes().strip_prefix(b"Bearer "));
        given.is_some_and(|given| same(self.door.lock().unwrap().token.as_ref(), given))
    }

    /// The state now and after every change, until a newer page comes.
    fn follow(self: &Arc<Self>, mut state: watch::Receiver<String>) -> Response {
        state.mark_changed();
        let mut newest = self.newest.subscribe();
        newest.mark_unchanged();
        let page = Page::new(self.clone());
        let lines =
            futures_util::stream::unfold((state, newest, page), |(mut state, mut newest, page)| async {
                let line = tokio::select! {
                    biased;
                    _ = newest.changed() => return None,
                    changed = state.changed() => {
                        changed.ok()?;
                        state.borrow_and_update().clone() + "\n"
                    }
                    () = tokio::time::sleep(HEARTBEAT) => "\n".into(),
                };
                Some((line, (state, newest, page)))
            });
        let body = StreamBody::new(lines.map(|line| Ok(Frame::data(Bytes::from(line))))).boxed_unsync();
        hyper::Response::new(body)
    }
}

/// An open page, for as long as its answer is being sent.
struct Page(Arc<Server>);

impl Page {
    fn new(server: Arc<Server>) -> Page {
        server.pages.send_modify(|n| *n += 1);
        Page(server)
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.0.pages.send_modify(|n| *n -= 1);
    }
}

/// The exact address, once, and no page of another site. Browsers send `Origin`
/// with every POST, so there it may not be missing.
fn is_own(headers: &HeaderMap, host: &str, changes: bool) -> bool {
    let all = |name| headers.get_all(name).iter().map(HeaderValue::as_bytes).collect::<Vec<_>>();
    let origin = format!("http://{host}");
    all(header::HOST) == [host.as_bytes()]
        && match all(header::ORIGIN)[..] {
            [] => !changes,
            [given] => given == origin.as_bytes(),
            _ => false,
        }
}

async fn read(request: Request<Incoming>) -> Option<Bytes> {
    Some(Limited::new(request.into_body(), MAX_BODY).collect().await.ok()?.to_bytes())
}

fn whole(text: impl Into<Bytes>) -> Body {
    Full::new(text.into()).boxed_unsync()
}

fn plain(status: StatusCode) -> Response {
    let mut response = hyper::Response::new(whole(""));
    *response.status_mut() = status;
    response
}

fn file(kind: &'static str, text: &'static str) -> Response {
    let mut response = hyper::Response::new(whole(text));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    response
}

fn protect(headers: &mut HeaderMap) {
    for (name, value) in [
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
             base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ),
        ("cache-control", "no-store"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.entry(header::CONTENT_TYPE).or_insert(HeaderValue::from_static("text/plain; charset=utf-8"));
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    use super::*;

    struct Still(watch::Sender<String>);

    impl Window for Still {
        fn state(&self) -> watch::Receiver<String> {
            self.0.subscribe()
        }
        fn chosen(self: &Arc<Self>, action: &[u8]) -> bool {
            self.0.send_replace(String::from_utf8_lossy(action).into_owned());
            true
        }
    }

    async fn server() -> (Arc<Server>, Arc<Still>) {
        let window = Arc::new(Still(watch::Sender::new("first".into())));
        (Server::start(window.clone()).await.unwrap(), window)
    }

    /// Sends a request and gives the status and what comes within a moment.
    async fn ask(server: &Server, line: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(server.address).await.unwrap();
        let mut text = format!("{line} HTTP/1.1\r\nContent-Length: {}\r\n", body.len());
        for (name, value) in headers {
            text += &format!("{name}: {value}\r\n");
        }
        stream.write_all(format!("{text}\r\n{body}").as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tokio::time::timeout(Duration::from_millis(200), stream.read_to_end(&mut answer)).await;
        let answer = String::from_utf8_lossy(&answer).into_owned();
        (answer.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0), answer)
    }

    #[tokio::test]
    async fn the_secret_works_once_and_only_the_newest_page_is_served() {
        let (server, window) = server().await;
        let host = server.address.to_string();
        let origin = format!("http://{host}");
        let own = [("Host", host.as_str()), ("Origin", origin.as_str())];
        let begin = async |secret: &str| ask(&server, "POST /begin", &own, secret).await;

        assert_eq!(begin("").await.0, 403, "nothing was given out yet");
        let first = server.invite();
        let address = server.invite();
        let (_, secret) = address.split_once('#').unwrap();
        assert_eq!(begin(first.split_once('#').unwrap().1).await.0, 403, "replaced by a newer one");
        let (status, answer) = begin(secret).await;
        assert_eq!(status, 200);
        let token = format!("Bearer {}", answer.rsplit("\r\n").next().unwrap());
        assert_eq!(begin(secret).await.0, 403, "used");

        for headers in [&own[..], &[own[0], own[1], ("Authorization", "Bearer x")]] {
            assert_eq!(ask(&server, "GET /state", headers, "").await.0, 401);
            assert_eq!(ask(&server, "POST /do", headers, "no").await.0, 401);
        }
        let known = [own[0], own[1], ("Authorization", token.as_str())];
        assert!(ask(&server, "GET /state", &known, "").await.1.contains("first\n"));
        assert_eq!(ask(&server, "POST /do", &known, "second").await.0, 204);
        assert_eq!(*window.0.borrow(), "second");

        let address = server.invite();
        assert_eq!(ask(&server, "GET /state", &known, "").await.0, 200, "until the new one is there");
        assert_eq!(begin(address.split_once('#').unwrap().1).await.0, 200);
        assert_eq!(ask(&server, "GET /state", &known, "").await.0, 401);
    }

    #[tokio::test]
    async fn other_sites_and_names_get_nothing() {
        let (server, _) = server().await;
        let host = server.address.to_string();
        let port = server.address.port();
        let address = server.invite();
        let secret = address.split_once('#').unwrap().1;
        let get = async |headers: &[(&str, &str)]| ask(&server, "GET /", headers, "").await.0;
        assert_eq!(get(&[("Host", &host)]).await, 200);
        for name in
            ["evil.example", &format!("evil.example:{port}"), &format!("localhost:{port}"), "127.0.0.1"]
        {
            assert_eq!(get(&[("Host", name)]).await, 403, "{name}");
        }
        assert_eq!(get(&[("Host", &host), ("Host", "evil.example")]).await, 403);
        for origin in ["http://evil.example", "null", "http://127.0.0.1:1", &format!("https://{host}")] {
            let headers = [("Host", host.as_str()), ("Origin", origin)];
            assert_eq!(ask(&server, "POST /begin", &headers, secret).await.0, 403, "{origin}");
        }
        assert_eq!(ask(&server, "POST /begin", &[("Host", &host)], secret).await.0, 403, "no origin");
    }

    #[tokio::test]
    async fn an_open_page_is_counted_until_it_goes() {
        let (server, _) = server().await;
        let page = Page::new(server.clone());
        assert_eq!(server.pages(), 1);
        drop(page);
        assert_eq!(server.pages(), 0);
    }

    #[test]
    fn the_page_forbids_frames_and_code_from_elsewhere() {
        let mut headers = HeaderMap::new();
        protect(&mut headers);
        let policy = headers["content-security-policy"].to_str().unwrap();
        assert!(policy.contains("default-src 'none'") && policy.contains("frame-ancestors 'none'"));
        assert!(!policy.contains("unsafe"));
        let page = include_str!("../page/index.html");
        assert!(!page.contains("style=") && !page.contains("<script>"));
    }
}
