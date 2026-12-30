//! Turns text into key strokes for the keyboard layouts the desktop has.
//!
//! A virtual keyboard only sends key positions; the compositor decides which
//! character they mean. So each layout is compiled with libxkbcommon and
//! searched for ways to produce a character: directly, or with a dead key
//! followed by a letter, which applications combine.

use std::collections::HashMap;

use xkbcommon::xkb;

pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTALT: u16 = 100;
/// Difference between XKB and evdev key codes.
const XKB_OFFSET: u32 = 8;

/// A keyboard layout as the desktop names it, for example `cz` + `qwerty`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutName {
    pub layout: String,
    pub variant: String,
}

impl LayoutName {
    /// Reads `cz` or `cz:qwerty`.
    pub fn parse(s: &str) -> LayoutName {
        let (layout, variant) = s.split_once(':').unwrap_or((s, ""));
        LayoutName { layout: layout.into(), variant: variant.into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub key: u16,
    pub shift: bool,
    pub altgr: bool,
}

/// Characters one layout can produce, each with one or two strokes.
pub struct Keyboard {
    strokes: HashMap<char, Vec<Stroke>>,
}

/// One character: what to press while a layout is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub layout: usize,
    pub strokes: Vec<Stroke>,
}

fn plain(key: u16) -> Vec<Stroke> {
    vec![Stroke { key, shift: false, altgr: false }]
}

impl Keyboard {
    pub fn compile(name: &LayoutName) -> Result<Keyboard, String> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "evdev",
            "pc105",
            name.layout.as_str(),
            name.variant.as_str(),
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or_else(|| format!("keyboard layout {name:?} does not exist"))?;

        let mut strokes: HashMap<char, Vec<Stroke>> = HashMap::new();
        let mut dead: Vec<(xkb::Keysym, Stroke)> = Vec::new();
        let mut letters: Vec<(xkb::Keysym, Stroke)> = Vec::new();
        // Fewer modifiers first, so that the simplest way wins.
        for (shift, altgr) in [(false, false), (true, false), (false, true), (true, true)] {
            for key in (2..=13).chain(16..=27).chain(30..=41).chain(43..=53).chain([57, 86]) {
                // Pressing the keys in a simulation needs no knowledge of how
                // the layout assigns modifiers.
                let mut state = xkb::State::new(&keymap);
                for (held, code) in [(shift, KEY_LEFTSHIFT), (altgr, KEY_RIGHTALT)] {
                    if held {
                        state.update_key((u32::from(code) + XKB_OFFSET).into(), xkb::KeyDirection::Down);
                    }
                }
                let code = (u32::from(key) + XKB_OFFSET).into();
                let (symbol, stroke) = (state.key_get_one_sym(code), Stroke { key, shift, altgr });
                if xkb::keysym_get_name(symbol).starts_with("dead_") {
                    dead.push((symbol, stroke));
                } else if let Some(c) =
                    char::from_u32(xkb::keysym_to_utf32(symbol)).filter(|c| !c.is_control())
                {
                    strokes.entry(c).or_insert_with(|| vec![stroke]);
                    letters.push((symbol, stroke));
                }
            }
        }

        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()))
            .filter(|l| l.contains('.'))
            .unwrap_or_else(|| "en_US.UTF-8".into());
        let table =
            xkb::compose::Table::new_from_locale(&context, locale.as_ref(), xkb::compose::COMPILE_NO_FLAGS);
        if let Ok(table) = table {
            let mut compose = xkb::compose::State::new(&table, xkb::compose::STATE_NO_FLAGS);
            for (accent, first) in &dead {
                for (letter, second) in &letters {
                    compose.reset();
                    compose.feed(*accent);
                    compose.feed(*letter);
                    if compose.status() != xkb::compose::Status::Composed {
                        continue;
                    }
                    let text = compose.utf8().unwrap_or_default();
                    let mut chars = text.chars();
                    if let (Some(c), None) = (chars.next(), chars.next()) {
                        strokes.entry(c).or_insert_with(|| vec![*first, *second]);
                    }
                }
            }
        }
        strokes.insert('\n', plain(28));
        strokes.insert('\t', plain(15));
        Ok(Keyboard { strokes })
    }

    pub fn strokes(&self, c: char) -> Option<&[Stroke]> {
        self.strokes.get(&c).map(Vec::as_slice)
    }

    /// The only stroke that a character needs.
    pub fn single(&self, c: char) -> Option<Stroke> {
        match self.strokes(c)? {
            [stroke] => Some(*stroke),
            _ => None,
        }
    }

    /// Key that types this letter without modifiers.
    pub fn letter_key(&self, c: char) -> Option<u16> {
        self.single(c).filter(|s| !s.shift && !s.altgr).map(|s| s.key)
    }
}

