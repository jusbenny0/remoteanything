//! Finds out why a phone cannot reach or control this computer.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use remoteanything_daemon::input::layouts::Layouts;
use remoteanything_daemon::sys::layouts::Plasma;
use remoteanything_daemon::{home, input, net};
use remoteanything_protocol::local::Status;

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
        Some(s) => {
            found.push(ok("agent", format!("the agent {} is running as {:?}", s.version, s.server_name)))
        }
        None => found.push(problem(
            "agent_off",
            "the agent is not running",
            &["systemctl --user enable --now remoteanything", "journalctl --user -u remoteanything -n 20"],
        )),
    }
    found.push(permission());
    found.push(match Plasma::default().read() {
        Ok((layouts, _)) => {
            let names: Vec<String> = layouts.iter().map(|l| format!("{} {}", l.layout, l.variant)).collect();
            ok(
                "layouts",
                format!(
                    "keyboard layouts: {}",
                    names.iter().map(|n| n.trim()).collect::<Vec<_>>().join(", ")
                ),
            )
        }
        Err(_) => note(
            "layouts_unknown",
            "this desktop does not tell its keyboard layouts; text needs `layouts` in config.toml",
            &["echo 'layouts = [\"us\"]' >> ~/.config/remoteanything/config.toml"],
        ),
    });
    if !installed("wpctl") {
        found.push(problem("wpctl", "volume needs wpctl, which belongs to WirePlumber", &[]));
    }

    let addresses = net::sorted(&net::possible(chosen));
    let local: Vec<IpAddr> =
        addresses.iter().copied().filter(|ip| !ip.is_loopback() && !net::is_tailscale(*ip)).collect();
    let tailscale_only = addresses.iter().any(|ip| net::is_tailscale(*ip));
    if local.is_empty() && !chosen.is_empty() {
        let text = format!("no local network address on {}, chosen in config.toml", chosen.join(", "));
        found.push(if tailscale_only {
            note("no_network", text, &[])
        } else {
            problem("no_network", text, &[])
        });
    } else if local.is_empty() {
        found.push(problem(
            "no_network",
            "this computer has no local network address, connect it to Wi-Fi or a cable",
            &[],
        ));
    } else {
        let list: Vec<String> = local.iter().map(|ip| ip.to_string()).collect();
        found.push(ok("network", format!("local network: {}", list.join(", "))));
    }
    if let Some(s) = status {
        let listening: Vec<IpAddr> =
            s.listening.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).map(|a| a.ip()).collect();
        if !local.is_empty() {
            found.extend(s.local_problem.as_deref().map(|why| {
                // On the way that is how it should be.
                home_problem(why, listening.iter().any(|ip| net::is_tailscale(*ip)))
            }));
        }
        found.extend(closed(&s.closed, port, net::kernel_problem()));
        if let Some(p) = &s.certificate_problem {
            found.push(note(
                "certificate",
                format!("browsers warn at the Tailscale name: {p}"),
                &[
                    "https://login.tailscale.com/admin/dns   # HTTPS Certificates",
                    "sudo tailscale set --operator=$USER   # once, see docs/WEB.md",
                ],
            ));
        }
        if let Some(p) = s.discovery_problem.as_ref().filter(|_| s.local_problem.is_none()) {
            found.push(note(
                "discovery",
                format!("phones have to scan the QR code, they do not find the computer by themselves: {p}"),
                &["remoteanything-setup --home NAME   # at home, with a name from: nmcli connection show"],
            ));
        }
    }
    if let Some(s) = status.filter(|_| chosen.is_empty()) {
        let listening: Vec<IpAddr> =
            s.listening.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).map(|a| a.ip()).collect();
        found.extend(beside_home(&net::possible(&[]), &listening).into_iter().map(|name| {
            let text = format!(
                "{name} has an address in the subnet of your home network, but its network is not chosen as home. If it is the same network, phones are refused when their connection arrives there; choose it too"
            );
            note("beside_home", text, &["remoteanything-setup --home NAME   # with a name from: nmcli connection show"])
        }));
    }
    found.push(tailscale());
    let listening: Option<Vec<SocketAddr>> =
        status.map(|s| s.listening.iter().filter_map(|a| a.parse().ok()).collect());
    let interfaces = net::possible(chosen)
        .into_iter()
        .filter(|(_, ip)| !ip.is_loopback())
        .filter(|(_, ip)| listening.as_ref().is_none_or(|all| all.iter().any(|a| a.ip() == *ip)))
        .map(|(name, _)| name)
        .collect();
    found.extend(firewall(port, &interfaces, chosen));
    if status.is_some() && output(&["systemctl", "--user", "is-enabled", "remoteanything"]).is_none() {
        found.push(note(
            "autostart",
            "the agent does not start at login",
            &["systemctl --user enable remoteanything"],
        ));
    }
    found
}

