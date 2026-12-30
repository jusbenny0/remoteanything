//! Network interfaces.

use std::net::SocketAddr;

use tokio::net::{TcpListener, TcpSocket};

/// Whether an address can be reached only through its own interface.
pub const IS_STRICT: bool = true;

pub fn belongs_to_tailscale(interface: &str) -> bool {
    interface.eq_ignore_ascii_case("tailscale")
}

/// A real network card.
pub fn is_physical(_name: &str) -> bool {
    false
}

/// The number of an interface.
pub fn number(_name: &str) -> Option<u32> {
    None
}

/// Why no address besides loopback works, if the system is the reason.
pub fn kernel_problem() -> Option<String> {
    None
}

/// Listens on `address`, which belongs to the interface `name`.
pub fn bind(_name: &str, address: SocketAddr) -> std::io::Result<TcpListener> {
    let socket = if address.is_ipv6() { TcpSocket::new_v6() } else { TcpSocket::new_v4() }?;
    socket.bind(address)?;
    socket.listen(1024)
}

/// Hardware addresses of the real network cards.
pub fn cards() -> Vec<String> {
    Vec::new()
}
