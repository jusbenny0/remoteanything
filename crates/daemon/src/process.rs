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
    if let Some(value) = value {
        command.env("VALUE", value);
    }
    at_home(&mut command);
    let (mut child, group) = Group::spawn(&mut command).map_err(|e| not_started(program, &e))?;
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

/// The end of the agent. On Windows a thread waits for the output of each program
/// left in the background, and the agent must not wait for that thread.
pub fn end(runtime: tokio::runtime::Runtime) {
    #[cfg(windows)]
    runtime.shutdown_timeout(Duration::from_secs(1));
    #[cfg(not(windows))]
    drop(runtime);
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
    use std::io::{Read, Write};

    use tokio::io::AsyncWriteExt;

    use super::*;

    /// What `answering` is asked for.
    const PRINT: u8 = b'p';
    const LIVE: u8 = b'l';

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

    /// Runs one of the programs below, which are tests in name only.
    fn part(name: &str) -> [String; 5] {
        let me = std::env::current_exe().unwrap().to_str().unwrap().to_string();
        [me, "--ignored".into(), "--exact".into(), format!("process::tests::{name}"), "--nocapture".into()]
    }

    fn start_part(name: &str) -> std::process::Child {
        let [me, args @ ..] = part(name);
        std::process::Command::new(me).args(args).spawn().unwrap()
    }

    /// Answers as long as it runs, and prints something if it is asked to.
    #[test]
    #[ignore = "a program for other tests"]
    fn answering() {
        let Ok(port) = std::env::var("VALUE") else { return };
        let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        let mut asked = [0];
        while stream.read_exact(&mut asked).is_ok() {
            if asked == [PRINT] {
                // This would end it if nobody read any more.
                std::io::stdout().write_all(b"x\n").unwrap();
                std::io::stderr().write_all(b"x\n").unwrap();
            }
            stream.write_all(&asked).unwrap();
        }
    }

    #[test]
    #[ignore = "a program for other tests"]
    fn waiting_for_its_child() {
        if std::env::var_os("VALUE").is_some() {
            start_part("answering").wait().unwrap();
        }
    }

    #[test]
    #[ignore = "a program for other tests"]
    #[allow(clippy::zombie_processes, reason = "it ends right after that")]
    fn leaving_its_child() {
        if std::env::var_os("VALUE").is_some() {
            start_part("answering");
            println!("started");
        }
    }

    /// Starts something in both ways, as the agent does, and ends.
    #[test]
    #[ignore = "a program for other tests"]
    fn agent() {
        if std::env::var_os("VALUE").is_some() {
            let argv = part("leaving_its_child");
            let argv = argv.each_ref().map(String::as_str);
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                run(&argv, LONG).await.unwrap();
                hand_over(&argv, LONG).await.unwrap();
            });
            end(runtime);
        }
    }

    async fn listen() -> (tokio::net::TcpListener, String) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        (listener, port)
    }

    /// The next program that is `answering`, once it did so.
    async fn answered(listener: &tokio::net::TcpListener) -> tokio::net::TcpStream {
        let (mut stream, _) =
            tokio::time::timeout(LONG, listener.accept()).await.expect("it never ran").unwrap();
        assert!(does(&mut stream, LIVE).await);
        stream
    }

    /// The system closes the connection of a program that ended.
    async fn does(stream: &mut tokio::net::TcpStream, what: u8) -> bool {
        let mut byte = [0];
        let answer =
            async { stream.write_all(&[what]).await.is_ok() && stream.read_exact(&mut byte).await.is_ok() };
        tokio::time::timeout(LONG, answer).await.expect("it neither answers nor ends")
    }

    /// The program in the background keeps the pipes, and lives.
    #[tokio::test]
    async fn what_stays_in_the_background_lives() {
        let (listener, port) = listen().await;
        let argv = part("leaving_its_child");
        let printed = run_with(&argv.each_ref().map(String::as_str), LONG, Some(&port)).await.unwrap();
        assert!(printed.contains("started"), "{printed}");
        let mut stream = answered(&listener).await;
        assert!(does(&mut stream, PRINT).await && does(&mut stream, LIVE).await);
        assert!(hand_over(&["false"], LONG).await.is_err());
        let missing = hand_over(&["surely-not-installed"], LONG).await.unwrap_err();
        assert_eq!(missing.code, remoteanything_protocol::message::ErrorCode::Unavailable);
    }

    #[tokio::test]
    async fn what_was_started_outlives_the_agent() {
        let (listener, port) = listen().await;
        let [me, args @ ..] = part("agent");
        let mut agent = tokio::process::Command::new(me);
        agent.args(args).env("VALUE", port).stdout(Stdio::null()).stderr(Stdio::null());
        let mut agent = agent.spawn().unwrap();
        let mut both = [answered(&listener).await, answered(&listener).await];
        let ended = tokio::time::timeout(LONG, agent.wait()).await.expect("the agent waits for them");
        assert!(ended.unwrap().success());
        for stream in &mut both {
            assert!(does(stream, LIVE).await);
        }
    }

    #[tokio::test]
    async fn a_timeout_kills_children_too() {
        let (listener, port) = listen().await;
        let argv = part("waiting_for_its_child");
        let argv = argv.each_ref().map(String::as_str);
        let (result, mut stream) = tokio::join!(run_with(&argv, LONG, Some(&port)), answered(&listener));
        assert!(result.unwrap_err().message.contains("was stopped"));
        assert!(!does(&mut stream, LIVE).await);
    }
}
