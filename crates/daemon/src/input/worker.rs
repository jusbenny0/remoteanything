//! The thread that performs input. Connections take turns; a turn is one
//! request or one character of a text.

use std::collections::{BTreeMap, VecDeque};
use std::ops::Bound::{Excluded, Unbounded};
use std::sync::Arc;

use remoteanything_protocol::keys;
use remoteanything_protocol::message::{ErrorCode, Press};
use tokio_util::sync::CancellationToken;

use super::queue::{End, Queue, State};
use super::typing::{KEY_LEFTSHIFT, KEY_RIGHTALT, Letter};
use super::{Engine, Input};
use crate::error::Failure;

const KEY_CAPSLOCK: u16 = 58;
/// Shift, Ctrl, Alt, AltGr and Meta, on both sides.
const MODIFIERS: [u16; 8] = [KEY_LEFTSHIFT, 54, 29, 97, 56, KEY_RIGHTALT, 125, 126];

const HELD: &str = "another device holds Shift, Ctrl, Alt or Meta down";

pub type MakeEngine = Box<dyn FnMut() -> Result<Engine, String> + Send>;

/// A text in progress.
struct Typing {
    letters: VecDeque<Letter>,
    typed: usize,
}

/// What texts changed on the desktop, to be put back after the last one.
struct Borrowed {
    layout: usize,
    caps: bool,
}

pub struct Worker {
    queue: Arc<Queue>,
    make: MakeEngine,
    engine: Option<Engine>,
    /// Started texts by connection. Each is the first request of its connection.
    typing: BTreeMap<u64, Typing>,
    borrowed: Option<Borrowed>,
    /// Who had the last turn.
    last: u64,
}

enum Turn {
    /// The connection left; these are the keys it holds.
    Leave(u64, Vec<u16>),
    Start(u64, Input, CancellationToken),
    /// The next character of a started text.
    Continue(u64, CancellationToken),
}

impl Worker {
    pub fn new(queue: Arc<Queue>, make: MakeEngine) -> Worker {
        Worker { queue, make, engine: None, typing: BTreeMap::new(), borrowed: None, last: 0 }
    }

    pub fn work(mut self) {
        let _end = End(self.queue.clone());
        while let Some(turn) = self.next_turn() {
            match turn {
                Turn::Leave(owner, held) => {
                    match held.into_iter().try_for_each(|key| self.let_go(owner, key)) {
                        Ok(()) => drop(self.queue.lock().connections.remove(&owner)),
                        // Replacing the device below releases the rest.
                        Err(e) => tracing::error!("cannot release a key: {e}"),
                    }
                }
                Turn::Start(owner, input, gone) => {
                    self.last = owner;
                    let outcome = self.start(owner, input, &gone);
                    self.answer(owner, outcome);
                }
                Turn::Continue(owner, gone) => {
                    self.last = owner;
                    let outcome = self.type_letter(owner, &gone);
                    self.answer(owner, outcome);
                }
            }
            self.replace_broken_device();
        }
    }

    /// Waits for something to do. `None` is the end.
    fn next_turn(&mut self) -> Option<Turn> {
        let queue = self.queue.clone();
        let mut state = queue.lock();
        loop {
            if let Some((owner, c)) = state.connections.iter().find(|(_, c)| c.leaving) {
                return Some(Turn::Leave(*owner, c.held.keys().copied().collect()));
            }
            // Texts of connections that left.
            self.typing.retain(|owner, _| state.connections.contains_key(owner));
            if self.typing.is_empty() && self.borrowed.is_some() {
                drop(state);
                if let Err(e) = self.give_back() {
                    tracing::warn!("cannot restore the keyboard layout: {e}");
                }
                self.replace_broken_device();
                state = queue.lock();
                continue;
            }
            if let Some(turn) = self.choose(&state) {
                return Some(turn);
            }
            if state.closed {
                return None;
            }
            state = queue.wait(state);
        }
    }

