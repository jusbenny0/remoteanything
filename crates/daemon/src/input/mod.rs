//! Mouse and keyboard. One thread owns the virtual device, so input from all
//! connections is performed in the order it arrived.

pub mod layouts;
mod queue;
pub mod typing;
pub mod uinput;

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::time::Duration;

use remoteanything_protocol::keys;
use remoteanything_protocol::message::{Button, ErrorCode, Press, Request};
use tokio_util::sync::CancellationToken;

use crate::error::Failure;
use layouts::Layouts;
pub use queue::InputHandle;
use typing::{Keyboard, LayoutName, Stroke};

const KEY_LEFTSHIFT: u16 = 42;
const KEY_CAPSLOCK: u16 = 58;
const KEY_RIGHTALT: u16 = 100;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_HWHEEL: u16 = 6;
const REL_WHEEL: u16 = 8;
const REL_WHEEL_HI_RES: u16 = 11;
const REL_HWHEEL_HI_RES: u16 = 12;
/// High resolution wheel units in one notch.
const NOTCH: f64 = 120.0;
/// Largest single pointer step, far beyond any screen.
const MAX_STEP: f64 = 10_000.0;
const MAX_SCROLL: f64 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Key(u16, bool),
    Rel(u16, i32),
}

/// Something that performs input events; one call is one simultaneous frame.
pub trait Sink: Send {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Move { dx: f64, dy: f64 },
    Button(Button, Press),
    Scroll { dx: f64, dy: f64 },
    Combo(String),
    Key(String, Press),
    Text(String),
}

/// Pauses that give the desktop time to follow.
#[derive(Clone, Copy)]
pub struct Pace {
    /// After each key press and release.
    pub key: Duration,
    /// Around a layout change, which travels a different way than key events.
    pub layout: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Pace { key: Duration::from_millis(3), layout: Duration::from_millis(60) }
    }
}

pub struct Engine {
    sink: Box<dyn Sink>,
    layouts: Box<dyn Layouts>,
    pace: Pace,
    keyboards: Vec<Keyboard>,
    /// Layouts `keyboards` were compiled for.
    names: Vec<LayoutName>,
    /// Parts of pixels and wheel units not sent yet: x, y, wheel x, wheel y.
    rest: [f64; 4],
    /// High resolution units not yet reported as whole notches: x, y.
    notches: [i32; 2],
    /// Keys and buttons each connection holds down.
    /// The name finds a key again if the layout has changed meanwhile.
    held: HashMap<u64, BTreeMap<u16, String>>,
    /// The device refused an event, so nobody knows what is down.
    broken: bool,
}

impl Engine {
    pub fn new(sink: Box<dyn Sink>, layouts: Box<dyn Layouts>, pace: Pace) -> Engine {
        Engine {
            sink,
            layouts,
            pace,
            keyboards: Vec::new(),
            names: Vec::new(),
            rest: [0.0; 4],
            notches: [0; 2],
            held: HashMap::new(),
            broken: false,
        }
    }

    /// Does nothing any more, or stops between two keys, once `gone` is cancelled.
    pub fn perform(&mut self, owner: u64, input: Input, gone: &CancellationToken) -> Result<(), Failure> {
        self.perform_with(owner, input, gone, &mut |_| {})
    }

    /// The same, but calls `between` whenever a text can be interrupted.
    fn perform_with(
        &mut self,
        owner: u64,
        input: Input,
        gone: &CancellationToken,
        between: &mut dyn FnMut(&mut Engine),
    ) -> Result<(), Failure> {
        if gone.is_cancelled() {
            return Err(Failure::disconnected());
        }
        match input {
            Input::Move { dx, dy } => {
                let (x, y) = (self.whole(0, dx, MAX_STEP)?, self.whole(1, dy, MAX_STEP)?);
                self.relative(&[(REL_X, x), (REL_Y, y)])
            }
            Input::Scroll { dx, dy } => {
                let x = self.whole(2, dx * NOTCH, MAX_SCROLL * NOTCH)?;
                // The kernel counts scrolling up as positive.
                let y = self.whole(3, -dy * NOTCH, MAX_SCROLL * NOTCH)?;
                let mut events = vec![(REL_HWHEEL_HI_RES, x), (REL_WHEEL_HI_RES, y)];
                for (i, axis, units) in [(0, REL_HWHEEL, x), (1, REL_WHEEL, y)] {
                    self.notches[i] += units;
                    events.push((axis, self.notches[i] / NOTCH as i32));
                    self.notches[i] %= NOTCH as i32;
                }
                self.relative(&events)
            }
            Input::Button(button, press) => self.press(owner, button_code(button), press),
            Input::Key(name, press) => {
                let name = name.to_lowercase();
                let held = self.held.get(&owner).into_iter().flatten().find(|(_, n)| **n == name);
                let code = match held {
                    Some((code, _)) if press == Press::Up => *code,
                    _ => self.code(&name)?,
                };
                self.press(owner, code, press)?;
                if press == Press::Down {
                    self.held.entry(owner).or_default().insert(code, name);
                }
                Ok(())
            }
            Input::Combo(combo) => {
                let names = keys::parse_combo(&combo).map_err(Failure::bad_request)?;
                let codes = names.iter().map(|n| self.code(n)).collect::<Result<Vec<_>, _>>()?;
                self.chord(&codes)
            }
            Input::Text(text) => self.type_text(&text, gone, between),
        }
    }

