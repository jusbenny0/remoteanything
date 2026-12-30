//! Limits connections that have not authenticated yet, so that nobody on the
//! network can keep paired phones out by opening many of them.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use crate::net;

/// Connections in the handshake from one address (one /64 for IPv6).
/// A browser opens several to load the client.
pub const PER_ADDRESS: usize = 16;
/// Connections in the handshake from everybody.
pub const STRANGERS: usize = 48;
/// More places, only for addresses where a paired device was seen.
pub const RESERVED: usize = 16;
const REMEMBERED: usize = 64;

#[derive(Default)]
struct State {
    open: HashMap<IpAddr, usize>,
    total: usize,
    known: VecDeque<IpAddr>,
}

#[derive(Clone, Default)]
pub struct Admission(Arc<Mutex<State>>);

/// A place in the handshake, given back when dropped.
pub struct Ticket {
    state: Arc<Mutex<State>>,
    group: IpAddr,
}

fn group(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

impl Admission {
    pub fn enter(&self, ip: IpAddr) -> Result<Ticket, &'static str> {
        // A port forwarded by a router still shows the public sender.
        if !net::is_private(ip) {
            return Err("not a private address");
        }
        let group = group(ip);
        let mut s = self.0.lock().unwrap();
        if s.open.get(&group).is_some_and(|n| *n >= PER_ADDRESS) {
            return Err("too many connections from this address");
        }
        let places = STRANGERS + if s.known.contains(&ip) { RESERVED } else { 0 };
        if s.total >= places {
            return Err("too many connections");
        }
        s.total += 1;
        *s.open.entry(group).or_default() += 1;
        Ok(Ticket { state: self.0.clone(), group })
    }

    /// A paired device authenticated from here.
    pub fn remember(&self, ip: IpAddr) {
        let mut s = self.0.lock().unwrap();
        s.known.retain(|k| *k != ip);
        s.known.push_back(ip);
        if s.known.len() > REMEMBERED {
            s.known.pop_front();
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut s = self.state.lock().unwrap();
        s.total -= 1;
        if let Some(n) = s.open.get_mut(&self.group) {
            *n -= 1;
            if *n == 0 {
                s.open.remove(&self.group);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_addresses_are_refused() {
        let a = Admission::default();
        assert!(a.enter("203.0.113.9".parse().unwrap()).is_err());
        assert!(a.enter("2001:db8::9".parse().unwrap()).is_err());
        assert!(a.enter("192.168.1.9".parse().unwrap()).is_ok());
    }

    #[test]
    fn an_ipv6_network_counts_as_one_address() {
        let a = Admission::default();
        let enter = |i: usize| a.enter(format!("fd00::{i:x}").parse().unwrap());
        let held: Vec<_> = (1..=PER_ADDRESS).map(|i| enter(i).ok().unwrap()).collect();
        assert!(enter(99).is_err());
        drop(held);
        assert!(enter(99).is_ok(), "places are given back");
    }
}
