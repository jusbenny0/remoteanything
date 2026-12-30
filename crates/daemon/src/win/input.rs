//! Mouse and keyboard through `SendInput`.
//!
//! Windows drops input for windows that run as administrator without telling.
//! So the window that would get it is looked at first.

use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP,
    MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SM_SWAPBUTTON,
    WindowFromPoint,
};

use super::{keyboard, process};
use crate::input::layouts::Layouts;
use crate::input::typing::LayoutName;
use crate::input::{
    ABS_X, ABS_Y, Engine, Event, InputHandle, Pace, REL_HWHEEL_HI_RES, REL_WHEEL_HI_RES, REL_X, REL_Y, Sink,
};

/// While a question for the person at the computer is open: a device must not
/// answer it itself.
pub static ASKING: AtomicBool = AtomicBool::new(false);

const BUTTONS: std::ops::RangeInclusive<u16> = 0x110..=0x114;

/// How the system knows a key.
#[derive(Debug, PartialEq)]
enum Known {
    /// Its place, and whether it is one of those that were added later.
    Place(u16, bool),
    /// For keys without a place.
    Name(u16),
}

fn known(code: u16) -> Option<Known> {
    Some(match code {
        // The main block, the numbers and F1 to F12 have the same codes.
        1..=83 | 86..=88 => Known::Place(code, false),
        97 => Known::Place(0x1d, true),
        99 => Known::Place(0x37, true),
        100 => Known::Place(0x38, true),
        102..=111 => {
            let place = [0x47, 0x48, 0x49, 0x4b, 0x4d, 0x4f, 0x50, 0x51, 0x52, 0x53];
            Known::Place(place[usize::from(code - 102)], true)
        }
        113 => Known::Name(0xad),
        114 => Known::Name(0xae),
        115 => Known::Name(0xaf),
        119 => Known::Name(0x13),
        125 => Known::Place(0x5b, true),
        126 => Known::Place(0x5c, true),
        127 => Known::Place(0x5d, true),
        163 => Known::Name(0xb0),
        164 => Known::Name(0xb3),
        165 => Known::Name(0xb1),
        166 => Known::Name(0xb2),
        // F13 to F24.
        183..=194 => Known::Name(0x7c + code - 183),
        _ => return None,
    })
}

fn key(code: u16, down: bool) -> Option<INPUT> {
    let up = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
    Some(match known(code)? {
        Known::Place(place, extended) => {
            let extended = if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            keyboard_input(0, place, KEYEVENTF_SCANCODE | extended | up)
        }
        Known::Name(name) => keyboard_input(name, 0, up),
    })
}

fn keyboard_input(name: u16, place: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(name), wScan: place, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn button(code: u16, down: bool, swapped: bool) -> INPUT {
    // For people who use the mouse with the left hand the system swaps the
    // physical buttons. A device means what the button does.
    let code = match code {
        0x110 | 0x111 if swapped => code ^ 1,
        _ => code,
    };
    let (press, release, data) = match code {
        0x110 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        0x111 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        0x112 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        0x113 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        _ => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse(0, 0, data, if down { press } else { release })
}

/// One frame of events. Whole notches of the wheel are left out, because the
/// fine units say the same.
fn inputs(frame: &[Event], swapped: bool) -> io::Result<Vec<INPUT>> {
    let mut found = Vec::new();
    let (mut by, mut to) = ((0, 0), None::<(i32, i32)>);
    for event in frame {
        match *event {
            Event::Key(code, down) if BUTTONS.contains(&code) => found.push(button(code, down, swapped)),
            Event::Key(code, down) => found.push(key(code, down).ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, "Windows does not know this key")
            })?),
            Event::Rel(REL_X, x) => by.0 = x,
            Event::Rel(REL_Y, y) => by.1 = y,
            Event::Rel(REL_WHEEL_HI_RES, units) => found.push(mouse(0, 0, units, MOUSEEVENTF_WHEEL)),
            Event::Rel(REL_HWHEEL_HI_RES, units) => found.push(mouse(0, 0, units, MOUSEEVENTF_HWHEEL)),
            Event::Rel(..) => {}
            Event::Abs(ABS_X, x) => to.get_or_insert_default().0 = x,
            Event::Abs(ABS_Y, y) => to.get_or_insert_default().1 = y,
            Event::Abs(..) => {}
        }
    }
    if by != (0, 0) {
        found.push(mouse(by.0, by.1, 0, MOUSEEVENTF_MOVE));
    }
    if let Some((x, y)) = to {
        found.push(mouse(x, y, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK));
    }
    Ok(found)
}

fn send(inputs: &[INPUT]) -> io::Result<()> {
    if inputs.is_empty() || unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } == inputs.len() as u32 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    let is_denied = [0, ERROR_ACCESS_DENIED.0 as i32].contains(&e.raw_os_error().unwrap_or(0));
    Err(if is_denied { denied("the computer is locked or asks for a permission") } else { e })
}

fn denied(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, text)
}

/// Fails if this window would never get the input.
fn reachable(window: HWND) -> io::Result<()> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if pid == 0 || !process::is_above_us(pid) {
        return Ok(());
    }
    Err(denied("this window runs as administrator, and Windows lets nobody else control it"))
}