    /// Releases everything a connection still holds.
    pub fn release(&mut self, owner: u64) {
        for code in self.held.get(&owner).cloned().unwrap_or_default().into_keys() {
            if let Err(e) = self.let_go(owner, code) {
                tracing::error!("cannot release key {code}: {e}");
            }
        }
        self.held.remove(&owner);
    }

    /// Whether the device has to be replaced. Closing it releases all keys.
    fn is_broken(&self) -> bool {
        self.broken
    }

    fn emit(&mut self, frame: &[Event]) -> Result<(), Failure> {
        let result = self.sink.emit(frame);
        self.broken |= result.is_err();
        Ok(result?)
    }

    /// There is one device for everybody, so a key goes up with its last holder.
    fn let_go(&mut self, owner: u64, code: u16) -> Result<(), Failure> {
        if !self.held.iter().any(|(o, codes)| *o != owner && codes.contains_key(&code)) {
            self.emit(&[Event::Key(code, false)])?;
        }
        if let Some(codes) = self.held.get_mut(&owner) {
            codes.remove(&code);
        }
        Ok(())
    }

    /// Adds to a running rest and returns the whole part that is due.
    fn whole(&mut self, axis: usize, amount: f64, limit: f64) -> Result<i32, Failure> {
        if !amount.is_finite() || amount.abs() > limit {
            return Err(Failure::bad_request("movement is out of range"));
        }
        let sum = self.rest[axis] + amount;
        self.rest[axis] = sum.fract();
        Ok(sum.trunc() as i32)
    }

    fn relative(&mut self, axes: &[(u16, i32)]) -> Result<(), Failure> {
        let frame: Vec<Event> =
            axes.iter().filter(|(_, v)| *v != 0).map(|(a, v)| Event::Rel(*a, *v)).collect();
        if frame.is_empty() { Ok(()) } else { self.emit(&frame) }
    }

    fn key(&mut self, code: u16, down: bool) -> Result<(), Failure> {
        self.emit(&[Event::Key(code, down)])?;
        std::thread::sleep(self.pace.key);
        Ok(())
    }

    fn press(&mut self, owner: u64, code: u16, press: Press) -> Result<(), Failure> {
        match press {
            Press::Click => self.chord(&[code]),
            Press::Down => {
                self.held.entry(owner).or_default().insert(code, String::new());
                self.key(code, true)
            }
            Press::Up => {
                self.let_go(owner, code)?;
                std::thread::sleep(self.pace.key);
                Ok(())
            }
        }
    }

    /// Presses keys in order and releases them in reverse, also after an error.
    /// Keys that somebody holds are down already and stay down.
    fn chord(&mut self, codes: &[u16]) -> Result<(), Failure> {
        let is_held = |code: &u16| self.held.values().any(|h| h.contains_key(code));
        let codes: Vec<u16> = codes.iter().copied().filter(|c| !is_held(c)).collect();
        let mut result = Ok(());
        let mut pressed = 0;
        for code in &codes {
            pressed += 1;
            result = self.key(*code, true);
            if result.is_err() {
                break;
            }
        }
        for code in codes[..pressed].iter().rev() {
            result = result.and(self.key(*code, false));
        }
        result
    }

