//! Showing text from elsewhere so that a person sees what is really there.

/// Letters by classification, but drawn as nothing or as a gap. Newer Rust
/// escapes them by itself, older versions do not have to.
const BLANK: [char; 7] = ['\u{034f}', '\u{115f}', '\u{1160}', '\u{17b4}', '\u{17b5}', '\u{3164}', '\u{ffa0}'];

/// Writes control, invisible and direction changing characters as `\u{…}`.
/// Line breaks and tabs stay only if `lines` is set.
pub fn visible(text: &str, lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let keep = match c {
            '\n' | '\t' => lines,
            '\'' | '"' | '\\' => true,
            // A braille symbol without dots and a note without a head.
            '\u{2800}' | '\u{1d159}' => false,
            // Escapes everything that is not printable and marks that would
            // attach to another character.
            _ => !BLANK.contains(&c) && c.escape_debug().eq([c]),
        };
        if keep { out.push(c) } else { out.extend(c.escape_unicode()) }
    }
    out
}

/// One short line for the journal, whatever a stranger sent.
pub fn brief(text: &str) -> String {
    const MAX: usize = 200;
    let mut out = visible(&text.chars().take(MAX).collect::<String>(), false);
    if text.chars().nth(MAX).is_some() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_become_visible() {
        for c in [
            '\u{1b}',
            '\r',
            '\u{7f}',
            '\u{9b}',
            '\u{a0}',
            '\u{ad}',
            '\u{200b}',
            '\u{200d}',
            '\u{200e}',
            '\u{202e}',
            '\u{2028}',
            '\u{2066}',
            '\u{2069}',
            '\u{feff}',
            '\u{fe0f}',
            '\u{3164}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{ffa0}',
            '\u{1d159}',
            '\u{2800}',
            '\u{e0041}',
            '\u{61c}',
            '\u{180e}',
            '\u{34f}',
            '\u{e000}',
        ] {
            let shown = visible(&format!("a{c}b"), true);
            assert_eq!(shown, format!("a\\u{{{:x}}}b", c as u32));
        }
    }

    #[test]
    fn ordinary_text_stays() {
        let text = "Příliš žluťoučký \"kůň\" \\ 'x' €→😀\n\tкот 猫";
        assert_eq!(visible(text, true), text);
        assert_eq!(visible("a\n\tb", false), "a\\u{a}\\u{9}b");
    }
}
