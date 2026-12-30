//! Finds out why a phone cannot reach or control this computer.

use std::io::ErrorKind;
use std::net::IpAddr;
use std::time::Duration;

use remoteanything_daemon::net;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
pub use linux::computer;
#[cfg(windows)]
pub use windows::computer;

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    /// Works, but something is limited.
    Note,
    Problem,
}

#[derive(serde::Serialize)]
pub struct Finding {
    pub level: Level,
    /// Names what was found, for programs that say it in other words.
    pub key: &'static str,
    pub text: String,
    /// Commands that solve it.
    pub fix: Vec<String>,
}

fn ok(key: &'static str, text: impl Into<String>) -> Finding {
    Finding { level: Level::Ok, key, text: text.into(), fix: vec![] }
}

fn note(key: &'static str, text: impl Into<String>, fix: &[&str]) -> Finding {
    Finding { level: Level::Note, key, text: text.into(), fix: fix.iter().map(|s| s.to_string()).collect() }
}

fn problem(key: &'static str, text: impl Into<String>, fix: &[&str]) -> Finding {
    Finding { level: Level::Problem, ..note(key, text, fix) }
}

/// Checks from another computer why `address` cannot be reached.
pub async fn reach(address: &str) -> Finding {
    let target = match tokio::net::lookup_host(address).await.ok().and_then(|mut a| a.next()) {
        Some(t) => t,
        None => return problem("reach", format!("{address} is not an address in the form host:port"), &[]),
    };
    let attempt = tokio::net::TcpStream::connect(target);
    match tokio::time::timeout(Duration::from_secs(4), attempt).await {
        Ok(Ok(_)) => match crate::Client::connect(address, None).await {
            Ok(c) => {
                let name = c.server_name.clone();
                c.close().await;
                ok("reach", format!("{address} answers as {name:?}"))
            }
            Err(e) => problem(
                "reach",
                format!("something else than RemoteAnything answers on {address}: {e:#}"),
                &[],
            ),
        },
        Ok(Err(e)) if e.kind() == ErrorKind::ConnectionRefused => problem(
            "reach",
            format!("{target} is reachable, but the agent is not running there or uses another port"),
            &["ractl doctor   # on that computer"],
        ),
        result => {
            let own = net::sorted(&net::possible(&[]));
            let tail = own.iter().any(|ip| net::is_tailscale(*ip));
            if net::is_tailscale(target.ip()) {
                return if tail {
                    problem(
                        "reach",
                        format!(
                            "{target} does not answer over Tailscale: that computer is off, disconnected from Tailscale, or its firewall blocks it"
                        ),
                        &["tailscale ping <computer>"],
                    )
                } else {
                    problem("reach", "Tailscale is off on this device", &["sudo tailscale up"])
                };
            }
            if !own.iter().any(|ip| same_network(*ip, target.ip())) {
                return problem(
                    "reach",
                    format!(
                        "{target} is in a different network than this device; join the same Wi-Fi or use Tailscale"
                    ),
                    &[],
                );
            }
            match result {
                Ok(Err(e)) if e.kind() != ErrorKind::TimedOut => problem(
                    "reach",
                    format!("{target} cannot be reached, the computer is probably off: {e}"),
                    &[],
                ),
                _ => problem(
                    "reach",
                    format!(
                        "{target} is in this network but ignores the connection: its firewall blocks it, or the Wi-Fi separates devices from each other"
                    ),
                    &["ractl doctor   # on that computer"],
                ),
            }
        }
    }
}

/// Home networks practically always use /24 and /64.
fn same_network(a: IpAddr, b: IpAddr) -> bool {
    match (a, b) {
        (IpAddr::V4(a), IpAddr::V4(b)) => a.octets()[..3] == b.octets()[..3],
        (IpAddr::V6(a), IpAddr::V6(b)) => a.segments()[..4] == b.segments()[..4],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(same_network(ip("192.168.1.5"), ip("192.168.1.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("192.168.2.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("fd00::1")));
    }
}
