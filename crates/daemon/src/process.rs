//! Runs programs with a time limit and bounded output.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::error::Failure;

const MAX_OUTPUT: usize = 16 * 1024;

/// Kills everything the program started when dropped.
struct Group(Option<rustix::process::Pid>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        }
    }
}

/// Runs `argv` without a shell and returns what it printed.
pub async fn run(argv: &[&str], timeout: Duration) -> Result<String, Failure> {
    start(argv, timeout, MAX_OUTPUT, None).await
}

/// The same for a program that prints more. The rest above `max` is lost.
pub async fn run_long(argv: &[&str], timeout: Duration, max: usize) -> Result<String, Failure> {
    start(argv, timeout, max, None).await
}

/// The same with the value of a control in the environment.
pub async fn run_with(argv: &[&str], timeout: Duration, value: Option<&str>) -> Result<String, Failure> {
    start(argv, timeout, MAX_OUTPUT, value).await
}

async fn start(argv: &[&str], timeout: Duration, max: usize, value: Option<&str>) -> Result<String, Failure> {
    let (program, args) = argv.split_first().ok_or_else(|| Failure::bad_request("no program given"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    if let Some(value) = value {
        command.env("VALUE", value);
    }
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    let mut child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Failure::unavailable(format!("{program} is not installed")),
        _ => Failure::failed(format!("{program}: {e}")),
    })?;
    let group = Group(child.id().and_then(|id| rustix::process::Pid::from_raw(id as i32)));
    let (out, err) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
    let work = async { tokio::join!(read(out, max), read(err, MAX_OUTPUT), child.wait()) };
    let Ok((out, err, status)) = tokio::time::timeout(timeout, work).await else {
        drop(group);
        return Err(Failure::failed(format!("{program} was stopped after {} s", timeout.as_secs())));
    };
    // Finished by itself: whatever it left in the background may stay.
    std::mem::forget(group);
    let status = status?;
    if status.success() {
        Ok(out)
    } else {
        let reason = if err.trim().is_empty() { out } else { err };
        Err(Failure::failed(format!("{program} ended with {status}: {}", reason.trim())))
    }
}

/// Reads to the end but keeps only the beginning.
async fn read(mut pipe: impl AsyncRead + Unpin, max: usize) -> String {
    let (mut kept, mut buffer) = (Vec::new(), [0; 4096]);
    while let Ok(n @ 1..) = pipe.read(&mut buffer).await {
        kept.extend_from_slice(&buffer[..n.min(max - kept.len())]);
    }
    String::from_utf8_lossy(&kept).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    #[tokio::test]
    async fn output_and_failure() {
        assert_eq!(run(&["printf", "%s", "a; b $(c)"], LONG).await.unwrap(), "a; b $(c)");
        let e = run(&["sh", "-c", "echo broken >&2; exit 3"], LONG).await.unwrap_err();
        assert!(e.message.contains("broken") && e.message.contains('3'), "{e}");
        assert!(run(&["surely-not-installed"], LONG).await.is_err());
        let big = run(&["head", "-c", "100000", "/dev/zero"], LONG).await.unwrap();
        assert_eq!(big.len(), MAX_OUTPUT);
    }

    #[tokio::test]
    async fn a_timeout_kills_children_too() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("late");
        let script = format!("(sleep 1; touch {}) & wait", mark.display());
        assert!(run(&["sh", "-c", &script], Duration::from_millis(200)).await.is_err());
        tokio::time::sleep(Duration::from_millis(1300)).await;
        assert!(!mark.exists());
    }
}
