//! Announces the computer on the local network over mDNS.

use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use std::time::Duration;

use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use remoteanything_protocol::{PROTOCOL_VERSION, SERVICE_TYPE, handshake::encode};

use crate::config::Announce;
use crate::identity::Identity;
use crate::net;

/// The firewalld zone that `remoteanything-setup` gives to home networks.
const HOME_ZONE: &str = "remoteanything";

/// Local addresses to announce. Tailscale has no multicast.
pub fn addresses(mode: Announce, listening: &[(String, IpAddr)], home: &BTreeSet<String>) -> Vec<IpAddr> {
    listening
        .iter()
        .filter(|(name, ip)| {
            let allowed = match mode {
                Announce::Home => home.contains(name),
                Announce::Everywhere => true,
                Announce::Off => false,
            };
            allowed && !ip.is_loopback() && !net::is_tailscale(*ip)
        })
        .map(|(_, ip)| *ip)
        .collect()
}

/// Tells which interfaces are in a home network right now.
#[derive(Default)]
pub struct HomeNetworks {
    bus: Option<zbus::Connection>,
}

impl HomeNetworks {
    /// Without firewalld, or if it does not answer, no network counts as home.
    pub async fn interfaces(&mut self) -> Result<BTreeSet<String>, String> {
        let found = self.ask().await;
        if found.is_err() {
            self.bus = None;
        }
        match found {
            Ok(home) if home.is_empty() => Err("this network is not chosen as home in the setup".into()),
            Ok(home) => Ok(home),
            Err(e) => Err(format!("firewalld does not tell which network is home ({e})")),
        }
    }

    async fn ask(&mut self) -> zbus::Result<BTreeSet<String>> {
        let bus = match &self.bus {
            Some(b) => b,
            None => {
                let builder = zbus::connection::Builder::system()?.method_timeout(Duration::from_secs(3));
                self.bus.insert(builder.build().await?)
            }
        };
        let answer = bus
            .call_method(
                Some("org.fedoraproject.FirewallD1"),
                "/org/fedoraproject/FirewallD1",
                Some("org.fedoraproject.FirewallD1.zone"),
                "getActiveZones",
                &(),
            )
            .await?;
        Ok(home_interfaces(answer.body().deserialize()?))
    }
}

type Zones = HashMap<String, HashMap<String, Vec<String>>>;

fn home_interfaces(mut zones: Zones) -> BTreeSet<String> {
    let interfaces = zones.remove(HOME_ZONE).and_then(|mut z| z.remove("interfaces"));
    interfaces.unwrap_or_default().into_iter().collect()
}

pub struct Discovery {
    daemon: ServiceDaemon,
    announced: Vec<IpAddr>,
}

impl Discovery {
    pub fn new() -> Result<Discovery, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        daemon.disable_interface(IfKind::All).map_err(|e| e.to_string())?;
        Ok(Discovery { daemon, announced: Vec::new() })
    }

    /// Announces `local`, and nothing on other interfaces.
    pub fn announce(
        &mut self,
        name: &str,
        identity: &Identity,
        local: Vec<IpAddr>,
        port: u16,
    ) -> Result<(), String> {
        if local == self.announced {
            return Ok(());
        }
        let text = |e: mdns_sd::Error| e.to_string();
        for ip in self.announced.iter().filter(|ip| !local.contains(ip)) {
            self.daemon.disable_interface(IfKind::Addr(*ip)).map_err(text)?;
        }
        for ip in local.iter().filter(|ip| !self.announced.contains(ip)) {
            self.daemon.enable_interface(IfKind::Addr(*ip)).map_err(text)?;
        }
        self.announced = local;
        if self.announced.is_empty() {
            return Ok(());
        }
        // An own host name, to stay out of the way of Avahi's `<host>.local`.
        let id = identity.server_id();
        let (version, fingerprint) = (PROTOCOL_VERSION.to_string(), encode(&identity.fingerprint));
        let properties = [("v", version.as_str()), ("id", id.as_str()), ("fp", fingerprint.as_str())];
        let service = ServiceInfo::new(
            &format!("{SERVICE_TYPE}.local."),
            // A dot would split the instance name.
            &name.replace('.', "-"),
            &format!("ra-{id}.local."),
            &self.announced[..],
            port,
            &properties[..],
        )
        .map_err(text)?;
        self.daemon.register(service).map_err(text)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // Tells the network that the service is gone.
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_the_zone_of_the_setup() {
        let zone = |names: &[&str]| {
            let names = names.iter().map(ToString::to_string).collect();
            HashMap::from([("interfaces".to_string(), names), ("sources".to_string(), vec![])])
        };
        let mut zones = Zones::from([("public".into(), zone(&["wlan0"]))]);
        assert!(home_interfaces(zones.clone()).is_empty());
        zones.insert("remoteanything".into(), zone(&["eth0"]));
        assert_eq!(home_interfaces(zones), BTreeSet::from(["eth0".to_string()]));
    }

    #[test]
    fn announces_only_where_it_is_allowed() {
        let listening: Vec<(String, IpAddr)> = [
            ("lo", "127.0.0.1"),
            ("eth0", "192.168.1.2"),
            ("wlan0", "10.0.0.1"),
            ("tailscale0", "100.64.0.7"),
        ]
        .map(|(name, ip)| (name.into(), ip.parse().unwrap()))
        .into();
        let shown = |mode, home: &[&str]| -> Vec<String> {
            let home = home.iter().map(|h| h.to_string()).collect();
            addresses(mode, &listening, &home).iter().map(ToString::to_string).collect()
        };
        assert!(shown(Announce::Home, &[]).is_empty(), "a foreign network");
        assert_eq!(shown(Announce::Home, &["eth0", "tailscale0"]), ["192.168.1.2"]);
        assert_eq!(shown(Announce::Everywhere, &[]), ["192.168.1.2", "10.0.0.1"]);
        assert!(shown(Announce::Off, &["eth0"]).is_empty());
        assert_eq!(crate::config::Config::default().discovery, Announce::Home);
    }
}
