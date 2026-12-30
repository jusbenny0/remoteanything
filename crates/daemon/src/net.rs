//! Which addresses the daemon listens on and which peers it talks to.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;

use tokio::net::{TcpListener, TcpSocket};

/// Loopback, private (RFC 1918, ULA) or Tailscale. Nothing else is ever served.
pub fn is_private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || is_tailscale_v4(v4),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
    }
}

/// The shared range 100.64.0.0/10, which Tailscale uses.
fn is_tailscale_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..128).contains(&o[1])
}

fn is_tailscale_v6(ip: Ipv6Addr) -> bool {
    ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0]
}

pub fn is_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_tailscale_v4(v4),
        IpAddr::V6(v6) => is_tailscale_v6(v6),
    }
}

/// Where the agent may listen, besides loopback.
#[derive(Default)]
pub struct Places<'a> {
    /// Interfaces from `config.toml`; if there are any, nothing else counts.
    pub interfaces: &'a [String],
    /// All real network cards, in whatever network.
    pub everywhere: bool,
    /// Interfaces that are in a home network now.
    pub home: BTreeSet<String>,
}

/// Decides about one address of one interface.
fn listen_on(name: &str, ip: IpAddr, physical: bool, places: &Places) -> bool {
    let chosen = places.interfaces;
    if ip.is_loopback() {
        return true;
    }
    if name.starts_with("tailscale") {
        return is_tailscale(ip) && (chosen.is_empty() || chosen.iter().any(|c| c == name));
    }
    // 100.64.0.0/10 outside Tailscale belongs to an internet provider.
    let wanted = if chosen.is_empty() {
        places.home.contains(name) || places.everywhere && physical
    } else {
        chosen.iter().any(|c| c == name)
    };
    wanted && is_private(ip) && !is_tailscale(ip)
}

/// A real network card, or a bridge or bond containing one. Containers and
/// virtual machines have neither.
fn is_physical(name: &str) -> bool {
    let dir = Path::new("/sys/class/net").join(name);
    let lower = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    dir.join("device").exists()
        || lower
            .filter(|e| e.file_name().to_string_lossy().starts_with("lower_"))
            .any(|e| e.path().join("device").exists())
}

/// Interfaces and addresses to listen on right now.
pub fn listen_interfaces(places: &Places) -> std::io::Result<Vec<(String, IpAddr)>> {
    Ok(if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|i| listen_on(&i.name, i.ip(), is_physical(&i.name), places))
        .map(|i| (i.name.clone(), i.ip()))
        .collect())
}

/// Which interface may bring connections to which address. Linux answers for an
/// address on every interface, so without this a foreign network could reach the
/// address the computer has in the home network at the same time. A cable and a
/// Wi-Fi in the same network do stand in for each other.
pub fn doors(interfaces: &[(String, IpAddr)]) -> BTreeSet<(String, IpAddr)> {
    let kind = |ip: IpAddr| (ip.is_loopback(), is_tailscale(ip));
    let through = |own: IpAddr| interfaces.iter().filter(move |(_, ip)| kind(*ip) == kind(own));
    interfaces.iter().flat_map(|(_, own)| through(*own).map(|(name, _)| (name.clone(), *own))).collect()
}

/// The number of an interface. One that is created again gets a new number under
/// the same name, and what listened on the old one hears nothing any more.
pub fn number(name: &str) -> Option<u32> {
    let any = rustix::net::socket(rustix::net::AddressFamily::INET, rustix::net::SocketType::DGRAM, None);
    rustix::net::netdevice::name_to_index(any.ok()?, name).ok()
}

/// Why no address besides loopback works, if the kernel is the reason.
pub fn kernel_problem() -> Option<String> {
    let bound = TcpSocket::new_v4().and_then(|any| only_through(&any, "lo"));
    bound.err().filter(|e| e.kind() == ErrorKind::Unsupported).map(|e| e.to_string())
}

fn only_through(socket: &TcpSocket, name: &str) -> std::io::Result<()> {
    socket.bind_device(Some(name.as_bytes())).map_err(|e| match e.kind() {
        // Before that, only root was allowed to do it.
        ErrorKind::PermissionDenied => std::io::Error::new(
            ErrorKind::Unsupported,
            "Linux 5.7 or newer is needed for local networks and Tailscale",
        ),
        _ => e,
    })
}

/// Listens on `address` for what arrives through the interface `name`.
pub fn bind(name: &str, address: SocketAddr) -> std::io::Result<TcpListener> {
    let socket = if address.is_ipv6() { TcpSocket::new_v6() } else { TcpSocket::new_v4() }?;
    socket.set_reuseaddr(true)?;
    if !address.ip().is_loopback() {
        only_through(&socket, name)?;
    }
    socket.bind(address)?;
    socket.listen(1024)
}