    /// The next connection in turn. Two texts would get mixed up, so a text
    /// waits for one in progress, unless its connection holds something that
    /// must not stay down that long.
    fn choose(&self, state: &State) -> Option<Turn> {
        let after = state.connections.range((Excluded(self.last), Unbounded));
        after.chain(state.connections.range(..=self.last)).find_map(|(owner, c)| {
            let job = c.jobs.front()?;
            if self.typing.contains_key(owner) {
                return Some(Turn::Continue(*owner, job.gone.clone()));
            }
            let waits = matches!(job.input, Input::Text(_)) && !self.typing.is_empty() && c.held.is_empty();
            (!waits).then(|| Turn::Start(*owner, job.input.clone(), job.gone.clone()))
        })
    }

    /// `None` means that the request goes on at the next turn.
    fn answer(&mut self, owner: u64, outcome: Option<Result<(), Failure>>) {
        let Some(mut outcome) = outcome else { return };
        if self.typing.remove(&owner).is_some() && self.typing.is_empty() {
            outcome = outcome.and(self.give_back());
        }
        self.queue.finish(owner, outcome);
    }

    fn start(&mut self, owner: u64, input: Input, gone: &CancellationToken) -> Option<Result<(), Failure>> {
        if let Err(e) = still_there(gone) {
            return Some(Err(e));
        }
        if self.engine.is_none() {
            match (self.make)() {
                Ok(e) => self.engine = Some(e),
                Err(e) => return Some(Err(Failure::new(ErrorCode::Unavailable, e))),
            }
        }
        if let Input::Text(text) = input {
            return match self.start_text(owner, &text, gone) {
                Ok(()) => None,
                Err(e) => Some(Err(e)),
            };
        }
        Some(self.act(owner, input, gone))
    }

    /// Making the device and reading the layout take long enough for the
    /// connection to end, so that is checked right before the first event.
    fn act(&mut self, owner: u64, input: Input, gone: &CancellationToken) -> Result<(), Failure> {
        match (input.hold(), &input) {
            (Some((key, Press::Up)), _) => self.let_go(owner, key),
            (Some((key, Press::Down)), _) => self.press(owner, key, &input, gone),
            (_, Input::Combo(combo)) => {
                let names = keys::parse_combo(combo).map_err(Failure::bad_request)?;
                let (layout, codes) = self.engine()?.combo(&names)?;
                still_there(gone)?;
                let before = self.engine()?.active;
                self.engine()?.switch(layout)?;
                // Switching takes a while.
                let done = still_there(gone).and_then(|()| self.chord(&codes));
                let back = self.engine()?.switch(before);
                done.and(back)
            }
            (Some(_), _) => {
                let code = self.engine()?.code_of(&input)?;
                still_there(gone)?;
                self.chord(&[code])
            }
            (None, _) => {
                still_there(gone)?;
                self.engine()?.movement(&input)
            }
        }
    }

    fn engine(&mut self) -> Result<&mut Engine, Failure> {
        self.engine.as_mut().ok_or_else(Failure::device)
    }

    /// The physical key is decided here, once, and written down before it is
    /// pressed. Everything later refers to that.
    fn press(
        &mut self,
        owner: u64,
        key: u16,
        input: &Input,
        gone: &CancellationToken,
    ) -> Result<(), Failure> {
        let code = self.engine()?.code_of(input)?;
        still_there(gone)?;
        let mut state = self.queue.lock();
        let connection = state.connections.get_mut(&owner).filter(|c| !c.leaving);
        let connection = connection.ok_or_else(Failure::disconnected)?;
        if connection.held.contains_key(&key) {
            return Ok(());
        }
        connection.held.insert(key, code);
        let shared = state.is_shared(owner, key, code);
        drop(state);
        if shared { Ok(()) } else { self.engine()?.key(code, true) }
    }

    /// There is one device for everybody, so a key goes up with its last holder.
    fn let_go(&mut self, owner: u64, key: u16) -> Result<(), Failure> {
        let state = self.queue.lock();
        let Some(code) = state.connections.get(&owner).and_then(|c| c.held.get(&key)).copied() else {
            return Ok(());
        };
        let shared = state.is_shared(owner, key, code);
        drop(state);
        if !shared {
            self.engine()?.key(code, false)?;
        }
        if let Some(c) = self.queue.lock().connections.get_mut(&owner) {
            c.held.remove(&key);
        }
        Ok(())
    }

