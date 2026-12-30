//! Key names used in `key.combo`, `key.event` and remotes.
//!
//! Names stand for Linux input event codes on a US keyboard. In a combination,
//! letters, digits and signs mean what they type, and the daemon looks up where
//! the layout has them: `ctrl+z` is right on QWERTZ, and `7` types a 7 where that
//! key needs Shift.

/// Input event code of a named key.
pub fn code(name: &str) -> Option<u16> {
    // Rows of the main block, in code order.
    const ROWS: [(u16, &str); 4] =
        [(2, "1234567890-="), (16, "qwertyuiop[]"), (30, "asdfghjkl;'`"), (44, "zxcvbnm,./")];
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return match c {
            '\\' => Some(43),
            ' ' => Some(57),
            _ => ROWS
                .iter()
                .find_map(|(first, row)| row.chars().position(|r| r == c).map(|i| first + i as u16)),
        };
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return match n {
            1..=10 => Some(58 + n),
            11..=12 => Some(76 + n),
            13..=24 => Some(170 + n),
            _ => None,
        };
    }
    Some(match name {
        "esc" | "escape" => 1,
        "backspace" => 14,
        "tab" => 15,
        "enter" | "return" => 28,
        "ctrl" | "control" => 29,
        "shift" => 42,
        "alt" => 56,
        "space" => 57,
        "capslock" => 58,
        "rightshift" => 54,
        "rightctrl" => 97,
        "print" => 99,
        "altgr" | "rightalt" => 100,
        "home" => 102,
        "up" => 103,
        "pageup" => 104,
        "left" => 105,
        "right" => 106,
        "end" => 107,
        "down" => 108,
        "pagedown" => 109,
        "insert" => 110,
        "delete" => 111,
        "pause" => 119,
        "meta" | "super" | "win" => 125,
        "menu" => 127,
        "mute" => 113,
        "volumedown" => 114,
        "volumeup" => 115,
        "nextsong" => 163,
        "playpause" => 164,
        "previoussong" => 165,
        "stopsong" => 166,
        "brightnessdown" => 224,
        "brightnessup" => 225,
        "plus" => 13,
        _ => return None,
    })
}

/// What a key of a digit or a sign types on a US keyboard, with or without Shift.
pub fn sign(name: &str, shift: bool) -> Option<char> {
    const PLAIN: &str = "`1234567890-=[]\\;',./";
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    if name == "plus" {
        return Some('+');
    }
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    let at = PLAIN.find(c)?;
    if shift { SHIFTED[at..].chars().next() } else { Some(c) }
}

/// Splits `Ctrl+Shift+T` into normalised, known key names. A `+` key is spelled `plus`.
pub fn parse_combo(combo: &str) -> Result<Vec<String>, String> {
    let keys: Vec<String> = combo.split('+').map(|k| k.trim().to_lowercase()).collect();
    if keys.len() > 6 {
        return Err("too many keys in one combination".into());
    }
    match keys.iter().find(|k| code(k).is_none()) {
        Some(k) => Err(format!("unknown key {k:?} in {combo:?}")),
        None => Ok(keys),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_linux_input_event_codes() {
        for (name, want) in [
            ("1", 2),
            ("0", 11),
            ("=", 13),
            ("q", 16),
            ("]", 27),
            ("a", 30),
            ("`", 41),
            ("\\", 43),
            ("z", 44),
            ("/", 53),
            ("f1", 59),
            ("f10", 68),
            ("f11", 87),
            ("f12", 88),
            ("f13", 183),
            ("meta", 125),
        ] {
            assert_eq!(code(name), Some(want), "{name}");
        }
        assert_eq!(code("f25"), None);
        assert_eq!(code("nope"), None);
        assert_eq!(code(""), None);
    }

    #[test]
    fn signs_of_a_us_keyboard() {
        let signs = [("3", false), ("3", true), ("=", true), (".", true), ("plus", false), ("/", true)];
        let typed: Vec<_> = signs.map(|(name, shift)| sign(name, shift).unwrap()).into();
        assert_eq!(typed, ['3', '#', '+', '>', '+', '?']);
        assert!(["a", "f1", "space", "", "é"].iter().all(|name| sign(name, true).is_none()));
    }

    #[test]
    fn combos() {
        assert_eq!(parse_combo("Ctrl + Shift+T").unwrap(), ["ctrl", "shift", "t"]);
        assert!(parse_combo("ctrl+").is_err());
        assert!(parse_combo("").is_err());
        assert!(parse_combo("ctrl+hyper").is_err());
    }
}
