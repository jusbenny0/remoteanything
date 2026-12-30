//! Finds out why a phone cannot reach or control this computer.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use remoteanything_daemon::input::layouts::{Layouts, Plasma};
use remoteanything_daemon::{input, net};
use remoteanything_protocol::local::Status;

pub enum Level {
    Ok,
    /// Works, but something is limited.
    Note,
    Problem,
}

pub struct Finding {
    pub level: Level,
    pub text: String,
    /// Commands that solve it.
    pub fix: Vec<String>,
}

fn ok(text: impl Into<String>) -> Finding {
    Finding { level: Level::Ok, text: text.into(), fix: vec![] }
}

fn note(text: impl Into<String>, fix: &[&str]) -> Finding {
    Finding { level: Level::Note, text: text.into(), fix: fix.iter().map(|s| s.to_string()).collect() }
}

fn problem(text: impl Into<String>, fix: &[&str]) -> Finding {
    Finding { level: Level::Problem, ..note(text, fix) }
}

/// Output of a command, `None` if it is missing or fails.
fn output(argv: &[&str]) -> Option<String> {
    // `timeout` because some of these ask a service that may hang.
    let out = Command::new("timeout")
        .arg("5")
        .args(argv)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn installed(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|dir| dir.join(program).is_file()))
}

/// Everything that can be checked on the computer itself. `chosen` are the
/// `interfaces` of `config.toml`, the only ones the agent uses then.
pub fn computer(status: Option<&Status>, port: u16, chosen: &[String]) -> Vec<Finding> {
    let mut found = Vec::new();
    match status {
        Some(s) => found.push(ok(format!("the agent {} is running as {:?}", s.version, s.server_name))),
        None => found.push(problem(
            "the agent is not running",
            &["systemctl --user enable --now remoteanything", "journalctl --user -u remoteanything -n 20"],
        )),
    }
    found.push(permission());
    found.push(match Plasma::default().read() {
        Ok((layouts, _)) => {
            let names: Vec<String> = layouts.iter().map(|l| format!("{} {}", l.layout, l.variant)).collect();
            ok(format!("keyboard layouts: {}", names.iter().map(|n| n.trim()).collect::<Vec<_>>().join(", ")))
        }
        Err(_) => note(
            "this desktop does not tell its keyboard layouts; text needs `layouts` in config.toml",
            &["echo 'layouts = [\"us\"]' >> ~/.config/remoteanything/config.toml"],
        ),
    });
    if !installed("wpctl") {
        found.push(problem("volume needs wpctl, which belongs to WirePlumber", &[]));
    }

    let addresses = net::sorted(&net::possible(chosen));
    let local: Vec<IpAddr> =
        addresses.iter().copied().filter(|ip| !ip.is_loopback() && !net::is_tailscale(*ip)).collect();
    let tailscale_only = addresses.iter().any(|ip| net::is_tailscale(*ip));
    if local.is_empty() && !chosen.is_empty() {
        let text = format!("no local network address on {}, chosen in config.toml", chosen.join(", "));
        found.push(if tailscale_only { note(text, &[]) } else { problem(text, &[]) });
    } else if local.is_empty() {
        found
            .push(problem("this computer has no local network address, connect it to Wi-Fi or a cable", &[]));
    } else {
        let list: Vec<String> = local.iter().map(|ip| ip.to_string()).collect();
        found.push(ok(format!("local network: {}", list.join(", "))));
    }
    if let Some(s) = status {
        let listening: Vec<IpAddr> =
            s.listening.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).map(|a| a.ip()).collect();
        if let Some(why) = s.local_problem.as_ref().filter(|_| !local.is_empty()) {
            let text = format!("phones in the local network cannot connect: {why}");
            let fix = ["remoteanything-setup   # at home, it asks which network that is"];
            // On the way that is how it should be.
            let elsewhere = listening.iter().any(|ip| net::is_tailscale(*ip));
            found.push(if elsewhere { note(text, &fix) } else { problem(text, &fix) });
        }
        let expected = |ip: &&IpAddr| s.local_problem.is_none() || !local.contains(ip);
        for ip in addresses.iter().filter(|ip| !listening.contains(ip)).filter(expected) {
            found.push(problem(
                format!("the agent does not listen on {ip}: another program may use port {port}, or config.toml excludes it"),
                &[&format!("ss -ltnp 'sport = :{port}'")],
            ));
        }
        if let Some(p) = &s.certificate_problem {
            found.push(note(
                format!("browsers warn at the Tailscale name: {p}"),
                &[
                    "https://login.tailscale.com/admin/dns   # HTTPS Certificates",
                    "sudo tailscale set --operator=$USER   # once, see docs/WEB.md",
                ],
            ));
        }
        if let Some(p) = s.discovery_problem.as_ref().filter(|_| s.local_problem.is_none()) {
            found.push(note(
                format!("phones have to scan the QR code, they do not find the computer by themselves: {p}"),
                &["remoteanything-setup --home NAME   # at home, with a name from: nmcli connection show"],
            ));
        }
    }
    found.push(tailscale());
    // Where the agent does not listen, the firewall may stay closed.
    let local = status.is_none_or(|s| s.local_problem.is_none());
    found.extend(firewall(port, local, chosen));
    if status.is_some() && output(&["systemctl", "--user", "is-enabled", "remoteanything"]).is_none() {
        found.push(note("the agent does not start at login", &["systemctl --user enable remoteanything"]));
    }
    found
}

