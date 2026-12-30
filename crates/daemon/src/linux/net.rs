//! Network interfaces as the kernel shows them.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use tokio::net::{TcpListener, TcpSocket};

/// Whether an address can be reached only through its own interface.
pub const IS_STRICT: bool = false;

pub fn belongs_to_tailscale(interface: &str) -> bool {
    interface.starts_with("tailscale")
}

/// A real network card, or a bridge or bond containing one. Containers and
/// virtual machines have neither.
pub fn is_physical(name: &str) -> bool {
    let dir = Path::new("/sys/class/net").join(name);
    let lower = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    dir.join("device").exists()
        || lower
            .filter(|e| e.file_name().to_string_lossy().starts_with("lower_"))
            .any(|e| e.path().join("device").exists())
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

/// Hardware addresses of the real network cards.
pub fn cards() -> Vec<String> {
    let cards = std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.path());
    let mac = |card: PathBuf| {
        let read = |file: &str| std::fs::read_to_string(card.join(file)).ok();
        let ethernet = read("type").is_some_and(|t| t.trim() == "1");
        read("address").filter(|_| ethernet)
    };
    cards.filter(|p| p.join("device").exists()).filter_map(mac).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_door_opens_without_the_administrator() {
        assert_eq!(kernel_problem(), None);
        assert!(number("lo").is_some() && number("surely-not-there").is_none());
        let listener = bind("lo", "127.0.0.1:0".parse().unwrap()).unwrap();
        assert!(tokio::net::TcpStream::connect(listener.local_addr().unwrap()).await.is_ok());
    }
}
