//! What a keyboard layout can type with one stroke. Only shortcuts need this:
//! texts do not depend on the layout here, see `Sink::write`.

use std::collections::HashMap;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HKL, KLF_NOTELLSHELL, LoadKeyboardLayoutW, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW,
    ToUnicodeEx, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::core::HSTRING;

use crate::input::typing::{LayoutName, Stroke, plain};

/// Does not change what the system remembers about dead keys.
const NO_TRACE: u32 = 4;

/// Layouts are named by the number the system gives them.
pub fn name(layout: HKL) -> LayoutName {
    LayoutName { layout: format!("{:x}", layout.0 as usize), variant: String::new() }
}

/// Tests name layouts by the eight digits they have in the registry.
fn layout(name: &LayoutName) -> Option<HKL> {
    if name.layout.len() == 8 && name.layout.starts_with('0') {
        return unsafe { LoadKeyboardLayoutW(&HSTRING::from(&name.layout), KLF_NOTELLSHELL) }.ok();
    }
    usize::from_str_radix(&name.layout, 16).ok().map(|n| HKL(n as *mut _))
}

pub fn compile(names: &[LayoutName]) -> Result<Vec<HashMap<char, Vec<Stroke>>>, String> {
    Ok(names.iter().map(|n| layout(n).map(read).unwrap_or_default()).collect())
}

fn read(layout: HKL) -> HashMap<char, Vec<Stroke>> {
    let mut strokes = HashMap::new();
    // Fewer modifiers first, so that the simplest way wins.
    for (shift, altgr) in [(false, false), (true, false), (false, true), (true, true)] {
        // The codes of the main block are the same as on Linux.
        for key in (2..=13).chain(16..=27).chain(30..=41).chain(43..=53).chain([57, 86]) {
            if let Some(c) = symbol(layout, key, shift, altgr) {
                strokes.entry(c).or_insert_with(|| vec![Stroke { key, shift, altgr }]);
            }
        }
    }
    strokes.insert('\n', plain(28));
    strokes.insert('\t', plain(15));
    strokes
}

fn symbol(layout: HKL, key: u16, shift: bool, altgr: bool) -> Option<char> {
    let mut state = [0u8; 256];
    let held = [(shift, VK_SHIFT), (altgr, VK_CONTROL), (altgr, VK_MENU)];
    for (_, key) in held.iter().filter(|(held, _)| *held) {
        state[usize::from(key.0)] = 0x80;
    }
    let mut text = [0u16; 8];
    let count = unsafe {
        let code = MapVirtualKeyExW(key.into(), MAPVK_VSC_TO_VK_EX, Some(layout));
        ToUnicodeEx(code, key.into(), &state, &mut text, NO_TRACE, Some(layout))
    };
    // Dead keys give a negative number.
    let text = text.get(..usize::try_from(count).ok()?)?;
    let mut chars = char::decode_utf16(text.iter().copied());
    match (chars.next(), chars.next()) {
        (Some(Ok(c)), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

/// The key that programs know a digit or a sign by in shortcuts, whatever else
/// it types: on a Czech keyboard `Ctrl+1` is Ctrl and the key of `+`.
pub fn shortcut(name: &LayoutName, sign: char) -> Option<u16> {
    let code = match sign {
        '0'..='9' => sign as u32,
        '+' | '=' => 0xbb,
        ',' => 0xbc,
        '-' => 0xbd,
        '.' => 0xbe,
        _ => return None,
    };
    let key = unsafe { MapVirtualKeyExW(code, MAPVK_VK_TO_VSC_EX, Some(layout(name)?)) };
    // Those of the main block have no prefix.
    u16::try_from(key).ok().filter(|key| (1..=88).contains(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::typing::Keyboard;

    #[test]
    fn letters_and_shortcuts_follow_the_layout() {
        let load = |id| name(layout(&LayoutName::parse(id)).unwrap());
        let (us, czech) = (load("00000409"), load("00000405"));
        let all = Keyboard::compile(&[us.clone(), czech.clone(), LayoutName::parse("cz")]).unwrap();
        assert_eq!((all[0].letter_key('z'), all[1].letter_key('z')), (Some(44), Some(21)));
        assert_eq!(all[0].single('+'), Some(Stroke { key: 13, shift: true, altgr: false }));
        assert_eq!(all[1].single('1'), Some(Stroke { key: 2, shift: true, altgr: false }));
        assert_eq!(all[2].letter_key('a'), None);
        assert_eq!((shortcut(&us, '1'), shortcut(&czech, '1')), (Some(2), Some(2)));
        assert_eq!((shortcut(&us, '+'), shortcut(&us, '-'), shortcut(&us, '#')), (Some(13), Some(12), None));
    }
}