/// Interfaces and addresses it could use at most, if every network was home.
/// `chosen` are the `interfaces` of `config.toml`.
pub fn possible(chosen: &[String]) -> Vec<(String, IpAddr)> {
    let places = Places { interfaces: chosen, everywhere: true, ..Places::default() };
    listen_interfaces(&places).unwrap_or_default()
}

/// Local network, then Tailscale, then loopback.
pub fn sorted(interfaces: &[(String, IpAddr)]) -> Vec<IpAddr> {
    let mut found: Vec<IpAddr> = interfaces.iter().map(|(_, ip)| *ip).collect();
    found.sort_by_key(|ip| (ip.is_loopback(), is_tailscale(*ip), ip.is_ipv6(), *ip));
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn default_interfaces() {
        let everywhere = Places { everywhere: true, ..Places::default() };
        let auto = |name, addr, physical| listen_on(name, ip(addr), physical, &everywhere);
        assert!(auto("lo", "127.0.0.1", false) && auto("lo", "::1", false));
        assert!(auto("wlan0", "192.168.1.2", true) && auto("eth0", "fd00::5", true));
        assert!(auto("tailscale0", "100.64.0.7", false));
        assert!(auto("tailscale0", "fd7a:115c:a1e0::1", false));
        for (name, addr, physical) in [
            ("docker0", "172.17.0.1", false),
            ("eth0", "203.0.113.4", true),
            ("eth0", "2001:db8::1", true),
            ("eth0", "fe80::1", true),
            ("wwan0", "100.70.0.1", true),
            ("eth0", "0.0.0.0", true),
        ] {
            assert!(!auto(name, addr, physical), "{name} {addr}");
        }
    }

    #[test]
    fn only_chosen_interfaces_are_possible() {
        assert!(possible(&["surely-not-there".into()]).iter().all(|(_, ip)| ip.is_loopback()));
    }

    #[test]
    fn chosen_interfaces_never_open_public_addresses() {
        let chosen = Places { interfaces: &["virbr0".to_string()], everywhere: true, ..Places::default() };
        assert!(listen_on("virbr0", ip("10.1.1.1"), false, &chosen));
        assert!(!listen_on("virbr0", ip("203.0.113.5"), false, &chosen));
        assert!(!listen_on("wlan0", ip("192.168.1.2"), true, &chosen));
        assert!(!listen_on("tailscale0", ip("100.64.0.8"), false, &chosen));
        assert!(listen_on("lo", ip("127.0.0.1"), false, &chosen));
    }

    #[test]
    fn a_foreign_network_is_left_out() {
        let at_home = Places { home: BTreeSet::from(["wlan0".to_string()]), ..Places::default() };
        assert!(listen_on("wlan0", ip("192.168.1.2"), true, &at_home));
        assert!(!listen_on("wlan0", ip("203.0.113.4"), true, &at_home));
        assert!(!listen_on("eth0", ip("192.168.1.3"), true, &at_home));
        // The same address, and even the same interface, somewhere else.
        let away = Places::default();
        assert!(!listen_on("wlan0", ip("192.168.1.2"), true, &away));
        assert!(listen_on("tailscale0", ip("100.64.0.7"), false, &away));
        assert!(listen_on("lo", ip("127.0.0.1"), false, &away));
    }

    #[test]
    fn a_door_leads_to_addresses_of_its_kind() {
        let all = [
            ("lo", "127.0.0.1"),
            ("eth0", "192.168.1.2"),
            ("wlan0", "192.168.1.3"),
            ("wlan0", "fd00::3"),
            ("tailscale0", "100.64.0.7"),
        ]
        .map(|(name, addr)| (name.to_string(), ip(addr)));
        let doors = doors(&all);
        let open = |name: &str, addr| doors.contains(&(name.to_string(), ip(addr)));
        assert!(open("eth0", "192.168.1.3") && open("wlan0", "192.168.1.2") && open("eth0", "fd00::3"));
        assert!(open("lo", "127.0.0.1") && open("tailscale0", "100.64.0.7"));
        assert_eq!(doors.len(), 8);
    }

    #[tokio::test]
    async fn a_door_opens_without_the_administrator() {
        assert_eq!(kernel_problem(), None);
        assert!(number("lo").is_some() && number("surely-not-there").is_none());
        let listener = bind("lo", "127.0.0.1:0".parse().unwrap()).unwrap();
        assert!(tokio::net::TcpStream::connect(listener.local_addr().unwrap()).await.is_ok());
    }

    #[test]
    fn peers() {
        assert!(is_private(ip("::ffff:192.168.1.1")) && is_private(ip("100.100.1.1")));
        assert!(!is_private(ip("::ffff:203.0.113.5")) && !is_private(ip("2001:db8::1")));
    }
}
