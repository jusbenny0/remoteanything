//! Mouse and keyboard. One thread owns the virtual device. Input of one
//! connection is performed in the order it arrived; connections take turns.

pub mod layouts;
mod queue;
#[cfg(test)]
mod tests;
pub mod typing;
pub mod uinput;
mod worker;

use std::io;
use std::time::Duration;

use remoteanything_protocol::keys;
use remoteanything_protocol::message::{Button, ErrorCode, Press};

use crate::error::Failure;
use layouts::Layouts;
pub use queue::InputHandle;
use typing::{KEY_LEFTSHIFT, KEY_RIGHTALT, Keyboard, LayoutName, Letter, Stroke};

const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
/// Largest absolute position.
const FAR: i32 = 65_535;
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
    /// Of the second device, which only knows places.
    Abs(u16, i32),
}

/// Something that performs input events; one call is one simultaneous frame.
pub trait Sink: Send {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Move {
        dx: f64,
        dy: f64,
    },
    /// To a place on all monitors together, both 0 to 1.
    Place {
        x: f64,
        y: f64,
    },
    Button(Button, Press),
    Scroll {
        dx: f64,
        dy: f64,
    },
    /// Letters, digits and signs mean what they type.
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

impl Input {
    /// Which key or button this holds down or lets go. Up and down name it the
    /// same way, in any spelling and whatever the layout is.
    fn hold(&self) -> Option<(u16, Press)> {
        match self {
            Input::Button(button, press) => Some((button_code(*button), *press)),
            Input::Key(name, press) => Some((keys::code(&name.to_lowercase())?, *press)),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), Failure> {
        match self {
            Input::Key(name, _) if self.hold().is_none() => {
                Err(Failure::bad_request(format!("unknown key {name:?}")))
            }
            _ => Ok(()),
        }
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

/// Adds a movement to the one waiting before it. Returns whether it fitted.
fn merge(last: &mut Input, next: &Input) -> bool {
    if let (Input::Place { x, y }, Input::Place { x: new_x, y: new_y }) = (&mut *last, next) {
        (*x, *y) = (*new_x, *new_y);
        return true;
    }
    let (dx, dy, more_x, more_y, limit) = match (last, next) {
        (Input::Move { dx, dy }, Input::Move { dx: x, dy: y }) => (dx, dy, x, y, MAX_STEP),
        (Input::Scroll { dx, dy }, Input::Scroll { dx: x, dy: y }) => (dx, dy, x, y, MAX_SCROLL),
        _ => return false,
    };
    let fits = |a: f64, b: f64| a.abs() <= limit && b.abs() <= limit && (a + b).abs() <= limit;
    let fits = fits(*dx, *more_x) && fits(*dy, *more_y);
    if fits {
        *dx += more_x;
        *dy += more_y;
    }
    fits
}

/// The device and the layouts of the desktop. Who holds what is not known here.
pub struct Engine {
    sink: Box<dyn Sink>,
    layouts: Box<dyn Layouts>,
    pace: Pace,
    keyboards: Vec<Keyboard>,
    /// Layouts `keyboards` were compiled for.
    names: Vec<LayoutName>,
    /// The layout in use, as far as known.
    active: usize,
    /// Parts of pixels and wheel units not sent yet: x, y, wheel x, wheel y.
    rest: [f64; 4],
    /// High resolution units not yet reported as whole notches: x, y.
    notches: [i32; 2],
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
            active: 0,
            rest: [0.0; 4],
            notches: [0; 2],
            broken: false,
        }
    }

    fn emit(&mut self, frame: &[Event]) -> Result<(), Failure> {
        let result = self.sink.emit(frame);
        self.broken |= result.is_err();
        Ok(result?)
    }

    fn key(&mut self, code: u16, down: bool) -> Result<(), Failure> {
        self.emit(&[Event::Key(code, down)])?;
        std::thread::sleep(self.pace.key);
        Ok(())
    }

    /// Presses keys in order and releases them in reverse. After an error the
    /// device is closed, which releases them too.
    fn tap(&mut self, codes: &[u16]) -> Result<(), Failure> {
        codes.iter().try_for_each(|code| self.key(*code, true))?;
        codes.iter().rev().try_for_each(|code| self.key(*code, false))
    }

    fn movement(&mut self, input: &Input) -> Result<(), Failure> {
        if let Input::Place { x, y } = *input {
            return self.place(x, y);
        }
        let events = match *input {
            Input::Move { dx, dy } => {
                vec![(REL_X, self.whole(0, dx, MAX_STEP)?), (REL_Y, self.whole(1, dy, MAX_STEP)?)]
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
                events
            }
            _ => Vec::new(),
        };
        let frame: Vec<Event> =
            events.into_iter().filter(|(_, v)| *v != 0).map(|(a, v)| Event::Rel(a, v)).collect();
        if frame.is_empty() { Ok(()) } else { self.emit(&frame) }
    }

    fn place(&mut self, x: f64, y: f64) -> Result<(), Failure> {
        if ![x, y].iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(Failure::bad_request("the place is out of range"));
        }
        let [x, y] = [x, y].map(|v| (v * f64::from(FAR)).round() as i32);
        // The kernel drops a position that is the same as the last one, although
        // the mouse may have moved the pointer away meanwhile.
        let beside = |v: i32| if v == 0 { 1 } else { v - 1 };
        self.emit(&[Event::Abs(ABS_X, beside(x)), Event::Abs(ABS_Y, beside(y))])?;
        self.emit(&[Event::Abs(ABS_X, x), Event::Abs(ABS_Y, y)])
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

    /// Physical key of a button or a named key, in the layout used right now.
    fn code_of(&mut self, input: &Input) -> Result<u16, Failure> {
        match input {
            Input::Button(button, _) => Ok(button_code(*button)),
            Input::Key(name, _) => self.code(&name.to_lowercase()),
            _ => Err(Failure::bad_request("not a key")),
        }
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

    /// Keys of a combination, and the layout in which they mean it.
    fn combo(&mut self, names: &[String]) -> Result<(usize, Vec<u16>), Failure> {
        if let Some((layout, held, stroke)) = self.sign(names) {
            let mut codes = held.iter().map(|name| self.code(name)).collect::<Result<Vec<_>, _>>()?;
            for (needed, code) in [(stroke.shift, KEY_LEFTSHIFT), (stroke.altgr, KEY_RIGHTALT)] {
                if needed && !codes.contains(&code) {
                    codes.push(code);
                }
            }
            codes.push(stroke.key);
            return Ok((layout, codes));
        }
        let codes = names.iter().map(|name| self.code(name)).collect::<Result<_, _>>()?;
        Ok((self.active, codes))
    }

    /// How to press a digit or a sign: the layout, the other keys, the stroke.
    /// `None` leaves it to the position on a US keyboard.
    fn sign<'a>(&mut self, names: &'a [String]) -> Option<(usize, Vec<&'a str>, Stroke)> {
        let (last, held) = names.split_last()?;
        let is_shift = |name: &&str| ["shift", "rightshift"].contains(name);
        let mut others: Vec<&str> = held.iter().map(String::as_str).filter(|n| !is_shift(n)).collect();
        let shift = others.len() < held.len() || last == "plus";
        let shortcut = !others.is_empty();
        // `ctrl+shift+=` is a shortcut for +, but `alt+shift+1` is one for 1.
        let keep_shift = shift && shortcut && last.chars().all(|c| c.is_ascii_digit());
        let c = keys::sign(last, shift && !keep_shift)?;
        let current = self.refresh_layouts().ok()?;
        let find = |layout: usize| Some((layout, self.keyboards.get(layout)?.single(c)?));
        // Some programs take Shift or AltGr for a part of the shortcut and some
        // do not, so another layout that can do without them is better.
        let clear = |(_, s): &(usize, Stroke)| !s.altgr && (shift || !s.shift);
        let order = || std::iter::once(current).chain((0..self.keyboards.len()).filter(|i| *i != current));
        let best = if shortcut { order().filter_map(find).find(clear) } else { None };
        let (layout, stroke) = best.or_else(|| find(current))?;
        if keep_shift {
            others.push("shift");
        }
        Some((layout, others, stroke))
    }

    /// Compiles the layouts again if they changed; returns the active one.
    fn refresh_layouts(&mut self) -> Result<usize, String> {
        let (names, current) = self.layouts.read()?;
        if names != self.names {
            self.keyboards = names.iter().map(Keyboard::compile).collect::<Result<_, _>>()?;
            self.names = names;
        }
        self.active = current;
        Ok(current)
    }

    /// How to type a text, and the layout used right now.
    fn plan(&mut self, text: &str) -> Result<(Vec<Letter>, usize), Failure> {
        let current = self.refresh_layouts().map_err(|e| {
            Failure::new(ErrorCode::Unavailable, format!("cannot read the keyboard layouts: {e}"))
        })?;
        let letters = typing::plan(text, &self.keyboards, current).map_err(|missing| {
            Failure::new(ErrorCode::UnsupportedText, format!("no keyboard layout can type: {missing}"))
        })?;
        Ok((letters, current))
    }

    fn switch(&mut self, wanted: usize) -> Result<(), Failure> {
        if self.active != wanted {
            // Key events already sent must be read with the old layout.
            std::thread::sleep(self.pace.layout);
            self.layouts.select(wanted).map_err(Failure::failed)?;
            self.active = wanted;
            std::thread::sleep(self.pace.layout);
        }
        Ok(())
    }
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
