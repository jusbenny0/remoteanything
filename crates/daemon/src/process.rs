//! Runs programs with a time limit and bounded output.

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::Failure;
use crate::sys::process::{Group, separate, started, text};
use crate::sys::programs::home;

const MAX_OUTPUT: usize = 16 * 1024;
/// How long the last output may take once the program has ended.
const REST: Duration = Duration::from_millis(200);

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
    let mut command = started(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    separate(&mut command);
    if let Some(value) = value {
        command.env("VALUE", value);
    }
    at_home(&mut command);
    let mut child = command.spawn().map_err(|e| not_started(program, &e))?;
    let group = Group::of(&child);
    let out = Reading::new(child.stdout.take().expect("piped"), max);
    let err = Reading::new(child.stderr.take().expect("piped"), MAX_OUTPUT);
    let Ok(status) = tokio::time::timeout(timeout, child.wait()).await else {
        drop(group);
        return Err(Failure::failed(format!("{program} was stopped after {} s", timeout.as_secs())));
    };
    // Finished by itself: whatever it left in the background may stay.
    group.leave();
    let status = status?;
    let (out, err) = tokio::join!(out.finish(), err.finish());
    if status.success() {
        Ok(out)
    } else {
        let reason = if err.trim().is_empty() { out } else { err };
        Err(Failure::failed(format!("{program} ended with {status}: {}", reason.trim())))
    }
}

/// Starts something that hands an application over and ends. The application
/// inherits nothing that ends with this helper or with the agent.
pub async fn hand_over(argv: &[&str], timeout: Duration) -> Result<(), Failure> {
    let (program, args) = argv.split_first().ok_or_else(|| Failure::bad_request("no program given"))?;
    let mut command = started(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Only the helper itself, never its group: the application may be in it.
    command.kill_on_drop(true);
    separate(&mut command);
    at_home(&mut command);
    let mut child = command.spawn().map_err(|e| not_started(program, &e))?;
    match tokio::time::timeout(timeout, child.wait()).await {
        Ok(status) => match status? {
            s if s.success() => Ok(()),
            s => Err(Failure::failed(format!("{program} ended with {s}"))),
        },
        Err(_) => Err(Failure::failed(format!("{program} was stopped after {} s", timeout.as_secs()))),
    }
}

/// Without a home, where the agent is.
fn at_home(command: &mut tokio::process::Command) {
    let home = home();
    if !home.as_os_str().is_empty() {
        command.current_dir(home);
    }
}

fn not_started(program: &str, e: &std::io::Error) -> Failure {
    match e.kind() {
        std::io::ErrorKind::NotFound => Failure::unavailable(format!("{program} is not installed")),
        _ => Failure::failed(format!("{program}: {e}")),
    }
}

/// Reads a pipe to its end but keeps only the beginning. Programs left in the
/// background have the pipe too: it is read as long as they do, because writing
/// to a closed one would end them.
struct Reading {
    kept: Arc<Mutex<Vec<u8>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Reading {
    fn new(mut pipe: impl AsyncRead + Unpin + Send + 'static, max: usize) -> Reading {
        let kept: Arc<Mutex<Vec<u8>>> = Arc::default();
        let all = kept.clone();
        let task = tokio::spawn(async move {
            let mut buffer = [0; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut buffer).await {
                let mut kept = all.lock().unwrap();
                let room = max - kept.len();
                kept.extend_from_slice(&buffer[..n.min(room)]);
            }
        });
        Reading { kept, task }
    }

    async fn finish(self) -> String {
        let _ = tokio::time::timeout(REST, self.task).await;
        let kept = std::mem::take(&mut *self.kept.lock().unwrap());
        text(&kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that `sh` understands on every system.
    fn plain(path: &std::path::Path) -> String {
        path.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    }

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

    /// The program in the background keeps the pipes, and lives.
    #[tokio::test]
    async fn what_stays_in_the_background_lives() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("alive");
        // Writing would end it if nobody read any more.
        let script = format!("(sleep 1; echo x; echo x >&2; touch '{}') & echo started", plain(&mark));
        let argv = ["sh", "-c", &script];
        assert_eq!(run(&argv, Duration::from_millis(600)).await.unwrap(), "started\n");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(mark.exists());
        std::fs::remove_file(&mark).unwrap();
        hand_over(&argv, Duration::from_millis(600)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(mark.exists());
        assert!(hand_over(&["false"], LONG).await.is_err());
        let missing = hand_over(&["surely-not-installed"], LONG).await.unwrap_err();
        assert_eq!(missing.code, remoteanything_protocol::message::ErrorCode::Unavailable);
    }

    #[tokio::test]
    async fn a_timeout_kills_children_too() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("late");
        let script = format!("(sleep 1; touch '{}') & wait", plain(&mark));
        assert!(run(&["sh", "-c", &script], Duration::from_millis(200)).await.is_err());
        tokio::time::sleep(Duration::from_millis(1300)).await;
        assert!(!mark.exists());
    }
}
