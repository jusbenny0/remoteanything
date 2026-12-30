//! Answers HTTP: the files of the web client, and the way into a WebSocket.
//! What a page may and may not do is described in `docs/WEB.md`.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;

use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, StatusCode, Uri};
use remoteanything_protocol::message::ErrorCode;
use sha2::{Digest, Sha256};

pub type Request = hyper::Request<hyper::body::Incoming>;
pub type Response = hyper::Response<UnsyncBoxBody<Bytes, std::io::Error>>;

/// Files of the client by path, without a leading slash.
const EMBEDDED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/web.rs"));

/// The client that is served.
pub enum Client {
    Embedded,
    /// Read again for every request, for work on the client.
    Directory(PathBuf),
}

/// Windows also goes elsewhere with these.
const OTHER_WAYS: [char; 2] = ['\\', ':'];

impl Client {
    fn file(&self, path: &str) -> Option<Bytes> {
        match self {
            Client::Embedded => {
                EMBEDDED.iter().find(|(name, _)| *name == path).map(|(_, bytes)| Bytes::from_static(bytes))
            }
            Client::Directory(root) => {
                let plain =
                    |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains(OTHER_WAYS);
                if !path.split('/').all(plain) {
                    return None;
                }
                // In this form Windows has no special names such as `con`.
                let root = root.canonicalize().ok()?;
                let file = path.split('/').fold(root, |dir, part| dir.join(part));
                std::fs::read(file).ok().map(Bytes::from)
            }
        }
    }

    /// Answers a request for a page. The host has been checked before.
    pub fn serve(&self, method: &Method, uri: &Uri, headers: &HeaderMap) -> Response {
        if method != Method::GET && method != Method::HEAD {
            let mut refused = plain(StatusCode::METHOD_NOT_ALLOWED, "only GET works here");
            refused.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
            return refused;
        }
        let path = uri.path().trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };
        let kind = path.rsplit_once('.').and_then(|(_, ending)| content_type(ending));
        let (Some(kind), Some(bytes)) = (kind, self.file(path)) else {
            return plain(StatusCode::NOT_FOUND, "there is nothing here");
        };
        let tag = Sha256::digest(&bytes)[..12].iter().map(|b| format!("{b:02x}")).collect::<String>();
        let tag = format!("\"{tag}\"");
        let known = headers.get(header::IF_NONE_MATCH).is_some_and(|sent| sent == tag.as_str());
        let mut response = if known {
            let mut unchanged = Response::default();
            *unchanged.status_mut() = StatusCode::NOT_MODIFIED;
            unchanged
        } else {
            // hyper leaves out the body for HEAD.
            Response::new(whole(bytes))
        };
        let own = response.headers_mut();
        own.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
        own.insert(header::ETAG, HeaderValue::from_str(&tag).expect("hexadecimal"));
        protect(own, headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default());
        response
    }
}

