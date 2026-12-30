//! What the local Tailscale service says about this computer.

use std::net::IpAddr;
use std::time::Duration;

use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use tokio::net::UnixStream;

/// Belongs to the system: only root can put a socket there.
const SOCKET: &str = "/run/tailscale/tailscaled.sock";
const PATIENCE: Duration = Duration::from_secs(3);
const MAX_ANSWER: usize = 4 * 1024 * 1024;

/// This computer in its tailnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tailscale {
    /// Full name in lowercase, such as `desk.example.ts.net`.
    pub name: String,
    pub addresses: Vec<IpAddr>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Status {
    backend_state: String,
    #[serde(rename = "Self")]
    own: Option<Own>,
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
pub async fn read() -> Option<Tailscale> {
    let answer = tokio::time::timeout(PATIENCE, ask("/localapi/v0/status?peers=false")).await.ok()?;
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
    (name.contains('.') && name.split('.').all(label))
        .then_some(Tailscale { name, addresses: own.tailscale_ips.unwrap_or_default() })
}

async fn ask(path: &str) -> anyhow::Result<Bytes> {
    let stream = UnixStream::connect(SOCKET).await?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
    let connection = tokio::spawn(connection);
    let request = hyper::Request::get(path)
        .header("host", "local-tailscaled.sock")
        .header("connection", "close")
        .body(Empty::<Bytes>::new())?;
    let answer = sender.send_request(request).await?;
    anyhow::ensure!(answer.status().is_success(), "it answered {}", answer.status());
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
        assert_eq!(status("Stopped", "desk.example.ts.net."), None);
        for bad in ["", "desk", "desk..net", "de sk.ts.net", "a;b.ts.net"] {
            assert_eq!(status("Running", bad), None, "{bad:?}");
        }
        assert_eq!(parse(br#"{"BackendState":"NeedsLogin","Self":null}"#), None);
    }
}
