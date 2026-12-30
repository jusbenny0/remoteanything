//! Whether a connection from this computer comes from a program of the same
//! person. Every account can connect to loopback, and on Linux every account can
//! also read the command line of the browser, with the secret in the address.

use std::net::SocketAddr;

/// Asks the kernel who opened the other end, before anything is read from it.
#[cfg(target_os = "linux")]
pub fn is_mine(peer: SocketAddr, own: SocketAddr) -> bool {
    let me = rustix::process::getuid().as_raw();
    std::fs::read_to_string("/proc/net/tcp").is_ok_and(|table| uid(&table, peer, own) == Some(me))
}

/// Other accounts cannot read the command line there, so the secret is enough.
#[cfg(not(target_os = "linux"))]
pub fn is_mine(_peer: SocketAddr, _own: SocketAddr) -> bool {
    true
}

/// The account of the socket whose own end is `local`.
#[cfg(any(target_os = "linux", test))]
fn uid(table: &str, local: SocketAddr, remote: SocketAddr) -> Option<u32> {
    let written = |address: SocketAddr| match address {
        SocketAddr::V4(a) => Some(format!("{:08X}:{:04X}", u32::from_ne_bytes(a.ip().octets()), a.port())),
        SocketAddr::V6(_) => None,
    };
    let (local, remote) = (written(local)?, written(remote)?);
    table.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace().skip(1);
        let ends = fields.next()? == local && fields.next()? == remote;
        // state, queues, timer, retransmits, uid
        ends.then(|| fields.nth(4)?.parse().ok()).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_endian = "little")]
    fn finds_the_account_of_the_other_end() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
            \x20  0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1 1 0\n\
            \x20  1: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 2 1 0\n\
            \x20  2: 0100007F:C350 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1001        0 3 1 0\n";
        let (own, peer) = ("127.0.0.1:8080".parse().unwrap(), "127.0.0.1:50000".parse().unwrap());
        assert_eq!(uid(table, peer, own), Some(1001));
        assert_eq!(uid(table, own, peer), Some(1000));
        assert_eq!(uid(table, "127.0.0.1:50001".parse().unwrap(), own), None);
    }

    #[tokio::test]
    #[cfg(target_os = "linux")]
    async fn an_own_connection_is_mine() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let own = listener.local_addr().unwrap();
        let _client = tokio::net::TcpStream::connect(own).await.unwrap();
        let (_stream, peer) = listener.accept().await.unwrap();
        assert!(is_mine(peer, own));
        assert!(!is_mine("127.0.0.1:1".parse().unwrap(), own));
    }
}