    /// Key code of a name; letters follow the active layout.
    fn code(&mut self, name: &str) -> Result<u16, Failure> {
        let fallback =
            keys::code(name).ok_or_else(|| Failure::bad_request(format!("unknown key {name:?}")))?;
        let mut chars = name.chars();
        if let (Some(c @ 'a'..='z'), None) = (chars.next(), chars.next())
            && let Ok(current) = self.refresh_layouts()
        {
            return Ok(self.keyboards.get(current).and_then(|k| k.letter_key(c)).unwrap_or(fallback));
        }
        Ok(fallback)
    }

    /// Compiles the layouts again if they changed; returns the active one.
    fn refresh_layouts(&mut self) -> Result<usize, String> {
        let (names, current) = self.layouts.read()?;
        if names != self.names {
            self.keyboards = names.iter().map(Keyboard::compile).collect::<Result<_, _>>()?;
            self.names = names;
        }
        Ok(current)
    }

    fn type_text(
        &mut self,
        text: &str,
        gone: &CancellationToken,
        between: &mut dyn FnMut(&mut Engine),
    ) -> Result<(), Failure> {
        let original = self.refresh_layouts().map_err(|e| {
            Failure::new(ErrorCode::Unavailable, format!("cannot read the keyboard layouts: {e}"))
        })?;
        let segments = typing::plan(text, &self.keyboards, original).map_err(|missing| {
            Failure::new(ErrorCode::UnsupportedText, format!("no keyboard layout can type: {missing}"))
        })?;
        let caps = caps_lock_is_on();
        if caps {
            self.chord(&[KEY_CAPSLOCK])?;
        }
        let mut active = original;
        let mut result = Ok(());
        for segment in &segments {
            result = self.switch(&mut active, segment.layout);
            for stroke in &segment.strokes {
                between(self);
                if result.is_ok() && self.broken {
                    result = Err(Failure::failed("the input device failed"));
                }
                if result.is_ok() && gone.is_cancelled() {
                    result = Err(Failure::disconnected());
                }
                if result.is_err() {
                    break;
                }
                result = self.stroke(stroke);
            }
            if result.is_err() {
                break;
            }
        }
        // Put things back even if typing failed half way.
        let result = result.and(self.switch(&mut active, original));
        if caps { result.and(self.chord(&[KEY_CAPSLOCK])) } else { result }
    }

    fn switch(&mut self, active: &mut usize, wanted: usize) -> Result<(), Failure> {
        if *active != wanted {
            // Key events already sent must be read with the old layout.
            std::thread::sleep(self.pace.layout);
            self.layouts.select(wanted).map_err(|e| Failure::new(ErrorCode::Failed, e))?;
            *active = wanted;
            std::thread::sleep(self.pace.layout);
        }
        Ok(())
    }

    fn stroke(&mut self, s: &Stroke) -> Result<(), Failure> {
        let mut codes = Vec::with_capacity(3);
        codes.extend(s.shift.then_some(KEY_LEFTSHIFT));
        codes.extend(s.altgr.then_some(KEY_RIGHTALT));
        codes.push(s.key);
        self.chord(&codes)
    }
}

fn button_code(button: Button) -> u16 {
    match button {
        Button::Left => 0x110,
        Button::Right => 0x111,
        Button::Middle => 0x112,
        Button::Back => 0x113,
        Button::Forward => 0x114,
    }
}

/// Which key or button a request holds down or lets go. The code is the same
/// for all names of a key; the layout is not considered.
pub fn holds(request: &Request) -> Option<(u16, Press)> {
    match request {
        Request::PointerButton { button, action } => Some((button_code(*button), *action)),
        Request::KeyEvent { key, action } => Some((keys::code(&key.to_lowercase())?, *action)),
        _ => None,
    }
}

/// Adds a movement to the one waiting before it. Returns whether it fitted.
pub fn merge(last: &mut Request, next: &Request) -> bool {
    let fits = |a: f64, b: f64, limit: f64| a.abs() <= limit && b.abs() <= limit && (a + b).abs() <= limit;
    let (dx, dy, more_x, more_y, limit) = match (last, next) {
        (Request::PointerMove { dx, dy }, Request::PointerMove { dx: x, dy: y }) => (dx, dy, x, y, MAX_STEP),
        (Request::PointerScroll { dx, dy }, Request::PointerScroll { dx: x, dy: y }) => {
            (dx, dy, x, y, MAX_SCROLL)
        }
        _ => return false,
    };
    let fits = fits(*dx, *more_x, limit) && fits(*dy, *more_y, limit);
    if fits {
        *dx += more_x;
        *dy += more_y;
    }
    fits
}

