//! Turning on other computers in the local network (Wake on LAN).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use remoteanything_protocol::computer::{Machine, Wake};
use remoteanything_protocol::handshake::encode;
use tokio::net::UdpSocket;

use crate::error::Failure;
use crate::{files, net};

const MAX_MACHINES: usize = 50;
/// The usual port for it. Nobody listens there, the network card reads along.
const PORT: u16 = 9;
/// A packet may get lost, and nobody answers.
const TIMES: u32 = 3;

pub struct Machines {
    path: PathBuf,
    list: Mutex<Vec<Machine>>,
}

impl Machines {
    pub fn load(state: &Path) -> Result<Machines> {
        let path = state.join("machines.json");
        let list = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => Vec::new(),
        };
        Ok(Machines { path, list: Mutex::new(list) })
    }

    pub fn list(&self) -> Wake {
        Wake { machines: self.list.lock().unwrap().clone(), own: own(Path::new("/sys/class/net")) }
    }

    pub fn add(&self, name: &str, mac: &str) -> Result<(), Failure> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(Failure::bad_request("the name must have 1 to 80 characters"));
        }
        let wrong = "this is not the hardware address of one computer, such as 02:00:00:00:00:01";
        let mac = text(parse(mac).ok_or_else(|| Failure::bad_request(wrong))?);
        self.change(|list| {
            list.retain(|m| m.mac != mac);
            if list.len() >= MAX_MACHINES {
                return Err(Failure::bad_request("there are too many computers in the list"));
            }
            list.push(Machine { id: encode(&files::random::<6>()), name: name.into(), mac });
            list.sort_by_key(|m| m.name.to_lowercase());
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        self.change(|list| {
            let before = list.len();
            list.retain(|m| m.id != id);
            if list.len() == before { Err(unknown()) } else { Ok(()) }
        })
    }

    pub fn find(&self, id: &str) -> Result<Machine, Failure> {
        self.list.lock().unwrap().iter().find(|m| m.id == id).cloned().ok_or_else(unknown)
    }

    /// Memory only changes once the file is written.
    fn change(&self, edit: impl FnOnce(&mut Vec<Machine>) -> Result<(), Failure>) -> Result<(), Failure> {
        let mut list = self.list.lock().unwrap();
        let mut new = list.clone();
        edit(&mut new)?;
        let bytes = serde_json::to_vec_pretty(&new).map_err(Failure::failed)?;
        files::write_private(&self.path, &bytes).map_err(Failure::failed)?;
        *list = new;
        Ok(())
    }
}

fn unknown() -> Failure {
    Failure::not_found("there is no such computer in the list")
}

/// Wakes a computer in the networks where the agent listens, and only there: in
/// a foreign network everybody would see the address.
pub async fn send(mac: &str, listening: &[IpAddr]) -> Result<(), Failure> {
    let mac = parse(mac).ok_or_else(|| Failure::failed("the stored address is damaged"))?;
    let networks: Vec<(Ipv4Addr, Ipv4Addr)> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|i| listening.contains(&i.ip()) && !i.is_loopback() && !net::is_tailscale(i.ip()))
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some((v4.ip, v4.broadcast?)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect();
    if networks.is_empty() {
        return Err(Failure::unavailable("this computer is not in a local network that it may use"));
    }
    let mut sent = Err(Failure::failed("no network took the packet"));
    for turn in 0..TIMES {
        if turn > 0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        for (own, everybody) in &networks {
            match broadcast(*own, SocketAddr::from((*everybody, PORT)), &packet(mac)).await {
                Ok(()) => sent = Ok(()),
                Err(e) => tracing::debug!("cannot wake through {own}: {e}"),
            }
        }
    }
    sent
}

async fn broadcast(own: Ipv4Addr, to: SocketAddr, packet: &[u8]) -> std::io::Result<()> {
    let socket = UdpSocket::bind((own, 0)).await?;
    socket.set_broadcast(true)?;
    socket.send_to(packet, to).await.map(|_| ())
}

fn packet(mac: [u8; 6]) -> Vec<u8> {
    [&[0xff; 6][..], &mac.repeat(16)].concat()
}

/// Reads `02:00:00:00:00:01`, also with dashes or without anything between.
fn parse(text: &str) -> Option<[u8; 6]> {
    let text = text.trim();
    let digits: String = text.chars().filter(|c| !matches!(c, ':' | '-')).collect();
    let parted = [5, 0].contains(&text.matches([':', '-']).count());
    if !parted || digits.len() != 12 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut mac = [0; 6];
    for (i, byte) in mac.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
    }
    // Not zero, and not the address of a group or of everybody.
    (mac != [0; 6] && mac[0] & 1 == 0).then_some(mac)
}

fn text(mac: [u8; 6]) -> String {
    mac.map(|b| format!("{b:02x}")).join(":")
}

/// Addresses of the real network cards of this computer.
fn own(all: &Path) -> Vec<String> {
    let cards = std::fs::read_dir(all).into_iter().flatten().flatten().map(|e| e.path());
    let real = cards.filter(|p| p.join("device").exists());
    let mac = |p: PathBuf| {
        let read = |file: &str| std::fs::read_to_string(p.join(file)).ok();
        let ethernet = read("type").is_some_and(|t| t.trim() == "1");
        parse(&read("address")?).filter(|_| ethernet).map(text)
    };
    let mut found: Vec<String> = real.filter_map(mac).collect();
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for good in ["02:00:00:00:00:aB", "02-00-00-00-00-AB", " 0200000000ab "] {
            assert_eq!(parse(good).map(text).as_deref(), Some("02:00:00:00:00:ab"), "{good}");
        }
        for bad in [
            "",
            "02:00:00:00:00",
            "02:00:00:00:00:0g",
            "ff:ff:ff:ff:ff:ff",
            "00:00:00:00:00:00",
            "02:0000000001",
            "ž200000000",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_list_survives() {
        let dir = tempfile::tempdir().unwrap();
        let m = Machines::load(dir.path()).unwrap();
        m.add("Server", "02:00:00:00:00:01").unwrap();
        m.add("Better name", "02-00-00-00-00-01").unwrap();
        assert!(m.add("", "02:00:00:00:00:02").is_err() && m.add("x", "nonsense").is_err());
        let list = Machines::load(dir.path()).unwrap().list().machines;
        assert_eq!((list.len(), list[0].name.as_str()), (1, "Better name"));
        assert!(m.remove("none").is_err());
        m.remove(&list[0].id).unwrap();
        assert!(m.find(&list[0].id).is_err());
    }

    #[tokio::test]
    async fn the_packet_arrives() {
        let there = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mac = [2, 0, 0, 0, 0, 1];
        broadcast(Ipv4Addr::LOCALHOST, there.local_addr().unwrap(), &packet(mac)).await.unwrap();
        let mut got = [0; 200];
        let (n, _) = there.recv_from(&mut got).await.unwrap();
        assert_eq!(n, 102);
        assert!(got[..6] == [0xff; 6] && got[6..102].chunks(6).all(|c| c == mac));
        // Nothing leaves where the agent does not listen.
        assert!(send("02:00:00:00:00:01", &[]).await.is_err());
        assert!(send("02:00:00:00:00:01", &[Ipv4Addr::LOCALHOST.into()]).await.is_err());
    }
}
