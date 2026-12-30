//! Network interfaces. People know them by names such as `Wi-Fi`.

use std::net::SocketAddr;
use std::os::windows::io::AsRawSocket;

use tokio::net::{TcpListener, TcpSocket};
use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceAliasToLuid, ConvertInterfaceGuidToLuid, ConvertInterfaceLuidToAlias,
    ConvertInterfaceLuidToIndex, FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows::Win32::Networking::WinSock::{SO_EXCLUSIVEADDRUSE, SOCKET, SOL_SOCKET, setsockopt};
use windows::core::{GUID, HSTRING};

/// Whether an address can be reached only through its own interface. Windows
/// has been like that since Vista, unless an administrator changes it.
pub const IS_STRICT: bool = true;

/// Bits of `InterfaceAndOperStatusFlags`.
const HARDWARE: u8 = 1;
const FILTER: u8 = 2;
/// Cables and Wi-Fi.
const KINDS: [u32; 2] = [6, 71];

pub fn belongs_to_tailscale(interface: &str) -> bool {
    interface.eq_ignore_ascii_case("tailscale")
}

/// The rows of the real network cards.
fn hardware<T>(read: impl Fn(&MIB_IF_ROW2) -> T) -> Vec<T> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table) != NO_ERROR {
            return Vec::new();
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let is_real = |row: &&MIB_IF_ROW2| {
            row.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER) == HARDWARE
                && KINDS.contains(&row.Type)
        };
        let found = rows.iter().filter(is_real).map(read).collect();
        FreeMibTable(table.cast());
        found
    }
}

pub fn is_physical(name: &str) -> bool {
    let alias = |row: &MIB_IF_ROW2| String::from_utf16_lossy(until_zero(&row.Alias));
    hardware(alias).iter().any(|alias| alias == name)
}

fn until_zero(text: &[u16]) -> &[u16] {
    &text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())]
}

/// The number of an interface.
pub fn number(name: &str) -> Option<u32> {
    let (mut luid, mut index) = (NET_LUID_LH::default(), 0);
    unsafe {
        let found = ConvertInterfaceAliasToLuid(&HSTRING::from(name), &mut luid) == NO_ERROR
            && ConvertInterfaceLuidToIndex(&luid, &mut index) == NO_ERROR;
        found.then_some(index)
    }
}

/// The name of a network card that another part of the system calls by a GUID.
pub fn name_of(card: &GUID) -> Option<String> {
    let mut luid = NET_LUID_LH::default();
    let mut alias = [0; 257];
    unsafe {
        let found = ConvertInterfaceGuidToLuid(card, &mut luid) == NO_ERROR
            && ConvertInterfaceLuidToAlias(&luid, &mut alias) == NO_ERROR;
        found.then(|| String::from_utf16_lossy(until_zero(&alias)))
    }
}

/// Why no address besides loopback works, if the system is the reason.
pub fn kernel_problem() -> Option<String> {
    None
}

/// Listens on `address`, which belongs to the interface `name`.
pub fn bind(_name: &str, address: SocketAddr) -> std::io::Result<TcpListener> {
    let socket = if address.is_ipv6() { TcpSocket::new_v6() } else { TcpSocket::new_v4() }?;
    // Without this, another program could take the port over at any time.
    let yes = 1i32.to_ne_bytes();
    let raw = SOCKET(socket.as_raw_socket() as usize);
    if unsafe { setsockopt(raw, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, Some(&yes)) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    socket.bind(address)?;
    socket.listen(1024)
}

/// Hardware addresses of the real network cards.
pub fn cards() -> Vec<String> {
    let address = |row: &MIB_IF_ROW2| {
        let bytes = &row.PhysicalAddress[..(row.PhysicalAddressLength as usize).min(32)];
        bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")
    };
    hardware(address).into_iter().filter(|a| !a.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn nobody_else_gets_the_port() {
        let all = if_addrs::get_if_addrs().unwrap();
        let loopback = all.iter().find(|i| i.ip().is_loopback()).unwrap();
        assert!(number(&loopback.name).is_some(), "{}", loopback.name);
        assert!(number("surely-not-there").is_none() && !is_physical(&loopback.name));
        let listener = bind(&loopback.name, "127.0.0.1:0".parse().unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        assert!(tokio::net::TcpStream::connect(address).await.is_ok());
        let thief = TcpSocket::new_v4().unwrap();
        thief.set_reuseaddr(true).unwrap();
        assert!(thief.bind(address).is_err());
    }
}
