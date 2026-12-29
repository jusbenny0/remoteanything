//! Record of who ran what. Typed text and command output are not stored.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

use remoteanything_protocol::local::LogEntry;

const MAX_BYTES: u64 = 2 * 1024 * 1024;

pub struct RunLog {
    path: PathBuf,
    lock: Mutex<()>,
}

impl RunLog {
    pub fn new(state: &std::path::Path) -> RunLog {
        RunLog { path: state.join("runs.jsonl"), lock: Mutex::new(()) }
    }

    pub fn add(&self, entry: &LogEntry) {
        let _guard = self.lock.lock().unwrap();
        if let Err(e) = self.append(entry) {
            tracing::error!("cannot write the log: {e}");
        }
    }

    fn append(&self, entry: &LogEntry) -> std::io::Result<()> {
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > MAX_BYTES) {
            std::fs::rename(&self.path, self.path.with_extension("old.jsonl"))?;
        }
        let mut line = serde_json::to_vec(entry)?;
        line.push(b'\n');
        std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&self.path)?.write_all(&line)
    }

    /// The newest entries, oldest first.
    pub fn tail(&self, limit: usize) -> Vec<LogEntry> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let mut entries: Vec<LogEntry> =
            text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(limit.min(1000)).collect();
        entries.reverse();
        entries
    }
}
