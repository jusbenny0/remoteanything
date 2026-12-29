//! Slows down guessing: too many failures from one address block it for a while.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_FAILURES: usize = 5;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Limiter {
    failures: Mutex<HashMap<IpAddr, Vec<Instant>>>,
}

impl Limiter {
    pub fn blocked(&self, ip: IpAddr) -> bool {
        self.blocked_at(ip, Instant::now())
    }

    pub fn failure(&self, ip: IpAddr) {
        self.failure_at(ip, Instant::now());
    }

    fn blocked_at(&self, ip: IpAddr, now: Instant) -> bool {
        let map = self.failures.lock().unwrap();
        map.get(&ip)
            .is_some_and(|v| v.iter().filter(|t| now.duration_since(**t) < WINDOW).count() >= MAX_FAILURES)
    }

    fn failure_at(&self, ip: IpAddr, now: Instant) {
        let mut map = self.failures.lock().unwrap();
        map.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < WINDOW);
            !v.is_empty()
        });
        map.entry(ip).or_default().push(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_five_failures_for_a_minute() {
        let (l, now) = (Limiter::default(), Instant::now());
        let (a, b): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        for _ in 0..MAX_FAILURES {
            assert!(!l.blocked_at(a, now));
            l.failure_at(a, now);
        }
        assert!(l.blocked_at(a, now + Duration::from_secs(59)));
        assert!(!l.blocked_at(b, now));
        assert!(!l.blocked_at(a, now + WINDOW));
    }
}
