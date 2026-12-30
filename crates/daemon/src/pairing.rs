//! The pairing window: opened by a person at the computer, answered there too.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use remoteanything_protocol::local::PairingAsk;
use remoteanything_protocol::message::PairMethod;
use tokio::sync::{Notify, oneshot};

use crate::files;

pub const WINDOW: Duration = Duration::from_secs(120);
/// For the code only: nobody can guess the secret in the QR code.
const ATTEMPTS: u32 = 3;

struct Ask {
    shown: PairingAsk,
    /// What the person has to type, for pairing by code.
    code: String,
    /// Whether it also gets the sensitive permissions, or `None` for a refusal.
    answer: oneshot::Sender<Option<bool>>,
}

struct Window {
    method: PairMethod,
    secret: [u8; 16],
    expires: Instant,
    attempts_left: u32,
    /// Token of the connection being served.
    claimed: Option<u64>,
    ask: Option<Ask>,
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
    /// The window was opened for the other method.
    WrongMethod,
    Busy,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Accepted,
    Refused,
    WrongCode,
    /// The device is not waiting any more.
    Gone,
}

impl Pairing {
    /// Opens a new window for one method and returns the secret for the QR code.
    pub fn open(&self, method: PairMethod) -> [u8; 16] {
        let secret = files::random();
        self.state.lock().unwrap().window = Some(Window {
            method,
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

    /// The secret of the open window, if it accepts this method.
    pub fn secret(&self, method: PairMethod) -> Result<[u8; 16], Refusal> {
        match self.state.lock().unwrap().window() {
            None => Err(Refusal::Closed),
            Some(w) if w.method != method => Err(Refusal::WrongMethod),
            Some(w) => Ok(w.secret),
        }
    }

    /// Reserves the window for one connection. `secret` tells which window the
    /// connection has dealt with so far. Pairing by code uses up one attempt.
    pub fn claim(self: &Arc<Self>, secret: &[u8; 16]) -> Result<Claim, Refusal> {
        let mut state = self.state.lock().unwrap();
        state.next_token += 1;
        let token = state.next_token;
        let window = state.window().filter(|w| w.secret == *secret).ok_or(Refusal::Closed)?;
        if window.claimed.is_some() {
            return Err(Refusal::Busy);
        }
        if window.method == PairMethod::Pin {
            window.attempts_left -= 1;
        }
        window.claimed = Some(token);
        Ok(Claim { pairing: self.clone(), token })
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
                if let Some(ask) = &window.ask {
                    return Some(ask.shown.clone());
                }
                window.expires
            };
            let _ = tokio::time::timeout_at(expires.into(), changed).await;
        }
    }

    /// Checks the typed code before anything else is asked. A wrong one refuses
    /// the device at once, a right one still needs `decide_with`.
    pub fn check(&self, device_id: &str, code: &str) -> Decision {
        let mut state = self.state.lock().unwrap();
        let right = state
            .window()
            .filter(|w| w.method == PairMethod::Pin)
            .and_then(|w| w.ask.as_ref().filter(|a| a.shown.device_id == device_id).map(|a| a.code == code));
        drop(state);
        match right {
            None => Decision::Gone,
            Some(true) => Decision::Accepted,
            Some(false) => match self.decide(device_id, false, "") {
                Decision::Refused => Decision::WrongCode,
                other => other,
            },
        }
    }

    /// Answers the device that is asking. When pairing by code, accepting
    /// takes the code typed by the person who read it from the device.
    pub fn decide(&self, device_id: &str, accept: bool, code: &str) -> Decision {
        self.decide_with(device_id, accept, code, false)
    }

    /// The same, and `sensitive` also allows files, the clipboard, the screen and the lights.
    pub fn decide_with(&self, device_id: &str, accept: bool, code: &str, sensitive: bool) -> Decision {
        let mut state = self.state.lock().unwrap();
        let Some(window) = state.window() else { return Decision::Gone };
        let by_code = window.method == PairMethod::Pin;
        let Some(ask) = window.ask.take_if(|a| a.shown.device_id == device_id) else { return Decision::Gone };
        let decision = match accept {
            false => Decision::Refused,
            true if by_code && code != ask.code => Decision::WrongCode,
            true => Decision::Accepted,
        };
        let accepted = decision == Decision::Accepted;
        if ask.answer.send(accepted.then_some(sensitive)).is_err() {
            return Decision::Gone;
        }
        if accepted {
            state.window = None;
            self.changed.notify_waiters();
        }
        decision
    }
}

/// One connection's turn. Dropping it frees the window for the next attempt.
pub struct Claim {
    pairing: Arc<Pairing>,
    token: u64,
}

impl Claim {
    /// Shows the request at the computer and waits for the answer: `None` if it
    /// is refused, else whether sensitive permissions are given too.
    pub async fn ask(&self, shown: PairingAsk, code: String) -> Option<bool> {
        let (answer, rx) = oneshot::channel();
        let expires = {
            let mut state = self.pairing.state.lock().unwrap();
            match state.window() {
                Some(w) if w.claimed == Some(self.token) => {
                    w.ask = Some(Ask { shown, code, answer });
                    w.expires
                }
                _ => return None,
            }
        };
        self.pairing.changed.notify_waiters();
        tokio::time::timeout_at(expires.into(), rx).await.ok()?.ok()?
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

    fn ask() -> PairingAsk {
        PairingAsk {
            device_id: "d".into(),
            device_name: "Phone".into(),
            method: PairMethod::Pin,
            code: None,
            peer: "10.0.0.1".into(),
        }
    }

    #[tokio::test]
    async fn closed_unless_opened_and_only_one_at_a_time() {
        let p = Arc::new(Pairing::default());
        assert_eq!(p.secret(PairMethod::Pin), Err(Refusal::Closed));
        assert_eq!(p.wait_for_ask().await, None);
        let s = p.open(PairMethod::Pin);
        assert_eq!(p.secret(PairMethod::Qr), Err(Refusal::WrongMethod));
        let first = p.claim(&s).unwrap();
        assert_eq!(p.claim(&s).err(), Some(Refusal::Busy));
        drop(first);
        assert!(p.claim(&s).is_ok());
    }

    #[tokio::test]
    async fn three_attempts_by_code_close_the_window() {
        let p = Arc::new(Pairing::default());
        let s = p.open(PairMethod::Pin);
        for _ in 0..ATTEMPTS {
            drop(p.claim(&s).unwrap());
        }
        assert_eq!(p.claim(&s).err(), Some(Refusal::Closed));
    }

    /// Opens a window, lets a device ask and answers it.
    async fn answer(method: PairMethod, accept: bool, code: &str) -> (Decision, bool, Arc<Pairing>) {
        let p = Arc::new(Pairing::default());
        let claim = p.claim(&p.open(method)).unwrap();
        let host = async {
            let ask = p.wait_for_ask().await.unwrap();
            assert_eq!(p.decide("someone else", true, code), Decision::Gone);
            p.decide(&ask.device_id, accept, code)
        };
        let (accepted, decision) = tokio::join!(claim.ask(ask(), "123456".into()), host);
        (decision, accepted.is_some(), p.clone())
    }

    #[tokio::test]
    async fn the_code_has_to_be_typed() {
        let (decision, accepted, p) = answer(PairMethod::Pin, true, "123456").await;
        assert_eq!((decision, accepted), (Decision::Accepted, true));
        assert_eq!(p.secret(PairMethod::Pin), Err(Refusal::Closed), "accepting closes the window");
        for wrong in ["", "123457"] {
            let (decision, accepted, _) = answer(PairMethod::Pin, true, wrong).await;
            assert_eq!((decision, accepted), (Decision::WrongCode, false));
        }
        let (decision, accepted, _) = answer(PairMethod::Pin, false, "123456").await;
        assert_eq!((decision, accepted), (Decision::Refused, false));
        assert!(answer(PairMethod::Qr, true, "").await.1);
    }

    #[tokio::test]
    async fn a_code_is_checked_before_more_questions() {
        for (code, expected) in [("123456", Decision::Accepted), ("1", Decision::WrongCode)] {
            let p = Arc::new(Pairing::default());
            let claim = p.claim(&p.open(PairMethod::Pin)).unwrap();
            let host = async {
                let ask = p.wait_for_ask().await.unwrap();
                assert_eq!(p.check(&ask.device_id, code), expected);
                p.decide_with(&ask.device_id, true, code, true)
            };
            let (answer, decision) = tokio::join!(claim.ask(ask(), "123456".into()), host);
            let right = expected == Decision::Accepted;
            assert_eq!(
                (answer, decision),
                if right { (Some(true), expected) } else { (None, Decision::Gone) }
            );
        }
    }

    #[tokio::test]
    async fn a_new_window_does_not_inherit_the_old_request() {
        let p = Arc::new(Pairing::default());
        let first = p.open(PairMethod::Pin);
        let old = p.claim(&first).unwrap();
        let second = p.open(PairMethod::Pin);
        assert!(old.ask(ask(), "1".into()).await.is_none());
        assert_eq!(p.claim(&first).err(), Some(Refusal::Closed));
        let fresh = p.claim(&second).unwrap();
        drop(old);
        assert_eq!(p.claim(&second).err(), Some(Refusal::Busy));
        drop(fresh);
    }
}