fn content_type(ending: &str) -> Option<&'static str> {
    Some(match ending {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

fn protect(headers: &mut HeaderMap, host: &str) {
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; \
         font-src 'self'; media-src 'self' blob:; connect-src 'self' wss://{host}; manifest-src 'self'; \
         worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    for (name, value) in [
        ("cache-control", "no-cache"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        (
            "permissions-policy",
            "accelerometer=(self), gyroscope=(self), microphone=(self), camera=(self), \
             clipboard-read=(self), clipboard-write=(self)",
        ),
    ] {
        headers.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
    }
}

fn whole(bytes: impl Into<Bytes>) -> UnsyncBoxBody<Bytes, std::io::Error> {
    Full::new(bytes.into()).map_err(|never| match never {}).boxed_unsync()
}

/// For what nobody else should ever see again.
pub fn private(headers: &mut HeaderMap) {
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("cross-origin-resource-policy", "same-origin"),
        ("referrer-policy", "no-referrer"),
    ] {
        headers.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
    }
}

/// An error of a request that the client makes over HTTPS.
pub fn failure(status: StatusCode, code: ErrorCode, message: &str) -> Response {
    let mut response = json(&serde_json::json!({"code": code, "message": message}));
    *response.status_mut() = status;
    response
}

pub fn json(value: &serde_json::Value) -> Response {
    let mut response = Response::new(whole(value.to_string()));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    private(response.headers_mut());
    response
}

/// A short answer for people, without anything of the client.
pub fn plain(status: StatusCode, text: &'static str) -> Response {
    let mut response = Response::new(whole(text));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// A picture for `<img>`. Should somebody open one directly, a script in an SVG
/// still does nothing.
pub fn picture(kind: &'static str, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(whole(bytes));
    for (name, value) in [
        ("content-type", kind),
        ("content-security-policy", "default-src 'none'; style-src 'unsafe-inline'; sandbox"),
        ("cache-control", "private, max-age=86400"),
        ("x-content-type-options", "nosniff"),
        ("cross-origin-resource-policy", "same-origin"),
        ("referrer-policy", "no-referrer"),
    ] {
        response.headers_mut().insert(HeaderName::from_static(name), HeaderValue::from_static(value));
    }
    response
}

/// A picture of the screen, with its number.
pub fn frame(number: u64, bytes: Bytes) -> Response {
    let mut response = Response::new(whole(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    headers.insert(HeaderName::from_static("x-frame"), number.into());
    private(headers);
    response
}

pub fn nothing_new() -> Response {
    let mut response = Response::new(whole(Bytes::new()));
    *response.status_mut() = StatusCode::NO_CONTENT;
    private(response.headers_mut());
    response
}

/// For requests without encryption, which browsers send if a person types only
/// the address. Nothing else is ever answered there.
pub fn redirect(request: &Request, own: &Own) -> Result<Response, Infallible> {
    let Some(host) = own_host(request.headers(), own) else {
        return Ok(foreign());
    };
    let path = request.uri().path_and_query().map_or("/", |p| p.as_str());
    let mut response = plain(StatusCode::PERMANENT_REDIRECT, "use https");
    match HeaderValue::from_str(&format!("https://{host}{path}")) {
        Ok(target) => drop(response.headers_mut().insert(header::LOCATION, target)),
        Err(_) => return Ok(foreign()),
    }
    // Remembered for good, it would outlive a change of the port or computer.
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

pub fn foreign() -> Response {
    plain(StatusCode::FORBIDDEN, "this is not an address of this computer")
}

/// What this computer is called on one connection.
#[derive(Debug, Clone)]
pub struct Own {
    /// Where the connection arrived.
    pub address: SocketAddr,
    /// Its name there, as the local Tailscale service says.
    pub name: Option<String>,
    /// The start of the fingerprint, see [`FIXED`].
    pub id: String,
}

/// `<server id>.remoteanything.internal`, without a port, is this computer at
/// every address. A client that checks the certificate itself keeps one origin
/// with it, however it gets here. The domain is reserved, so no name server
/// that is not forged leads anywhere from it.
const FIXED: &str = ".remoteanything.internal";

impl Own {
    /// Exactly the address or the name, with the port, or the fixed name. Names that only a
    /// network or a neighbour vouches for, such as `desk.local`, could belong to
    /// somebody else tomorrow.
    pub fn is(&self, host: &str) -> bool {
        if let Ok(address) = host.parse::<SocketAddr>() {
            return address.ip() == self.address.ip().to_canonical() && address.port() == self.address.port();
        }
        let Some((called, port)) = host.rsplit_once(':') else {
            return host.strip_suffix(FIXED) == Some(self.id.as_str());
        };
        port.parse() == Ok(self.address.port())
            && (called.eq_ignore_ascii_case("localhost") && self.address.ip().to_canonical().is_loopback()
                || self.name.as_ref().is_some_and(|name| called.eq_ignore_ascii_case(name)))
    }
}

/// The `Host` header, if it names this computer.
pub fn own_host<'a>(headers: &'a HeaderMap, own: &Own) -> Option<&'a str> {
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next()?.to_str().ok()?;
    (hosts.next().is_none() && own.is(host)).then_some(host)
}

/// Browsers send `Origin` with every WebSocket, and no page but the own client
/// may use one as a bridge. The same goes for names that somebody pointed here.
pub fn is_allowed(headers: &HeaderMap, own: &Own) -> bool {
    let Some(host) = own_host(headers, own) else { return false };
    let mut origins = headers.get_all(header::ORIGIN).iter();
    origins.all(|o| o.to_str().ok().and_then(|o| o.strip_prefix("https://")) == Some(host))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(list: &[(&'static str, &str)]) -> HeaderMap {
        list.iter().map(|(k, v)| (HeaderName::from_static(k), v.parse().unwrap())).collect()
    }

    #[test]
    fn only_own_addresses_are_accepted() {
        let own =
            &Own { address: "192.168.1.5:9797".parse().unwrap(), name: None, id: "0123456789abcdef".into() };
        let allowed = |host: &str, origin: Option<&str>| {
            let origin = origin.map(|o| ("origin", o));
            is_allowed(&headers(&[&[("host", host)][..], origin.as_slice()].concat()), own)
        };
        let fixed = "0123456789abcdef.remoteanything.internal";
        assert!(allowed(fixed, None) && allowed(fixed, Some(&format!("https://{fixed}"))));
        for origin in ["https://192.168.1.5:9797", "https://fedcba9876543210.remoteanything.internal", "null"]
        {
            assert!(!allowed(fixed, Some(origin)), "{origin}");
        }
        for host in [
            "fedcba9876543210.remoteanything.internal",
            "remoteanything.internal",
            ".remoteanything.internal",
            "0123456789abcdef.remoteanything.internal:9797",
            "0123456789abcdef.remoteanything.internal.evil.example",
            "a.0123456789abcdef.remoteanything.internal",
        ] {
            assert!(!allowed(host, None), "{host}");
        }
        let host = "192.168.1.5:9797";
        assert!(allowed(host, None) && allowed(host, Some("https://192.168.1.5:9797")));
        for origin in ["https://example.org", "http://192.168.1.5:9797", "https://192.168.1.5", "null", ""] {
            assert!(!allowed(host, Some(origin)), "{origin}");
        }
        // A name of somebody else that resolves to this computer.
        assert!(!allowed("evil.example:9797", Some("https://evil.example:9797")));
        assert!(!allowed("evil.example:9797", None) && !allowed("192.168.1.6:9797", None));
        assert!(!is_allowed(&headers(&[]), own));
        let mut twice = headers(&[("host", host), ("origin", "https://192.168.1.5:9797")]);
        twice.append(header::ORIGIN, HeaderValue::from_static("https://example.org"));
        assert!(!is_allowed(&twice, own));
        twice = headers(&[("host", host)]);
        twice.append(header::HOST, HeaderValue::from_static("evil.example:9797"));
        assert!(!is_allowed(&twice, own));
    }

    #[test]
    fn own_names() {
        let own = |address: &str, name: Option<&str>, host: &str| {
            Own { address: address.parse().unwrap(), name: name.map(String::from), id: "00".into() }.is(host)
        };
        let (remote, name) = ("100.64.0.7:9797", Some("desk.example.ts.net"));
        assert!(
            own(remote, name, "desk.example.ts.net:9797") && own(remote, name, "Desk.Example.ts.net:9797")
        );
        assert!(own(remote, name, "100.64.0.7:9797") && !own(remote, None, "desk.example.ts.net:9797"));
        for other in [
            "desk:9797",
            "desk.local:9797",
            "desk.other.ts.net:9797",
            "desk.example.ts.net",
            "desk.example.ts.net:80",
            "desk.example.ts.net.:9797",
            "desk.example.ts.net.evil.example:9797",
            "localhost:9797",
            ":9797",
            // Would otherwise get into the header of the policy.
            "desk; script-src *;.example.ts.net:9797",
        ] {
            assert!(!own(remote, name, other), "{other}");
        }
        assert!(own("127.0.0.1:9797", None, "localhost:9797") && own("[::1]:9797", None, "[::1]:9797"));
        assert!(own("[::ffff:127.0.0.1]:9797", None, "127.0.0.1:9797"));
        assert!(!own("127.0.0.1:9797", None, ":9797"));
    }

    #[test]
    fn a_directory_gives_only_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("dist");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for file in ["secret.txt", "dist/index.html", "dist/sub/a.js", "dist/.hidden.txt", "dist/b.exe"] {
            std::fs::write(dir.path().join(file), file).unwrap();
        }
        let client = Client::Directory(root);
        let status = |path: &str| {
            client.serve(&Method::GET, &path.parse().unwrap(), &headers(&[("host", "desk:1")])).status()
        };
        for good in ["/", "/index.html", "/sub/a.js"] {
            assert_eq!(status(good), StatusCode::OK, "{good}");
        }
        for bad in [
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/sub/../../secret.txt",
            "/.hidden.txt",
            "/b.exe",
            "/sub",
            "/x.js",
            "/sub\\..\\..\\secret.txt",
            "/index.html::$DATA",
            "/con.js",
            "/sub//a.js",
        ] {
            assert_eq!(status(bad), StatusCode::NOT_FOUND, "{bad}");
        }
        assert_eq!(status(&format!("//{}", dir.path().join("secret.txt").display())), StatusCode::NOT_FOUND);
    }
}
