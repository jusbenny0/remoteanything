//! Text of the clipboard on Wayland, through `wl-clipboard`. Reads only when
//! asked, and nothing of it is written to a log.

use std::process::Stdio;
use std::time::Duration;

use remoteanything_protocol::computer::Clipboard;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

use crate::error::Failure;
use crate::session;

/// Longest text that is sent.
const MAX_TEXT: usize = 512 * 1024;
/// The same text in a message, where some characters take six bytes.
const MAX_JSON: usize = 1000 * 1024;
const TIME: Duration = Duration::from_secs(3);
const TEXT: &str = "text/plain;charset=utf-8";
/// Password managers offer this next to a password.
const SECRET: &str = "x-kde-passwordManagerHint";

fn start(program: &str, args: &[&str]) -> Result<Child, Failure> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Failure::unavailable(format!("{program} of the package wl-clipboard: {e}")))
}

async fn in_time<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let late = |_| Failure::failed("the program that owns the clipboard does not answer");
    tokio::time::timeout(TIME, work).await.map_err(late)?
}

/// At most one byte more than may be sent. `None` if there is no such content.
async fn paste(args: &[&str]) -> Result<Option<Vec<u8>>, Failure> {
    in_time(async {
        let mut child = start("wl-paste", args)?;
        let (out, err) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let mut content = Vec::new();
        out.take(MAX_TEXT as u64 + 1).read_to_end(&mut content).await?;
        if content.len() > MAX_TEXT {
            return Ok(Some(content));
        }
        let mut reason = String::new();
        let _ = err.take(1000).read_to_string(&mut reason).await;
        if child.wait().await?.success() {
            Ok(Some(content))
        } else if reason.contains("connect to") || reason.contains("compositor") {
            Err(Failure::unavailable("the clipboard needs a Wayland desktop that shares it"))
        } else {
            Ok(None)
        }
    })
    .await
}

/// Whether there is a text that may be shown.
async fn is_open_text() -> Result<bool, Failure> {
    let types = paste(&["--list-types"]).await?.unwrap_or_default();
    let types = String::from_utf8_lossy(&types);
    let is_text = |t: &str| t.starts_with("text/plain") || matches!(t, "UTF8_STRING" | "STRING" | "TEXT");
    Ok(types.lines().any(is_text) && !types.lines().any(|t| t == SECRET))
}

pub async fn get() -> Result<Clipboard, Failure> {
    if session::is_locked().await? {
        return Err(Failure::unavailable("the computer is locked"));
    }
    if !is_open_text().await? {
        return Ok(Clipboard::default());
    }
    let content = paste(&["--no-newline", "--type", "text"]).await?;
    // A password may have replaced the text between the two.
    if !is_open_text().await? {
        return Ok(Clipboard::default());
    }
    Ok(match content {
        Some(c) if c.len() > MAX_TEXT => Clipboard { text: None, too_long: true },
        Some(c) => {
            let text = String::from_utf8_lossy(&c).into_owned();
            let too_long = serde_json::to_string(&text).map_or(true, |json| json.len() > MAX_JSON);
            Clipboard { text: (!too_long).then_some(text), too_long }
        }
        None => Clipboard::default(),
    })
}

pub async fn set(text: &str) -> Result<(), Failure> {
    // Leaves a process in the background that offers the text until something
    // else is copied.
    let args: &[&str] = if text.is_empty() { &["--clear"] } else { &["--type", TEXT] };
    in_time(async {
        let mut child = start("wl-copy", args)?;
        let mut input = child.stdin.take().expect("piped");
        // An early end shows in the status.
        let _ = input.write_all(text.as_bytes()).await;
        drop(input);
        if child.wait().await?.success() {
            Ok(())
        } else {
            Err(Failure::unavailable("the clipboard needs a Wayland desktop that shares it"))
        }
    })
    .await
}
