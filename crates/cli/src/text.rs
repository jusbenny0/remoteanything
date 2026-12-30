//! Showing text from elsewhere so that a person sees what is really there.

use remoteanything_protocol::local::LogEntry;
pub use remoteanything_protocol::text::visible;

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
}
