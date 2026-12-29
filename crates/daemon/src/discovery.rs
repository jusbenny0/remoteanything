//! Announces the computer on the local network over mDNS.

use std::net::IpAddr;

use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use remoteanything_protocol::{PROTOCOL_VERSION, SERVICE_TYPE, handshake::encode};

use crate::identity::Identity;
use crate::net;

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

    /// Announces the local addresses among `listening`. Tailscale has no multicast.
    pub fn announce(
        &mut self,
        name: &str,
        identity: &Identity,
        listening: &[IpAddr],
        port: u16,
    ) -> Result<(), String> {
        let local: Vec<IpAddr> =
            listening.iter().copied().filter(|ip| !ip.is_loopback() && !net::is_tailscale(*ip)).collect();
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
