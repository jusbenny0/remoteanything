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

fn keymap(context: &xkb::Context, names: &[LayoutName]) -> Option<xkb::Keymap> {
    let join = |part: fn(&LayoutName) -> &str| names.iter().map(part).collect::<Vec<_>>().join(",");
    let (layouts, variants) = (join(|n| &n.layout), join(|n| &n.variant));
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    xkb::Keymap::new_from_names(context, "evdev", "pc105", &layouts, &variants, None, flags)
}

/// What a stroke means while this layout is active.
fn symbol(keymap: &xkb::Keymap, layout: u32, stroke: Stroke) -> xkb::Keysym {
    let mut state = xkb::State::new(keymap);
    state.update_mask(0, 0, 0, 0, 0, layout);
    for (held, code) in [(stroke.shift, KEY_LEFTSHIFT), (stroke.altgr, KEY_RIGHTALT)] {
        if held {
            state.update_key((u32::from(code) + XKB_OFFSET).into(), xkb::KeyDirection::Down);
        }
    }
    state.key_get_one_sym((u32::from(stroke.key) + XKB_OFFSET).into())
}

impl Keyboard {
    /// All layouts of the desktop. They are compiled together, as the desktop
    /// does it, because they are not independent: a key that a later layout does
    /// not mention, such as the one between Shift and Z, is that of the first.
    pub fn compile(names: &[LayoutName]) -> Result<Vec<Keyboard>, String> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let all = keymap(&context, names).filter(|k| k.num_layouts() as usize >= names.len());
        let one = |(i, name): (usize, &LayoutName)| match &all {
            Some(all) => Ok(Keyboard::read(&context, all, i as u32)),
            // More than fit into one keymap, or one of them does not exist.
            None => {
                let own = keymap(&context, std::slice::from_ref(name));
                let own = own.ok_or_else(|| format!("keyboard layout {name:?} does not exist"))?;
                Ok(Keyboard::read(&context, &own, 0))
            }
        };
        names.iter().enumerate().map(one).collect()
    }

    fn read(context: &xkb::Context, keymap: &xkb::Keymap, layout: u32) -> Keyboard {
        let mut strokes: HashMap<char, Vec<Stroke>> = HashMap::new();
        let mut dead: Vec<(xkb::Keysym, Stroke)> = Vec::new();
        let mut letters: Vec<(xkb::Keysym, Stroke)> = Vec::new();
        // Fewer modifiers first, so that the simplest way wins.
        for (shift, altgr) in [(false, false), (true, false), (false, true), (true, true)] {
            for key in (2..=13).chain(16..=27).chain(30..=41).chain(43..=53).chain([57, 86]) {
                // Pressing the keys in a simulation needs no knowledge of how
                // the layout assigns modifiers.
                let stroke = Stroke { key, shift, altgr };
                let symbol = symbol(keymap, layout, stroke);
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
            xkb::compose::Table::new_from_locale(context, locale.as_ref(), xkb::compose::COMPILE_NO_FLAGS);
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
        Keyboard { strokes }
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
        Keyboard::compile(&parsed(names)).unwrap()
    }

    fn parsed(names: &[&str]) -> Vec<LayoutName> {
        names.iter().map(|n| LayoutName::parse(n)).collect()
    }

    /// Which layouts a text uses, one after another.
    fn layouts(text: &str, keyboards: &[Keyboard]) -> Vec<usize> {
        let mut used: Vec<usize> = plan(text, keyboards, 0).unwrap().iter().map(|l| l.layout).collect();
        used.dedup();
        used
    }

    /// Reads letters back the way an application would.
    fn read_back(names: &[&str], letters: &[Letter]) -> String {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = keymap(&context, &parsed(names)).unwrap();
        let table = xkb::compose::Table::new_from_locale(&context, "en_US.UTF-8".as_ref(), 0).unwrap();
        let mut compose = xkb::compose::State::new(&table, 0);
        let mut out = String::new();
        for (layout, stroke) in letters.iter().flat_map(|l| l.strokes.iter().map(|s| (l.layout, *s))) {
            let sym = symbol(&keymap, layout as u32, stroke);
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
            assert_eq!(read_back(&[name], &plan), text, "{name}");
        }
    }

    #[test]
    fn us_layout_types_ascii() {
        let k = keyboards(&["us"]);
        let ascii: String = (' '..='~').collect();
        assert_eq!(read_back(&["us"], &plan(&ascii, &k, 0).unwrap()), ascii);
        assert_eq!(plan("až😀ž", &k, 0), Err("ž😀".into()));
    }

    #[test]
    fn layouts_of_one_desktop_belong_together() {
        let ascii: String = (' '..='~').collect();
        for names in [&["cz", "us"][..], &["us", "cz"], &["cz:qwerty", "us", "de"], &["ru", "us"]] {
            let k = keyboards(names);
            for active in 0..names.len() {
                let plan = plan(&ascii, &k, active).unwrap();
                assert_eq!(read_back(names, &plan), ascii, "{names:?}, active {active}");
            }
        }
        assert!(Keyboard::compile(&parsed(&["us", "nonsense"])).is_err());
        assert_eq!(keyboards(&["us", "cz", "de", "fr", "ru", "sk"]).len(), 6);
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
