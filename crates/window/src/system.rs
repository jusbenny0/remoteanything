//! Starting the agent, the way the installation did it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;

/// Where this program lies, and `name` next to it, also after an update: a
/// package puts a new file there, `install.sh` a link to the newest version.
/// `main` asks first, because the system forgets it when the file is replaced.
pub fn own() -> Result<&'static Path> {
    static OWN: OnceLock<PathBuf> = OnceLock::new();
    if let Some(own) = OWN.get() {
        return Ok(own);
    }
    let own = std::env::current_exe()?;
    Ok(OWN.get_or_init(|| lasting(&own).unwrap_or(own)))
}

/// `PREFIX/bin/NAME` for `PREFIX/lib/remoteanything/VERSION/bin/NAME`.
fn lasting(program: &Path) -> Option<PathBuf> {
    let versions = program.parent()?.parent()?.parent()?;
    let prefix = versions.ends_with("lib/remoteanything").then(|| versions.ancestors().nth(2))??;
    let link = prefix.join("bin").join(program.file_name()?);
    link.exists().then_some(link)
}

/// Goes on as the version that lies there now, if it is another one. The process
/// stays the same, so systemd notices nothing. Also after going back.
#[cfg(target_os = "linux")]
pub fn renew() {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::CommandExt;
    let file = |path: &Path| std::fs::metadata(path).map(|m| (m.dev(), m.ino())).ok();
    let Ok(own) = own() else { return };
    let (runs, lies) = (file(Path::new("/proc/self/exe")), file(own));
    if runs.is_some() && lies.is_some() && runs != lies {
        // Returns only if that did not work. Then this one stays.
        let problem = std::process::Command::new(own).args(std::env::args_os().skip(1)).exec();
        eprintln!("remoteanything: cannot start the new version: {problem}");
    }
}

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
    let own = own()?;
    let start = |name: &str, arguments: &[&str]| {
        let mut command = std::process::Command::new(own.with_file_name(name));
        command.args(arguments).creation_flags(CREATE_NO_WINDOW).spawn().map(drop)
    };
    start("remoteanythingd.exe", &[])?;
    // Ends by itself if there is one already.
    let _ = start("remoteanything.exe", &["--tray"]);
    Ok(())
}

/// Open the Windows page with the current connection and its Properties button.
#[cfg(windows)]
pub fn open_network_settings() -> Result<()> {
    use anyhow::Context;
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", "ms-settings:network-status"])
        .spawn()
        .map(drop)
        .context("cannot open Windows network settings")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_reached_through_the_link_that_stays() {
        let dir = tempfile::tempdir().unwrap();
        let version = dir.path().join("lib/remoteanything/0.3.0.abc/bin");
        std::fs::create_dir_all(&version).unwrap();
        let program = version.join("remoteanything");
        assert_eq!(lasting(&program), None, "there is no link");
        let link = dir.path().join("bin/remoteanything");
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        std::fs::write(&link, "").unwrap();
        assert_eq!(lasting(&program), Some(link));
        assert_eq!(lasting(Path::new("/usr/bin/remoteanything")), None);
    }
}
