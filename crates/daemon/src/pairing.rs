//! The pairing window: opened by a person at the computer, answered there too.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use remoteanything_protocol::local::PairingAsk;
use tokio::sync::{Notify, oneshot};

use crate::files;

pub const WINDOW: Duration = Duration::from_secs(120);
const ATTEMPTS: u32 = 3;

struct Window {
    secret: [u8; 16],
    expires: Instant,
    attempts_left: u32,
    /// Token of the connection being served.
    claimed: Option<u64>,
    ask: Option<(PairingAsk, oneshot::Sender<bool>)>,
}

#[derive(Default)]
struct State {
    window: Option<Window>,
    next_token: u64,
}

impl State {
    fn window(&mut self) -> Option<&mut Window> {
        if self.window.as_ref().is_some_and(|w| Instant::now() >= w.expires) {
            self.window = None;
        }
        self.window.as_mut()
    }
}

#[derive(Default)]
pub struct Pairing {
    state: Mutex<State>,
    changed: Notify,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Closed,
    Busy,
}

impl Pairing {
    /// Opens a new window and returns the secret for the QR code.
    pub fn open(&self) -> [u8; 16] {
        let secret = files::random();
        self.state.lock().unwrap().window = Some(Window {
            secret,
            expires: Instant::now() + WINDOW,
            attempts_left: ATTEMPTS,
            claimed: None,
            ask: None,
        });
        self.changed.notify_waiters();
        secret
    }

    pub fn close(&self) {
        self.state.lock().unwrap().window = None;
        self.changed.notify_waiters();
    }

    /// Reserves the window for one connection and uses up one attempt.
    pub fn claim(self: &Arc<Self>) -> Result<Claim, Refusal> {
        let mut state = self.state.lock().unwrap();
        state.next_token += 1;
        let token = state.next_token;
        let window = state.window().ok_or(Refusal::Closed)?;
        if window.claimed.is_some() {
            return Err(Refusal::Busy);
        }
        window.attempts_left -= 1;
        window.claimed = Some(token);
        Ok(Claim { pairing: self.clone(), token, secret: window.secret })
    }

    /// Next device that asks, or `None` once the window is closed.
    pub async fn wait_for_ask(&self) -> Option<PairingAsk> {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let expires = {
                let mut state = self.state.lock().unwrap();
                let window = state.window()?;
                if let Some((ask, _)) = &window.ask {
                    return Some(ask.clone());
                }
                window.expires
            };
            let _ = tokio::time::timeout_at(expires.into(), changed).await;
        }
    }

    /// Answers the device that is asking. Accepting closes the window.
    pub fn decide(&self, device_id: &str, accept: bool) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(window) = state.window() else { return false };
        match window.ask.take_if(|(ask, _)| ask.device_id == device_id) {
            None => false,
            Some((_, answer)) => {
                let delivered = answer.send(accept).is_ok();
                if accept {
                    state.window = None;
                    self.changed.notify_waiters();
                }
                delivered
            }
        }
    }
}

/// One connection's turn. Dropping it frees the window for the next attempt.
pub struct Claim {
    pairing: Arc<Pairing>,
    token: u64,
    pub secret: [u8; 16],
}

impl Claim {
    /// Shows the request at the computer and waits for the answer.
    pub async fn ask(&self, ask: PairingAsk) -> bool {
        let (tx, rx) = oneshot::channel();
        let expires = {
            let mut state = self.pairing.state.lock().unwrap();
            match state.window() {
                Some(w) if w.claimed == Some(self.token) => {
                    w.ask = Some((ask, tx));
                    w.expires
                }
                _ => return false,
            }
        };
        self.pairing.changed.notify_waiters();
        matches!(tokio::time::timeout_at(expires.into(), rx).await, Ok(Ok(true)))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut state = self.pairing.state.lock().unwrap();
        if let Some(w) = &mut state.window
            && w.claimed == Some(self.token)
        {
            w.claimed = None;
            w.ask = None;
            if w.attempts_left == 0 {
                state.window = None;
            }
        }
        drop(state);
        self.pairing.changed.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoteanything_protocol::message::PairMethod;

    fn ask() -> PairingAsk {
        PairingAsk {
            device_id: "d".into(),
            device_name: "Phone".into(),
            method: PairMethod::Pin,
            code: "123456".into(),
            peer: "10.0.0.1".into(),
        }
    }

    #[tokio::test]
    async fn closed_unless_opened_and_only_one_at_a_time() {
        let p = Arc::new(Pairing::default());
        assert_eq!(p.claim().err(), Some(Refusal::Closed));
        assert_eq!(p.wait_for_ask().await, None);
        p.open();
        let first = p.claim().unwrap();
        assert_eq!(p.claim().err(), Some(Refusal::Busy));
        drop(first);
        assert!(p.claim().is_ok());
    }

    #[tokio::test]
    async fn three_attempts_close_the_window() {
        let p = Arc::new(Pairing::default());
        p.open();
        for _ in 0..ATTEMPTS {
            drop(p.claim().unwrap());
        }
        assert_eq!(p.claim().err(), Some(Refusal::Closed));
    }

    #[tokio::test]
    async fn accepting_answers_the_device_and_closes() {
        let p = Arc::new(Pairing::default());
        p.open();
        let claim = p.claim().unwrap();
        let host = {
            let p = p.clone();
            tokio::spawn(async move {
                let ask = p.wait_for_ask().await.unwrap();
                assert!(!p.decide("someone else", true));
                p.decide(&ask.device_id, true)
            })
        };
        assert!(claim.ask(ask()).await);
        assert!(host.await.unwrap());
        assert_eq!(p.claim().err(), Some(Refusal::Closed));
    }

    #[tokio::test]
    async fn a_new_window_does_not_inherit_the_old_request() {
        let p = Arc::new(Pairing::default());
        p.open();
        let old = p.claim().unwrap();
        p.open();
        assert!(!old.ask(ask()).await);
        let fresh = p.claim().unwrap();
        drop(old);
        assert_eq!(p.claim().err(), Some(Refusal::Busy));
        drop(fresh);
    }
}