fn permission() -> Finding {
    const RULE: &str = "/etc/udev/rules.d/60-remoteanything.rules";
    match input::problem() {
        None => ok("mouse and keyboard: allowed"),
        Some(p) if Path::new(RULE).exists() => problem(
            format!("{p}. The rule is installed but not active yet"),
            &["sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput"],
        ),
        Some(p) => problem(p, &["remoteanything-setup"]),
    }
}

fn tailscale() -> Finding {
    if !installed("tailscale") {
        return note("Tailscale is not installed; the computer is reachable on the local network only", &[]);
    }
    let state = output(&["tailscale", "status", "--json"])
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["BackendState"].as_str().map(String::from));
    match state.as_deref() {
        Some("Running") => ok("Tailscale is connected"),
        Some("NeedsLogin") => note("Tailscale is not signed in", &["sudo tailscale up"]),
        Some("Stopped") => note("Tailscale is turned off", &["sudo tailscale up"]),
        _ => note("the Tailscale service is not running", &["sudo systemctl enable --now tailscaled"]),
    }
}

fn firewall(port: u16, local: bool, chosen: &[String]) -> Vec<Finding> {
    let active = |unit| output(&["systemctl", "is-active", unit]).is_some();
    let mut found = Vec::new();
    if active("firewalld") {
        found.extend(firewalld(port, local, chosen));
    }
    if std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l == "ENABLED=yes")) {
        // Its rules are readable by the administrator only.
        found.push(note(
            "the firewall ufw is on; the setup lets phones in over Tailscale, see docs/SETUP.md for home networks",
            &["remoteanything-setup"],
        ));
    }
    if found.is_empty() {
        let other = ["nftables", "iptables"].into_iter().find(|u| active(u));
        found.push(match other {
            Some(u) => note(format!("{u} rules are active; TCP port {port} must be allowed in them"), &[]),
            None => ok("no firewall found"),
        });
    }
    found
}

/// Zone of each interface from `firewall-cmd --get-active-zones`: lines without
/// indentation are zones, the others tell their interfaces.
fn interface_zones(active: &str) -> BTreeMap<String, String> {
    let (mut zones, mut zone) = (BTreeMap::new(), "");
    for line in active.lines() {
        if let Some(interfaces) = line.trim().strip_prefix("interfaces:") {
            zones.extend(interfaces.split_whitespace().map(|i| (i.to_string(), zone.to_string())));
        } else if !line.starts_with(char::is_whitespace) {
            zone = line.split_whitespace().next().unwrap_or_default();
        }
    }
    zones
}

/// Checks the saved configuration, which is readable without a password.
fn firewalld(port: u16, local: bool, chosen: &[String]) -> Vec<Finding> {
    let default = std::fs::read_to_string("/etc/firewalld/firewalld.conf")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("DefaultZone=").map(|z| z.trim().to_string())))
        .unwrap_or_else(|| "public".into());
    let zones = interface_zones(&output(&["firewall-cmd", "--get-active-zones"]).unwrap_or_default());
    let interfaces: BTreeSet<String> = net::possible(chosen)
        .into_iter()
        .filter(|(_, ip)| !ip.is_loopback() && (local || net::is_tailscale(*ip)))
        .map(|(name, _)| name)
        .collect();
    let setup = match port {
        remoteanything_protocol::DEFAULT_PORT => "remoteanything-setup".to_string(),
        _ => format!("remoteanything-setup --port {port}"),
    };
    let mut found = Vec::new();
    for interface in interfaces {
        let zone = zones.get(&interface).unwrap_or(&default);
        let xml = ["/etc/firewalld/zones", "/usr/lib/firewalld/zones"]
            .iter()
            .find_map(|d| std::fs::read_to_string(format!("{d}/{zone}.xml")).ok())
            .unwrap_or_default();
        let tailscale = interface.starts_with("tailscale");
        if zone_allows(&xml, "tcp", port, tailscale) {
            found.push(ok(format!("the firewall lets phones in on {interface} (firewalld zone {zone})")));
        } else if tailscale {
            let text = format!("the firewall blocks phones coming over Tailscale (firewalld zone {zone})");
            found.push(problem(text, &[&setup]));
            continue;
        } else {
            found.push(problem(
                format!("the firewall blocks phones on {interface} (firewalld zone {zone}). At home, choose this network in the setup; elsewhere leave it blocked"),
                &[&setup],
            ));
            continue;
        }
        if !tailscale && !zone_allows(&xml, "udp", 5353, false) && !xml.contains(r#"<service name="mdns"/>"#)
        {
            let text =
                format!("firewalld zone {zone} hides the computer from the automatic search on {interface}");
            found.push(note(text, &[&setup]));
        }
    }
    found
}

