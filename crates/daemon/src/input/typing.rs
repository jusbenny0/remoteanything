//! Turns text into key strokes for the keyboard layouts the desktop has.
//!
//! A virtual keyboard only sends key positions; the desktop decides which
//! character they mean. So each layout is searched for ways to produce a
//! character. How that is done depends on the system.

use std::collections::HashMap;

pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTALT: u16 = 100;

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
    /// Written as it is instead of the strokes.
    pub direct: Option<char>,
}

pub fn plain(key: u16) -> Vec<Stroke> {
    vec![Stroke { key, shift: false, altgr: false }]
}

impl Keyboard {
    /// All layouts of the desktop, in the same order.
    pub fn compile(names: &[LayoutName]) -> Result<Vec<Keyboard>, String> {
        let all = crate::sys::keyboard::compile(names)?;
        Ok(all.into_iter().map(|strokes| Keyboard { strokes }).collect())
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
    let letter = |layout: usize, c| {
        Some(Letter { layout, strokes: keyboards.get(layout)?.strokes(c)?.to_vec(), direct: None })
    };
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

/// The same where characters can be written without keys. Only line breaks and
/// tabs are keys, because programs wait for those.
pub fn plan_writing(text: &str, current: usize) -> Result<Vec<Letter>, String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let missing: String = text.chars().filter(|c| c.is_control() && !"\n\t".contains(*c)).collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let letter = |c| {
        let (strokes, direct) = match c {
            '\n' => (plain(28), None),
            '\t' => (plain(15), None),
            c => (Vec::new(), Some(c)),
        };
        Letter { layout: current, strokes, direct }
    };
    Ok(text.chars().map(letter).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_everything_but_keys() {
        let plan = plan_writing("ž😀\r\n\t", 0).unwrap();
        let direct: Vec<_> = plan.iter().map(|l| l.direct).collect();
        assert_eq!(direct, [Some('ž'), Some('😀'), None, None]);
        assert_eq!((&plan[2].strokes, &plan[3].strokes), (&plain(28), &plain(15)));
        assert_eq!(plan_writing("a\u{7}b", 0), Err("\u{7}".into()));
    }
}