fn below_pointer() -> HWND {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
        WindowFromPoint(at)
    }
}

#[derive(Default)]
struct System {
    /// The system does not let go what a program has pressed when that ends.
    held: BTreeSet<u16>,
}

impl System {
    fn check(&self, frame: &[Event]) -> io::Result<()> {
        if ASKING.load(Ordering::SeqCst) {
            return Err(denied("a question on the computer waits for an answer there"));
        }
        // Whatever happens, keys go up.
        match frame.first() {
            Some(Event::Key(code, true)) if BUTTONS.contains(code) => reachable(below_pointer()),
            Some(Event::Key(_, true)) => reachable(unsafe { GetForegroundWindow() }),
            Some(Event::Rel(axis, _)) if ![REL_X, REL_Y].contains(axis) => reachable(below_pointer()),
            _ => Ok(()),
        }
    }
}

impl Sink for System {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
        let is_release = |e: &Event| matches!(e, Event::Key(_, false));
        if !frame.iter().all(is_release) {
            self.check(frame)?;
        }
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        send(&inputs(frame, swapped)?)?;
        for event in frame {
            match *event {
                Event::Key(code, true) => drop(self.held.insert(code)),
                Event::Key(code, false) => drop(self.held.remove(&code)),
                _ => {}
            }
        }
        Ok(())
    }

    fn write(&mut self, c: char) -> io::Result<()> {
        self.check(&[Event::Key(0, true)])?;
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        let one = |unit: &u16, up| keyboard_input(0, *unit, KEYEVENTF_UNICODE | up);
        let down = units.iter().map(|unit| one(unit, KEYBD_EVENT_FLAGS(0)));
        let all: Vec<INPUT> = down.chain(units.iter().map(|unit| one(unit, KEYEVENTF_KEYUP))).collect();
        send(&all)
    }

    fn can_write(&self) -> bool {
        true
    }
}

impl Drop for System {
    fn drop(&mut self) {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        for code in std::mem::take(&mut self.held) {
            let _ = inputs(&[Event::Key(code, false)], swapped).and_then(|i| send(&i));
        }
    }
}

/// One key for the window in front.
pub fn press(code: u16) -> io::Result<()> {
    let mut system = System::default();
    system.emit(&[Event::Key(code, true)])?;
    system.emit(&[Event::Key(code, false)])
}

/// The layout of the window in front. Every program has its own, and nothing
/// has to be switched, because texts do not depend on it.
pub struct Front;

impl Layouts for Front {
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String> {
        let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) };
        Ok((vec![keyboard::name(layout)], 0))
    }

    fn select(&mut self, _: usize) -> Result<(), String> {
        Err("layouts are not switched on Windows".into())
    }

    /// Does not change written characters.
    fn caps_lock(&self) -> bool {
        false
    }

    fn shortcut(&self, layout: &LayoutName, sign: char) -> Option<u16> {
        keyboard::shortcut(layout, sign)
    }
}

/// The real thing. `layouts` of the configuration are not needed.
pub fn desktop(_layouts: Vec<String>) -> InputHandle {
    let make = || Ok(Engine::new(Box::new(System::default()), Box::new(Front), Pace::default()));
    InputHandle::start(Box::new(make))
}

/// Why it will not work. That shows only when it is used.
pub fn problem() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use remoteanything_protocol::keys;

    use super::*;

    #[test]
    fn knows_the_keys_of_the_protocol() {
        let names = "esc backspace tab enter ctrl shift alt space capslock rightshift rightctrl print altgr \
                     home up pageup left right end down pagedown insert delete pause meta menu mute volumedown \
                     volumeup nextsong playpause previoussong stopsong f1 f12 f13 f24 a 1 \\";
        for name in names.split_whitespace() {
            assert!(known(keys::code(name).unwrap()).is_some(), "{name}");
        }
        assert_eq!(known(keys::code("up").unwrap()), Some(Known::Place(0x48, true)));
        assert_eq!(known(keys::code("delete").unwrap()), Some(Known::Place(0x53, true)));
        assert_eq!(known(keys::code("f24").unwrap()), Some(Known::Name(0x87)));
        assert_eq!(known(keys::code("brightnessup").unwrap()), None);
    }

    #[test]
    fn frames_become_inputs() {
        let made = inputs(&[Event::Rel(REL_X, 3), Event::Rel(REL_Y, -4)], false).unwrap();
        let mi = unsafe { made[0].Anonymous.mi };
        assert_eq!((made.len(), mi.dx, mi.dy, mi.dwFlags), (1, 3, -4, MOUSEEVENTF_MOVE));
        // 8 is the axis of whole notches.
        let made = inputs(&[Event::Rel(REL_WHEEL_HI_RES, -120), Event::Rel(8, -1)], false).unwrap();
        let mi = unsafe { made[0].Anonymous.mi };
        assert_eq!((made.len(), mi.mouseData as i32, mi.dwFlags), (1, -120, MOUSEEVENTF_WHEEL));
        let made = inputs(&[Event::Key(0x110, true)], true).unwrap();
        assert_eq!(unsafe { made[0].Anonymous.mi.dwFlags }, MOUSEEVENTF_RIGHTDOWN);
        assert!(inputs(&[Event::Key(225, true)], false).is_err());
    }
}
