//! Starting the agent, the way the installation did it.

use anyhow::Result;

#[cfg(target_os = "linux")]
pub async fn start() -> Result<()> {
    use anyhow::{Context, bail};
    // Both also start at every login from now on. Without a tray, or without its
    // unit in a build of one's own, the agent is what counts.
    let run = async |units: &[&str]| {
        let mut command = tokio::process::Command::new("systemctl");
        command.args(["--user", "--quiet", "enable", "--now"]).args(units).stdin(std::process::Stdio::null());
        command.output().await.context("cannot start systemctl")
    };
    let output = run(&["remoteanything.service"]).await?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        bail!("{}", if text.is_empty() { "the agent cannot be started" } else { &text });
    }
    let _ = run(&["remoteanything-tray.service"]).await;
    Ok(())
}

/// The programs lie next to each other. The entry that starts them at login
/// belongs to the installer.
#[cfg(windows)]
pub async fn start() -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let own = std::env::current_exe()?;
    let start = |name: &str, arguments: &[&str]| {
        let mut command = std::process::Command::new(own.with_file_name(name));
        command.args(arguments).creation_flags(CREATE_NO_WINDOW).spawn().map(drop)
    };
    start("remoteanythingd.exe", &[])?;
    // Ends by itself if there is one already.
    let _ = start("remoteanything.exe", &["--tray"]);
    Ok(())
}