/// Plans typing with as few layout changes as possible. Characters that no
/// layout has are returned as the error, and then nothing should be typed.
pub fn plan(text: &str, keyboards: &[Keyboard], current: usize) -> Result<Vec<Letter>, String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let letter =
        |layout: usize, c| Some(Letter { layout, strokes: keyboards.get(layout)?.strokes(c)?.to_vec() });
    let order = || std::iter::once(current).chain((0..keyboards.len()).filter(move |i| *i != current));
    // Best is one layout for everything.
    if let Some(all) = order().find_map(|layout| text.chars().map(|c| letter(layout, c)).collect()) {
        return Ok(all);
    }
    let mut letters: Vec<Letter> = Vec::new();
    let mut missing = String::new();
    for c in text.chars() {
        let last = letters.last().map_or(current, |l| l.layout);
        match std::iter::once(last).chain(order()).find_map(|layout| letter(layout, c)) {
            Some(found) => letters.push(found),
            None if !missing.contains(c) => missing.push(c),
            None => {}
        }
    }
    if missing.is_empty() { Ok(letters) } else { Err(missing) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CZECH: &str = "áčďéěíňóřšťúůýžÁČĎÉĚÍŇÓŘŠŤÚŮÝŽ";

    fn keyboards(names: &[&str]) -> Vec<Keyboard> {
        names.iter().map(|n| Keyboard::compile(&LayoutName::parse(n)).unwrap()).collect()
    }

    fn strokes(letters: &[Letter]) -> Vec<Stroke> {
        letters.iter().flat_map(|l| l.strokes.clone()).collect()
    }

    /// Which layouts a text uses, one after another.
    fn layouts(text: &str, keyboards: &[Keyboard]) -> Vec<usize> {
        let mut used: Vec<usize> = plan(text, keyboards, 0).unwrap().iter().map(|l| l.layout).collect();
        used.dedup();
        used
    }

    /// Reads strokes back the way an application would.
    fn read_back(name: &str, strokes: &[Stroke]) -> String {
        let n = LayoutName::parse(name);
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "evdev",
            "pc105",
            n.layout.as_str(),
            n.variant.as_str(),
            None,
            0,
        )
        .unwrap();
        let table = xkb::compose::Table::new_from_locale(&context, "en_US.UTF-8".as_ref(), 0).unwrap();
        let mut compose = xkb::compose::State::new(&table, 0);
        let mut out = String::new();
        for s in strokes {
            let mut state = xkb::State::new(&keymap);
            for (held, code) in [(s.shift, KEY_LEFTSHIFT), (s.altgr, KEY_RIGHTALT)] {
                if held {
                    state.update_key((u32::from(code) + XKB_OFFSET).into(), xkb::KeyDirection::Down);
                }
            }
            let sym = state.key_get_one_sym((u32::from(s.key) + XKB_OFFSET).into());
            compose.feed(sym);
            match compose.status() {
                xkb::compose::Status::Composing => {}
                xkb::compose::Status::Composed => out.push_str(&compose.utf8().unwrap()),
                _ => out.push_str(&xkb::keysym_to_utf8(sym).replace('\0', "")),
            }
        }
        out
    }

    #[test]
    fn czech_layouts_type_all_czech_letters() {
        for name in ["cz", "cz:qwerty"] {
            let k = keyboards(&[name]);
            let text = format!("Příliš žluťoučký kůň úpěl ďábelské ódy {CZECH} 123 @#$&{{}}[]<>\\|");
            let plan = plan(&text, &k, 0).unwrap();
            assert_eq!(read_back(name, &strokes(&plan)), text, "{name}");
        }
    }

    #[test]
    fn us_layout_types_ascii() {
        let k = keyboards(&["us"]);
        let ascii: String = (' '..='~').collect();
        assert_eq!(read_back("us", &strokes(&plan(&ascii, &k, 0).unwrap())), ascii);
        assert_eq!(plan("až😀ž", &k, 0), Err("ž😀".into()));
    }

    #[test]
    fn switches_layout_only_when_needed() {
        let k = keyboards(&["us", "cz:qwerty"]);
        assert_eq!(layouts("hello", &k), [0]);
        assert_eq!(layouts("Příliš žluťoučký", &k), [1]);
        let k = keyboards(&["us", "cz", "ru"]);
        assert_eq!(layouts("ř ж ř", &k), [1, 2, 1]);
    }

    #[test]
    fn letters_follow_the_layout() {
        let k = keyboards(&["us", "cz"]);
        assert_eq!((k[0].letter_key('z'), k[1].letter_key('z')), (Some(44), Some(21)));
        assert_eq!(k[1].letter_key('4'), None);
    }

    #[test]
    fn line_breaks_are_one_enter() {
        let k = keyboards(&["us"]);
        assert_eq!(plan("\r\n", &k, 0).unwrap()[0].strokes, plain(28));
    }
}
