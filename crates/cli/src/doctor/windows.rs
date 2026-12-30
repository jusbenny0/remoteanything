//! What to look at on Windows.

use std::net::{IpAddr, SocketAddr};

use remoteanything_daemon::{home, net, sys};
use remoteanything_protocol::local::Status;

use super::{Finding, note, ok, problem};

/// Everything that can be checked on the computer itself. `chosen` are the
/// `interfaces` of `config.toml`, the only ones the agent uses then.
pub fn computer(status: Option<&Status>, port: u16, chosen: &[String]) -> Vec<Finding> {
    let mut found = Vec::new();
    match status {
        Some(s) => {
            found.push(ok("agent", format!("the agent {} is running as {:?}", s.version, s.server_name)))
        }
        None => found.push(problem("agent_off", "the agent is not running", &["remoteanythingd"])),
    }
    found.push(match sys::autostart::is_on() {
        true => ok("autostart", "the agent starts at login"),
        false => {
            note("autostart_off", "the agent does not start at login", &["remoteanythingd --autostart on"])
        }
    });
    found.push(note("administrator", "windows that run as administrator, the lock screen and questions of Windows about permissions cannot be controlled; Windows lets no other program do that", &[]));
    match home::networks() {
        Err(e) => found.push(problem("network_unknown", format!("Windows does not tell which network this is: {e}"), &[])),
        Ok(networks) if networks.is_empty() => {
            found.push(problem("no_network", "this computer is in no network, connect it to Wi-Fi or a cable", &[]));
        }
        Ok(networks) => found.extend(networks.iter().filter(|_| chosen.is_empty()).map(|n| {
            if n.is_private {
                return ok("network", format!("the network {:?} is private, phones in it can connect", n.name));
            }
            let text = format!(
                "Windows treats the network {:?} as public, so phones in it cannot connect. If it is your home, make it private",
                n.name
            );
            note("network_public", text, &["start ms-settings:network"])
        })),
    }
    if let Some(s) = status {
        let listening: Vec<IpAddr> =
            s.listening.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).map(|a| a.ip()).collect();
        found.push(match listening.iter().any(|ip| net::is_tailscale(*ip)) {
            true => ok("tailscale", "Tailscale is connected"),
            false => note(
                "tailscale_off",
                "the computer is not reachable over Tailscale, only in the local network",
                &[],
            ),
        });
        found.extend(s.closed.iter().map(|ip| {
            let text = format!("the agent cannot listen on {ip}, another program may use port {port}");
            problem("port_taken", text, &[&format!("netstat -ano | findstr :{port}")])
        }));
        found.extend(s.certificate_problem.iter().map(|p| {
            note(
                "certificate",
                format!("browsers warn at the Tailscale name: {p}"),
                &["https://login.tailscale.com/admin/dns   # HTTPS Certificates"],
            )
        }));
    }
    found.push(note(
        "firewall_unknown",
        format!("if phones cannot connect, the firewall may block TCP port {port} for remoteanythingd"),
        &["start ms-settings:windowsdefender"],
    ));
    found
}