/// Why phones cannot use the local network. That nobody chose it is no mistake.
fn home_problem(why: &str, reachable: bool) -> Finding {
    let text = format!("phones in the local network cannot connect: {why}");
    let fix = ["remoteanything-setup   # at home, it asks which network that is"];
    let on_purpose = [home::NONE_CHOSEN, home::ANOTHER].contains(&why);
    if on_purpose || reachable { note("home_off", text, &fix) } else { problem("home_off", text, &fix) }
}

/// Addresses in chosen networks where the agent cannot listen.
fn closed(addresses: &[IpAddr], port: u16, kernel: Option<String>) -> Vec<Finding> {
    if let Some(p) = kernel {
        return vec![problem("kernel", format!("the agent is reachable only from this computer: {p}"), &[])];
    }
    let one = |ip| {
        let text = format!("the agent cannot listen on {ip}, another program may use port {port}");
        problem("port_taken", text, &[&format!("ss -ltnp 'sport = :{port}'")])
    };
    addresses.iter().map(one).collect()
}

fn permission() -> Finding {
    const RULE: &str = "/etc/udev/rules.d/60-remoteanything.rules";
    match input::problem() {
        None => ok("input", "mouse and keyboard: allowed"),
        Some(p) if Path::new(RULE).exists() => problem(
            "input_waits",
            format!("{p}. The rule is installed but not active yet"),
            &["sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput"],
        ),
        Some(p) => problem("input_off", p, &["remoteanything-setup"]),
    }
}

fn tailscale() -> Finding {
    if !installed("tailscale") {
        return note(
            "tailscale_missing",
            "Tailscale is not installed; the computer is reachable on the local network only",
            &[],
        );
    }
    let state = output(&["tailscale", "status", "--json"])
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["BackendState"].as_str().map(String::from));
    match state.as_deref() {
        Some("Running") => ok("tailscale", "Tailscale is connected"),
        Some("NeedsLogin") => note("tailscale_login", "Tailscale is not signed in", &["sudo tailscale up"]),
        Some("Stopped") => note("tailscale_off", "Tailscale is turned off", &["sudo tailscale up"]),
        _ => note(
            "tailscale_service",
            "the Tailscale service is not running",
            &["sudo systemctl enable --now tailscaled"],
        ),
    }
}

/// Asks `remoteanything-setup`, so that both always agree. `interfaces` are
/// those the agent listens on; elsewhere the firewall may stay closed.
fn firewall(port: u16, interfaces: &BTreeSet<String>, chosen: &[String]) -> Vec<Finding> {
    let setup = std::env::current_exe()
        .map(|exe| exe.with_file_name("remoteanything-setup"))
        .ok()
        .filter(|path| path.is_file())
        .map_or("remoteanything-setup".into(), |path| path.display().to_string());
    let port_text = port.to_string();
    let mut argv = vec![setup.as_str(), "--port", &port_text, "--check"];
    argv.extend(interfaces.iter().map(String::as_str));
    if interfaces.is_empty() {
        return vec![];
    }
    let Some(states) = output(&argv) else {
        return vec![note(
            "firewall_unknown",
            "the firewall was not checked, remoteanything-setup is missing or failed",
            &[],
        )];
    };
    let found: Vec<Finding> = states
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some(firewall_state(port, words.next()?, words.next()?, words.next()?, chosen))
        })
        .collect();
    if !found.is_empty() {
        return found;
    }
    let other =
        ["nftables", "iptables"].into_iter().find(|u| output(&["systemctl", "is-active", u]).is_some());
    vec![match other {
        Some(u) => note(
            "firewall_other",
            format!("{u} rules are active; TCP port {port} must be allowed in them"),
            &[],
        ),
        None => ok("firewall_none", "no firewall found"),
    }]
}