/// Whether a zone file opens a port for everyone, or at least for Tailscale.
fn zone_allows(xml: &str, protocol: &str, port: u16, tailscale: bool) -> bool {
    let (mut in_rule, mut from_tailscale) = (false, false);
    xml.split('<').any(|tag| {
        let value = |name: &str| tag.split(&format!(" {name}=\"")).nth(1)?.split('"').next();
        match tag.split([' ', '>', '/']).find(|s| !s.is_empty()) {
            Some("rule") => (in_rule, from_tailscale) = (!tag.starts_with('/'), false),
            Some("source") => from_tailscale = value("address") == Some("100.64.0.0/10"),
            Some("zone") if value("target") == Some("ACCEPT") => return true,
            Some("port") if !in_rule || tailscale && from_tailscale => {
                let (Some(range), Some(p)) = (value("port"), value("protocol")) else { return false };
                let (from, to) = range.split_once('-').unwrap_or((range, range));
                return p == protocol
                    && from.parse::<u16>().is_ok_and(|f| f <= port)
                    && to.parse::<u16>().is_ok_and(|t| port <= t);
            }
            _ => {}
        }
        false
    })
}

/// Checks from another computer why `address` cannot be reached.
pub async fn reach(address: &str) -> Finding {
    let target = match tokio::net::lookup_host(address).await.ok().and_then(|mut a| a.next()) {
        Some(t) => t,
        None => return problem(format!("{address} is not an address in the form host:port"), &[]),
    };
    let attempt = tokio::net::TcpStream::connect(target);
    match tokio::time::timeout(Duration::from_secs(4), attempt).await {
        Ok(Ok(_)) => match crate::Client::connect(address, None).await {
            Ok(c) => {
                let name = c.server_name.clone();
                c.close().await;
                ok(format!("{address} answers as {name:?}"))
            }
            Err(e) => problem(format!("something else than RemoteAnything answers on {address}: {e:#}"), &[]),
        },
        Ok(Err(e)) if e.kind() == ErrorKind::ConnectionRefused => problem(
            format!("{target} is reachable, but the agent is not running there or uses another port"),
            &["ractl doctor   # on that computer"],
        ),
        result => {
            let own = net::sorted(&net::possible(&[]));
            let tail = own.iter().any(|ip| net::is_tailscale(*ip));
            if net::is_tailscale(target.ip()) {
                return if tail {
                    problem(
                        format!(
                            "{target} does not answer over Tailscale: that computer is off, disconnected from Tailscale, or its firewall blocks it"
                        ),
                        &["tailscale ping <computer>"],
                    )
                } else {
                    problem("Tailscale is off on this device", &["sudo tailscale up"])
                };
            }
            if !own.iter().any(|ip| same_network(*ip, target.ip())) {
                return problem(
                    format!(
                        "{target} is in a different network than this device; join the same Wi-Fi or use Tailscale"
                    ),
                    &[],
                );
            }
            match result {
                Ok(Err(e)) if e.kind() != ErrorKind::TimedOut => {
                    problem(format!("{target} cannot be reached, the computer is probably off: {e}"), &[])
                }
                _ => problem(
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
    fn reads_firewalld_zones() {
        let zone = r#"<?xml version="1.0"?><zone>
            <service name="ssh"/>
            <port port="9512" protocol="tcp"/>
            <port port="9700-9800" protocol="udp"/>
            <rule family="ipv4"><source address="100.64.0.0/10"/><port port="8787" protocol="tcp"/><accept/></rule>
            <port port="1-20" protocol="tcp"/>
        </zone>"#;
        for tailscale in [false, true] {
            let allows = |protocol, port| zone_allows(zone, protocol, port, tailscale);
            assert!(allows("tcp", 9512) && allows("udp", 9797) && allows("tcp", 20) && !allows("tcp", 9797));
            // Opened for Tailscale only.
            assert_eq!(allows("tcp", 8787), tailscale);
        }
        assert!(zone_allows(r#"<zone target="ACCEPT">"#, "tcp", 1, false));
        assert!(!zone_allows("", "tcp", 1, true));
    }

    #[test]
    fn reads_the_zone_of_each_interface() {
        let zones =
            interface_zones("docker\n  interfaces: docker0 br-1\npublic (default)\n  interfaces: wlan0\n");
        assert_eq!(zones["br-1"], "docker");
        assert_eq!(zones["wlan0"], "public");
        assert_eq!(zones.len(), 3);
    }

    #[test]
    fn networks() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(same_network(ip("192.168.1.5"), ip("192.168.1.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("192.168.2.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("fd00::1")));
    }
}
