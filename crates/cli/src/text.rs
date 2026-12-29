//! Showing text from elsewhere so that a person sees what is really there.

use remoteanything_protocol::local::LogEntry;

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

/// What a person reads before allowing a remote to run.
pub fn preview(toml: &str, permissions: &[&str], watched: &[String]) -> String {
    let mut out = format!("{}\n--- permissions: {}\n", visible(toml, true), permissions.join(", "));
    for path in watched {
        out += &format!("--- also runs, read it too: {}\n", visible(path, false));
    }
    out
}

/// One line of `ractl log`.
pub fn log_line(e: &LogEntry, now: u64) -> String {
    let result = if e.ok { "ok" } else { "FAILED" };
    let what = visible(&format!("{}  {}  {}", e.actor, e.target, e.detail), false);
    format!("{:>7} s ago  {result:<6}  {what}", now.saturating_sub(e.time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_hides_nothing() {
        let text = preview("run = \"a\u{202e}b\"\n", &["command"], &["/x\u{200b}\n/y".into()]);
        assert_eq!(
            text,
            "run = \"a\\u{202e}b\"\n\n--- permissions: command\n--- also runs, read it too: /x\\u{200b}\\u{a}/y\n"
        );
    }

    #[test]
    fn a_log_entry_cannot_control_the_terminal() {
        let evil = "\u{1b}[2J\n\r";
        let entry = LogEntry {
            time: 5,
            actor: evil.into(),
            target: evil.into(),
            detail: evil.into(),
            ok: true,
            duration_ms: 1,
        };
        let line = log_line(&entry, 7);
        assert!(!line.contains(char::is_control), "{line:?}");
        assert_eq!(line.matches("\\u{1b}[2J").count(), 3);
    }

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