    /// Presses keys in order and releases them in reverse. What somebody holds
    /// is down already and stays down; the last key has to be free.
    fn chord(&mut self, codes: &[u16]) -> Result<(), Failure> {
        let held = self.queue.lock().codes(|_| true);
        if codes.last().is_some_and(|c| held.contains(c)) {
            return Err(Failure::failed("the key is already held down"));
        }
        let free: Vec<u16> = codes.iter().copied().filter(|c| !held.contains(c)).collect();
        self.engine()?.tap(&free)
    }

    fn start_text(&mut self, owner: u64, text: &str, gone: &CancellationToken) -> Result<(), Failure> {
        let engine = self.engine()?;
        let (letters, current) = engine.plan(text)?;
        let caps = engine.layouts.caps_lock();
        still_there(gone)?;
        if self.borrowed.is_none() {
            if caps {
                self.chord(&[KEY_CAPSLOCK])?;
            }
            self.borrowed = Some(Borrowed { layout: current, caps });
        }
        self.typing.insert(owner, Typing { letters: letters.into(), typed: 0 });
        Ok(())
    }

    fn type_letter(&mut self, owner: u64, gone: &CancellationToken) -> Option<Result<(), Failure>> {
        if let Err(e) = still_there(gone) {
            return Some(Err(e));
        }
        let typing = self.typing.get_mut(&owner)?;
        let Some(letter) = typing.letters.pop_front() else { return Some(Ok(())) };
        let typed = typing.typed;
        typing.typed += 1;
        let result = self.letter(owner, &letter, gone);
        let explain =
            |e: Failure| Failure::new(e.code, format!("only the first {typed} characters were typed: {e}"));
        result.err().map(|e| Err(explain(e)))
    }

    fn letter(&mut self, owner: u64, letter: &Letter, gone: &CancellationToken) -> Result<(), Failure> {
        // Modifiers of others would turn it into something else, perhaps into
        // a shortcut. Its own ones may be intended.
        let others = self.queue.lock().codes(|o| o != owner);
        self.engine()?.switch(letter.layout)?;
        // Switching takes a while. A started character is always finished.
        still_there(gone)?;
        if let Some(c) = letter.direct {
            if MODIFIERS.iter().any(|m| others.contains(m)) {
                return Err(Failure::failed(HELD));
            }
            return self.engine()?.write(c);
        }
        for stroke in &letter.strokes {
            let wanted = |code| match code {
                KEY_LEFTSHIFT | 54 => stroke.shift,
                KEY_RIGHTALT => stroke.altgr,
                _ => false,
            };
            if MODIFIERS.iter().any(|m| others.contains(m) && !wanted(*m)) {
                return Err(Failure::failed(HELD));
            }
            let modifiers = [(stroke.shift, KEY_LEFTSHIFT), (stroke.altgr, KEY_RIGHTALT)];
            let mut codes: Vec<u16> = modifiers.into_iter().filter(|m| m.0).map(|m| m.1).collect();
            codes.push(stroke.key);
            self.chord(&codes)?;
        }
        Ok(())
    }

    /// Restores the layout and Caps Lock.
    fn give_back(&mut self) -> Result<(), Failure> {
        let Some(borrowed) = self.borrowed.take() else { return Ok(()) };
        let result = self.engine()?.switch(borrowed.layout);
        if borrowed.caps { result.and(self.chord(&[KEY_CAPSLOCK])) } else { result }
    }

    /// Closing the device releases all its keys, so nobody holds anything any
    /// more. Texts end, because nobody knows how far they really got.
    fn replace_broken_device(&mut self) {
        if !self.engine.as_ref().is_some_and(|e| e.broken) {
            return;
        }
        for owner in std::mem::take(&mut self.typing).into_keys() {
            self.queue.finish(owner, Err(Failure::device()));
        }
        let _ = self.give_back();
        self.engine = None;
        self.queue.lock().connections.retain(|_, c| {
            c.held.clear();
            !c.jobs.is_empty()
        });
    }
}

fn still_there(gone: &CancellationToken) -> Result<(), Failure> {
    if gone.is_cancelled() { Err(Failure::disconnected()) } else { Ok(()) }
}