fn caps_lock_is_on() -> bool {
    std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten().any(|e| {
        e.file_name().to_string_lossy().ends_with("::capslock")
            && std::fs::read_to_string(e.path().join("brightness")).is_ok_and(|b| b.trim() != "0")
    })
}

/// The real thing: uinput plus the layouts of the desktop.
pub fn desktop(layouts: Vec<String>) -> InputHandle {
    InputHandle::start(Box::new(move || {
        let device = uinput::Uinput::create().map_err(explain)?;
        // Until the compositor has opened the new device, its events are lost.
        std::thread::sleep(Duration::from_millis(400));
        let source: Box<dyn Layouts> = if layouts.is_empty() {
            Box::new(layouts::Plasma::default())
        } else {
            Box::new(layouts::Fixed(layouts.iter().map(|l| LayoutName::parse(l)).collect()))
        };
        Ok(Engine::new(Box::new(device), source, Pace::default()))
    }))
}

fn explain(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => "no permission to use /dev/uinput, run `ractl doctor`".into(),
        io::ErrorKind::NotFound => "/dev/uinput does not exist, the uinput module is not loaded".into(),
        _ => format!("cannot create the virtual input device: {e}"),
    }
}

/// Checks access without creating a device.
pub fn problem() -> Option<String> {
    std::fs::OpenOptions::new().write(true).open("/dev/uinput").err().map(explain)
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Records frames instead of performing them.
    #[derive(Clone, Default)]
    pub struct Recorder(pub Arc<Mutex<Vec<Vec<Event>>>>);

    impl Sink for Recorder {
        fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
            self.0.lock().unwrap().push(frame.to_vec());
            Ok(())
        }
    }

    /// Two layouts; records every switch.
    pub struct Desk(pub Arc<Mutex<Vec<usize>>>, pub usize);

    impl Layouts for Desk {
        fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String> {
            Ok((vec![LayoutName::parse("us"), LayoutName::parse("cz")], self.1))
        }
        fn select(&mut self, index: usize) -> Result<(), String> {
            self.1 = index;
            self.0.lock().unwrap().push(index);
            Ok(())
        }
    }

    pub fn engine() -> (Engine, Recorder, Arc<Mutex<Vec<usize>>>) {
        let (recorder, switches) = (Recorder::default(), Arc::new(Mutex::new(Vec::new())));
        let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
        let desk = Desk(switches.clone(), 0);
        (Engine::new(Box::new(recorder.clone()), Box::new(desk), pace), recorder, switches)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::queue::MAX_WAITING;
    use super::*;

    fn live() -> CancellationToken {
        CancellationToken::new()
    }

    #[test]
    fn a_cancelled_connection_stops_between_keys_and_restores_the_layout() {
        /// Cancels while the third event is performed.
        struct Cut(fake::Recorder, CancellationToken);
        impl Sink for Cut {
            fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
                self.0.emit(frame)?;
                if self.0.0.lock().unwrap().len() == 3 {
                    self.1.cancel();
                }
                Ok(())
            }
        }
        let (mut e, out, switches) = fake::engine();
        let gone = live();
        e.sink = Box::new(Cut(out.clone(), gone.clone()));
        assert!(e.perform(1, Input::Text("žžžž".into()), &gone).is_err());
        let up = [Event::Key(7, true), Event::Key(7, false)];
        assert_eq!(out.0.lock().unwrap().concat(), [up, up].concat(), "the key in progress is released");
        assert_eq!(*switches.lock().unwrap(), [1, 0]);
        assert!(e.perform(1, Input::Key("shift".into(), Press::Down), &gone).is_err());
        assert_eq!(out.0.lock().unwrap().len(), 4);
    }

    #[test]
    fn small_movements_add_up() {
        let (mut e, out, _) = fake::engine();
        for _ in 0..4 {
            e.perform(1, Input::Move { dx: 0.5, dy: -0.25 }, &live()).unwrap();
        }
        let sent = out.0.lock().unwrap().concat();
        assert_eq!(sent, [Event::Rel(REL_X, 1), Event::Rel(REL_X, 1), Event::Rel(REL_Y, -1)]);
    }

    #[test]
    fn scrolling_down_is_negative_and_reports_whole_notches() {
        let (mut e, out, _) = fake::engine();
        e.perform(1, Input::Scroll { dx: 0.0, dy: 0.5 }, &live()).unwrap();
        e.perform(1, Input::Scroll { dx: 0.0, dy: 0.5 }, &live()).unwrap();
        assert_eq!(
            *out.0.lock().unwrap(),
            [
                vec![Event::Rel(REL_WHEEL_HI_RES, -60)],
                vec![Event::Rel(REL_WHEEL_HI_RES, -60), Event::Rel(REL_WHEEL, -1)]
            ]
        );
    }

    #[test]
    fn nonsense_is_refused() {
        let (mut e, out, _) = fake::engine();
        assert!(e.perform(1, Input::Move { dx: f64::NAN, dy: 0.0 }, &live()).is_err());
        assert!(e.perform(1, Input::Scroll { dx: 1e9, dy: 0.0 }, &live()).is_err());
        assert!(e.perform(1, Input::Key("nope".into(), Press::Down), &live()).is_err());
        assert!(out.0.lock().unwrap().is_empty());
    }

    #[test]
    fn held_keys_are_released_per_connection() {
        let (mut e, out, _) = fake::engine();
        e.perform(1, Input::Key("shift".into(), Press::Down), &live()).unwrap();
        e.perform(1, Input::Button(Button::Left, Press::Down), &live()).unwrap();
        e.perform(2, Input::Key("ctrl".into(), Press::Down), &live()).unwrap();
        out.0.lock().unwrap().clear();
        e.release(1);
        assert_eq!(out.0.lock().unwrap().concat(), [Event::Key(42, false), Event::Key(0x110, false)]);
        e.release(1);
        assert_eq!(out.0.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_held_letter_is_released_after_the_layout_changed() {
        let (mut e, out, _) = fake::engine();
        e.perform(1, Input::Key("Z".into(), Press::Down), &live()).unwrap();
        e.layouts.select(1).unwrap();
        e.perform(1, Input::Key("z".into(), Press::Up), &live()).unwrap();
        assert_eq!(out.0.lock().unwrap().concat(), [Event::Key(44, true), Event::Key(44, false)]);
        e.release(1);
        assert_eq!(out.0.lock().unwrap().len(), 2, "nothing is held any more");
    }

    #[test]
    fn releases_pass_a_full_queue() {
        let (_, out, _) = fake::engine();
        let (sink, block) = (out.clone(), Arc::new(std::sync::Barrier::new(2)));
        let wait = block.clone();
        let input = InputHandle::start(Box::new(move || {
            wait.wait();
            let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
            Ok(Engine::new(Box::new(sink.clone()), Box::new(fake::Desk(Arc::default(), 0)), pace))
        }));
        let gone = live();
        let _down = input.perform(1, Input::Button(Button::Left, Press::Down), &gone);
        let moves: Vec<_> =
            (0..=MAX_WAITING).map(|_| input.perform(1, Input::Move { dx: 1.0, dy: 0.0 }, &gone)).collect();
        let up = input.perform(1, Input::Button(Button::Left, Press::Up), &gone);
        let refused =
            moves.into_iter().filter_map(|m| futures_util::FutureExt::now_or_never(m)?.err()).count();
        assert!(refused > 0, "the queue is full");
        block.wait();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(up).unwrap();
        assert_eq!(out.0.lock().unwrap().last().unwrap(), &[Event::Key(0x110, false)]);
    }

    /// An input thread with 1 ms per key event, and what it performed.
    fn slow() -> (InputHandle, fake::Recorder) {
        let recorder = fake::Recorder::default();
        let sink = recorder.clone();
        let input = InputHandle::start(Box::new(move || {
            let pace = Pace { key: Duration::from_millis(1), layout: Duration::ZERO };
            Ok(Engine::new(Box::new(sink.clone()), Box::new(fake::Desk(Arc::default(), 0)), pace))
        }));
        (input, recorder)
    }

    fn wait<T>(what: impl Future<Output = T>) -> T {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        runtime
            .block_on(async { tokio::time::timeout(Duration::from_millis(700), what).await })
            .expect("does not wait for the text of somebody else")
    }

    #[test]
    fn a_shared_key_is_released_with_its_last_holder() {
        let (mut e, out, _) = fake::engine();
        let shift = |press| Input::Key("shift".into(), press);
        let up = |out: &fake::Recorder| {
            out.0.lock().unwrap().concat().iter().filter(|e| **e == Event::Key(42, false)).count()
        };
        for owner in 1..=4 {
            e.perform(owner, shift(Press::Down), &live()).unwrap();
        }
        e.release(1);
        e.perform(2, shift(Press::Up), &live()).unwrap();
        // Neither a stranger nor other ways to press the key change that.
        e.perform(9, shift(Press::Up), &live()).unwrap();
        e.perform(9, shift(Press::Click), &live()).unwrap();
        e.perform(9, Input::Combo("shift+f1".into()), &live()).unwrap();
        e.perform(9, Input::Text("A".into()), &live()).unwrap();
        e.release(3);
        assert_eq!(up(&out), 0, "somebody still holds it");
        e.perform(4, shift(Press::Up), &live()).unwrap();
        assert_eq!(up(&out), 1);
        e.release(4);
        assert_eq!(up(&out), 1);
    }

    #[test]
    fn letting_go_does_not_wait_for_the_text_of_others() {
        for leaves in [false, true] {
            let (input, out) = slow();
            let gone = live();
            let left = |press| Input::Button(Button::Left, press);
            wait(input.perform(2, left(Press::Down), &gone)).unwrap();
            let text = |owner| input.perform(owner, Input::Text("a".repeat(2000)), &gone);
            let (mut running, _second) = (Box::pin(text(1)), text(3));
            std::thread::sleep(Duration::from_millis(30));
            let begun = out.0.lock().unwrap().len();
            assert!(begun > 3, "the text has begun");
            if leaves {
                input.release(2);
            } else {
                // The end of a drag has to happen where the pointer went.
                let moved = input.perform(2, Input::Move { dx: 5.0, dy: 0.0 }, &gone);
                wait(input.perform(2, left(Press::Up), &gone)).unwrap();
                wait(moved).unwrap();
            }
            std::thread::sleep(Duration::from_millis(50));
            let events = out.0.lock().unwrap().concat();
            let up = events.iter().position(|e| *e == Event::Key(0x110, false)).expect("released");
            assert!(up < begun + 100, "after {} more events", up - begun);
            let moved = events.iter().position(|e| *e == Event::Rel(REL_X, 5));
            assert_eq!(moved.is_some_and(|m| m < up), !leaves);
            assert!(futures_util::FutureExt::now_or_never(&mut running).is_none(), "the text goes on");
            gone.cancel();
        }
    }

    #[test]
    fn a_connection_keeps_its_own_order() {
        let (input, out) = slow();
        let gone = live();
        let shift = |press| Input::Key("shift".into(), press);
        let _text = input.perform(1, Input::Text("b".repeat(100)), &gone);
        let _down = input.perform(2, shift(Press::Down), &gone);
        let _click = input.perform(2, Input::Button(Button::Left, Press::Click), &gone);
        wait(input.perform(2, shift(Press::Up), &gone)).unwrap();
        let events = out.0.lock().unwrap().concat();
        let own = events[events.len() - 4..].to_vec();
        let key = Event::Key;
        assert_eq!(own, [key(42, true), key(0x110, true), key(0x110, false), key(42, false)]);
    }

    #[test]
    fn a_failed_device_is_replaced() {
        /// Refuses to release anything.
        struct Failing(Arc<Mutex<Vec<&'static str>>>);
        impl Sink for Failing {
            fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
                let up = matches!(frame, [Event::Key(_, false)]);
                self.0.lock().unwrap().push(if up { "refused" } else { "down" });
                if up { Err(io::Error::other("no")) } else { Ok(()) }
            }
        }
        impl Drop for Failing {
            fn drop(&mut self) {
                self.0.lock().unwrap().push("closed");
            }
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let input = InputHandle::start(Box::new(move || {
            let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
            Ok(Engine::new(Box::new(Failing(log.clone())), Box::new(fake::Desk(Arc::default(), 0)), pace))
        }));
        let gone = live();
        let left = |press| input.perform(1, Input::Button(Button::Left, press), &gone);
        wait(left(Press::Down)).unwrap();
        assert!(input.may_hold(1));
        assert!(wait(left(Press::Up)).is_err());
        assert!(input.may_hold(1), "it did not go up");
        wait(left(Press::Down)).unwrap();
        assert_eq!(*seen.lock().unwrap(), ["down", "refused", "closed", "down"]);
        gone.cancel();
        input.release(1);
        while input.may_hold(1) {
            std::thread::yield_now();
        }
    }

    #[test]
    fn the_queue_has_a_ceiling_and_keeps_every_release() {
        let recorder = fake::Recorder::default();
        let (sink, block) = (recorder.clone(), Arc::new(std::sync::Barrier::new(2)));
        let started = block.clone();
        let input = InputHandle::start(Box::new(move || {
            started.wait();
            started.wait();
            let pace = Pace { key: Duration::ZERO, layout: Duration::ZERO };
            Ok(Engine::new(Box::new(sink.clone()), Box::new(fake::Desk(Arc::default(), 0)), pace))
        }));
        let gone = live();
        let key = |name: &str, press| Input::Key(name.into(), press);
        let first = input.perform(1, key("ctrl", Press::Down), &gone);
        block.wait();
        let mut accepted: Vec<_> = Vec::new();
        let mut offer = |owner, what| {
            let mut answer = Box::pin(input.perform(owner, what, &gone));
            let waits = futures_util::FutureExt::now_or_never(&mut answer).is_none();
            if waits {
                accepted.push(answer);
            }
            waits
        };
        let mut pressed = Vec::new();
        for owner in 2..2000 {
            if offer(owner, key("shift", Press::Down)) {
                pressed.push(owner);
            }
            offer(owner, Input::Move { dx: 1.0, dy: 0.0 });
        }
        assert!(pressed.len() > 100);
        for owner in &pressed {
            assert!(offer(*owner, key("shift", Press::Up)), "the release of {owner} was refused");
        }
        assert!(offer(1, key("ctrl", Press::Up)));
        // Nothing is held any more, so these are ordinary requests.
        for _ in 0..3000 {
            offer(1, key("ctrl", Press::Up));
        }
        assert!(accepted.len() <= MAX_WAITING, "{} requests wait", accepted.len());
        block.wait();
        wait(async {
            first.await.unwrap();
            for a in accepted {
                a.await.unwrap();
            }
        });
        let last = |code| {
            recorder
                .0
                .lock()
                .unwrap()
                .concat()
                .into_iter()
                .rfind(|e| matches!(e, Event::Key(c, _) if *c == code))
        };
        assert_eq!((last(42), last(29)), (Some(Event::Key(42, false)), Some(Event::Key(29, false))));
    }

    #[test]
    fn movements_merge_within_their_limits() {
        let step = |dx, dy| Request::PointerMove { dx, dy };
        let mut last = step(1.0, -2.0);
        assert!(merge(&mut last, &step(0.5, 1.0)) && last == step(1.5, -1.0));
        assert!(!merge(&mut last, &step(MAX_STEP, 0.0)) && !merge(&mut last, &step(f64::NAN, 0.0)));
        assert!(!merge(&mut last, &Request::PointerScroll { dx: 1.0, dy: 0.0 }) && last == step(1.5, -1.0));
        assert!(!merge(&mut Request::Ping, &Request::Ping));
    }

    #[test]
    fn combos_follow_the_active_layout() {
        let (mut e, out, _) = fake::engine();
        e.perform(1, Input::Combo("ctrl+z".into()), &live()).unwrap();
        e.layouts.select(1).unwrap();
        e.perform(1, Input::Combo("ctrl+z".into()), &live()).unwrap();
        let keys: Vec<Event> = out.0.lock().unwrap().concat();
        let chord =
            |k| [Event::Key(29, true), Event::Key(k, true), Event::Key(k, false), Event::Key(29, false)];
        assert_eq!(keys, [chord(44), chord(21)].concat());
    }

    #[test]
    fn czech_text_borrows_the_czech_layout() {
        let (mut e, out, switches) = fake::engine();
        e.perform(1, Input::Text("ž".into()), &live()).unwrap();
        assert_eq!(*switches.lock().unwrap(), [1, 0]);
        assert_eq!(out.0.lock().unwrap().concat(), [Event::Key(7, true), Event::Key(7, false)]);
        let err = e.perform(1, Input::Text("ok 😀".into()), &live()).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsupportedText);
        assert_eq!(out.0.lock().unwrap().len(), 2, "nothing is typed when something is missing");
    }
}
