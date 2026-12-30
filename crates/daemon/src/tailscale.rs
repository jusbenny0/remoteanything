//! What the local Tailscale service says about this computer.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use tokio::net::UnixStream;

use crate::app::App;

/// Belongs to the system: only root can put a socket there.
pub const SOCKET: &str = "/run/tailscale/tailscaled.sock";
const PATIENCE: Duration = Duration::from_secs(3);
/// A new certificate is made on the way, which takes its time.
const ISSUE: Duration = Duration::from_secs(120);
/// Tailscale keeps the certificate and renews it; this only fetches it.
const RENEW: Duration = Duration::from_secs(12 * 3600);
const RETRY: Duration = Duration::from_secs(600);
const MAX_ANSWER: usize = 4 * 1024 * 1024;

/// This computer in its tailnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tailscale {
    /// Full name in lowercase, such as `desk.example.ts.net`.
    pub name: String,
    pub addresses: Vec<IpAddr>,
    /// Whether the tailnet allows a certificate for the name.
    pub certificate: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Status {
    backend_state: String,
    #[serde(rename = "Self")]
    own: Option<Own>,
    #[serde(default)]
    cert_domains: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Own {
    #[serde(rename = "DNSName", default)]
    dns_name: String,
    #[serde(rename = "TailscaleIPs", default)]
    tailscale_ips: Option<Vec<IpAddr>>,
}

/// `None` without Tailscale, or if it is not connected.
pub async fn read(socket: &Path) -> Option<Tailscale> {
    let answer = tokio::time::timeout(PATIENCE, ask(socket, "/localapi/v0/status?peers=false")).await.ok()?;
    parse(&answer.inspect_err(|e| tracing::debug!("Tailscale: {e}")).ok()?)
}

fn parse(answer: &[u8]) -> Option<Tailscale> {
    let status: Status = serde_json::from_slice(answer).ok()?;
    let own = status.own.filter(|_| status.backend_state == "Running")?;
    let name = own.dns_name.trim_end_matches('.').to_lowercase();
    // It ends up in addresses and headers.
    let label = |l: &str| {
        !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let certificate = status.cert_domains.unwrap_or_default().iter().any(|d| d.eq_ignore_ascii_case(&name));
    (name.contains('.') && name.split('.').all(label)).then_some(Tailscale {
        name,
        addresses: own.tailscale_ips.unwrap_or_default(),
        certificate,
    })
}

/// Keeps the certificate for the name in use as long as the agent runs.
pub async fn keep_certificate(app: Arc<App>) {
    let mut next = tokio::time::Instant::now();
    let mut last = None;
    loop {
        // Before the first look nobody knows whether Tailscale is there.
        app.looked.notified().await;
        let now = app.tailscale.lock().unwrap().clone();
        if now != last || tokio::time::Instant::now() >= next {
            let outcome = match &now {
                Some(t) => certify(&app, t).await,
                None => {
                    app.identity.distrust();
                    Err("Tailscale is not connected".into())
                }
            };
            next = tokio::time::Instant::now() + if outcome.is_ok() { RENEW } else { RETRY };
            *app.certificate_problem.lock().unwrap() = outcome.err();
            last = now;
        }
    }
}

/// Fetches the certificate and uses it.
pub async fn certify(app: &App, own: &Tailscale) -> Result<(), String> {
    if app.identity.trusted_name().is_some_and(|name| name != own.name) {
        app.identity.distrust();
    }
    if !own.certificate {
        app.identity.distrust();
        return Err("HTTPS certificates are not allowed in the Tailscale admin console".into());
    }
    let (socket, path): (PathBuf, _) =
        (app.config.tailscale_socket.clone(), format!("/localapi/v0/cert/{}?type=pair", own.name));
    let pem = tokio::time::timeout(ISSUE, ask(&socket, &path)).await;
    let pem = pem.map_err(|_| "Tailscale does not answer".to_string())?.map_err(|e| e.to_string())?;
    // The error could quote the key.
    app.identity.trust(&own.name, &pem).map_err(|_| "Tailscale sent an unusable certificate".to_string())
}

async fn ask(socket: &Path, path: &str) -> anyhow::Result<Bytes> {
    let stream = UnixStream::connect(socket).await?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
    let connection = tokio::spawn(connection);
    let request = hyper::Request::get(path)
        .header("host", "local-tailscaled.sock")
        .header("connection", "close")
        .body(Empty::<Bytes>::new())?;
    let answer = sender.send_request(request).await?;
    let status = answer.status();
    anyhow::ensure!(
        status != hyper::StatusCode::FORBIDDEN,
        "Tailscale does not allow this user to ask for it"
    );
    anyhow::ensure!(status.is_success(), "Tailscale answered {status}");
    let body = Limited::new(answer.into_body(), MAX_ANSWER).collect().await;
    connection.abort();
    Ok(body.map_err(anyhow::Error::from_boxed)?.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_own_name() {
        let status = |state: &str, name: &str| {
            let json = format!(
                r#"{{"BackendState":"{state}","Self":{{"DNSName":"{name}","TailscaleIPs":["100.64.0.7","fd7a:115c:a1e0::7"]}}}}"#
            );
            parse(json.as_bytes())
        };
        let found = status("Running", "Desk.example.ts.net.").unwrap();
        assert_eq!((found.name.as_str(), found.addresses.len()), ("desk.example.ts.net", 2));
        assert!(!found.certificate);
        assert_eq!(status("Stopped", "desk.example.ts.net."), None);
        for bad in ["", "desk", "desk..net", "de sk.ts.net", "a;b.ts.net"] {
            assert_eq!(status("Running", bad), None, "{bad:?}");
        }
        assert_eq!(parse(br#"{"BackendState":"NeedsLogin","Self":null}"#), None);
    }
}