/// One line of `remoteanything-setup --check`. Never "ok", because only the
/// administrator can see what the firewall does now.
fn firewall_state(port: u16, state: &str, interface: &str, zone: &str, chosen: &[String]) -> Finding {
    let place = if zone == "ufw" { "ufw".to_string() } else { format!("firewalld zone {zone}") };
    if state == "opened" {
        let text = format!(
            "the setup opened the firewall for phones on {interface} ({place}); only the administrator can see whether that still holds. If they cannot connect, run it again"
        );
        return note("firewall_opened", text, &["remoteanything-setup"]);
    }
    if state == "refused" {
        let text = "the firewall stays closed for Tailscale, as chosen with --no-tailscale; remoteanything-setup --tailscale would open it";
        return note("firewall_refused", text, &[]);
    }
    let text = format!(
        "the setup has not opened the firewall on {interface} ({place}); only the administrator can see whether something else did"
    );
    if interface.starts_with("tailscale") {
        return problem("firewall_shut", text, &["remoteanything-setup"]);
    }
    if chosen.iter().any(|c| c == interface) {
        let text = format!("{text}. It was chosen in config.toml, so open TCP port {port} for it yourself");
        return note("firewall_own", text, &[]);
    }
    let name = output(&["nmcli", "--get-values", "GENERAL.CONNECTION", "device", "show", interface]);
    let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| "NAME".into()).replace('\'', r"'\''");
    problem(
        "firewall_shut",
        format!("{text}. Open it only at home"),
        &[&format!("remoteanything-setup --home '{name}'")],
    )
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

/// Interfaces the agent does not listen on, in the same subnet as one it does.
/// Linux may answer the phones there in place of the right one.
fn beside_home(all: &[(String, IpAddr)], listening: &[IpAddr]) -> BTreeSet<String> {
    let home = |ip: &IpAddr| !ip.is_loopback() && !net::is_tailscale(*ip) && listening.contains(ip);
    all.iter()
        .filter(|(_, ip)| !listening.contains(ip))
        .filter(|(_, ip)| all.iter().any(|(_, own)| home(own) && same_network(*own, *ip)))
        .map(|(name, _)| name.clone())
        .collect()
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
    fn says_what_to_do_about_the_firewall() {
        let state = |state, interface| firewall_state(9797, state, interface, "public", &["br0".into()]);
        for interface in ["wlan0", "tailscale0"] {
            let opened = state("opened", interface);
            assert!(matches!(opened.level, Level::Note) && opened.fix == ["remoteanything-setup"]);
        }
        let unknown = state("unknown", "none0");
        assert!(matches!(unknown.level, Level::Problem));
        assert_eq!(unknown.fix, ["remoteanything-setup --home 'NAME'"]);
        assert_eq!(state("unknown", "tailscale0").fix, ["remoteanything-setup"]);
        // Chosen, so nothing to repair.
        let refused = state("refused", "tailscale0");
        assert!(matches!(refused.level, Level::Note) && refused.fix.is_empty());
        // Nothing the setup could do.
        assert!(state("unknown", "br0").fix.is_empty());
    }

    #[test]
    fn only_a_chosen_network_can_be_a_problem() {
        let level = |why, reachable| home_problem(why, reachable).level;
        for why in [home::NONE_CHOSEN, home::ANOTHER] {
            assert!(matches!(level(why, false), Level::Note), "{why}");
        }
        assert!(matches!(level("NetworkManager does not answer", false), Level::Problem));
        assert!(matches!(level("NetworkManager does not answer", true), Level::Note));
        assert!(closed(&[], 9797, None).is_empty());
        let found = closed(&["192.168.1.2".parse().unwrap()], 9797, None);
        assert!(found.len() == 1 && matches!(found[0].level, Level::Problem));
        assert!(found[0].text.contains("192.168.1.2"));
    }

    #[test]
    fn notices_a_second_way_into_the_home_network() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let all =
            [("lo", "127.0.0.1"), ("eth0", "192.168.1.2"), ("wlan0", "192.168.1.3"), ("eth1", "10.0.0.2")]
                .map(|(name, addr)| (name.to_string(), ip(addr)));
        let beside =
            |listening: &[&str]| beside_home(&all, &listening.iter().map(|a| ip(a)).collect::<Vec<_>>());
        assert_eq!(beside(&["127.0.0.1", "192.168.1.3"]), BTreeSet::from(["eth0".to_string()]));
        assert!(beside(&["127.0.0.1", "192.168.1.2", "192.168.1.3"]).is_empty());
        assert!(beside(&["127.0.0.1"]).is_empty());
    }

    #[test]
    fn networks() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(same_network(ip("192.168.1.5"), ip("192.168.1.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("192.168.2.9")));
        assert!(!same_network(ip("192.168.1.5"), ip("fd00::1")));
    }
}
