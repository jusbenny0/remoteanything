//! Newer versions of the agent.
//!
//! Once a day the agent asks for the newest release. It never installs one by
//! itself: a device with the permission `update` has to ask, and cannot say
//! what or from where. The description of a release has its version and the sum
//! of the archive, and is signed with a key that GitHub does not have. The agent
//! downloads the archive only if the signature is right, compares its sum and
//! version, and starts a helper outside of its own service. That one runs
//! `install.sh` of the new version, restarts the service and goes back to the
//! old version unless the new one answers.
//!
//! `install.sh` keeps each version in a directory of its own and `current`
//! leads to one of them, so all programs change in one step.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use remoteanything_protocol::computer::{FailedUpdate, Release, Update};
use remoteanything_protocol::local::{HostRequest, LocalReply, Status};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::sync::OnceCell;
use tokio::time::{sleep, timeout};

use crate::error::Failure;
use crate::files::{self, Dirs};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASE: &str = "https://github.com/jusbenny0/remoteanything/releases/latest/download";
const ARCHIVE: &str = "remoteanything-x86_64-linux.tar.gz";
/// Describes the archive, see `scripts/release.sh`.
const MANIFEST: &str = "remoteanything-x86_64-linux.json";
/// Ed25519 signature of all bytes of the description, 64 bytes.
const SIGNATURE: &str = "remoteanything-x86_64-linux.json.sig";
/// Public keys, one of which has to have signed a release. The second place is
/// for a new key, so that both work while agents change to it.
/// `scripts/sign-release.sh` reads this.
const KEYS: [&str; 2] = [
    "spVK3eTUZ4nSfehA1YjSYUo3IreuZHPFur4+hCUit64=",
    "", // empty
];
/// Only tests use another release, on this computer. Whoever can set this for
/// the service can also replace the program.
const VARIABLE: &str = "REMOTEANYTHING_RELEASE";
const UNIT: &str = "remoteanything.service";

const DAY: u64 = 24 * 3600;
const MAX_MANIFEST: u64 = 16 * 1024;
const MAX_ARCHIVE: u64 = 200 * 1024 * 1024;
const DOWNLOAD_TIME: Duration = Duration::from_secs(20 * 60);
const INSTALL_TIME: Duration = Duration::from_secs(120);
/// How long the new version may take to answer, and then has to last.
const START_TIME: Duration = Duration::from_secs(45);
const STEADY: Duration = Duration::from_secs(5);

/// How far `remoteanything-setup` of this version goes. A person has to run it
/// again when the number grows.
fn setup_level() -> u32 {
    let script = include_str!("../../../packaging/remoteanything-setup");
    let level = script.lines().find_map(|line| line.strip_prefix("level="));
    level.and_then(|l| l.parse().ok()).expect("tests look at it")
}

/// Such as `1.2.3`, nothing else.
fn parse(version: &str) -> Option<[u32; 3]> {
    let part = |p: &str| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten();
    let parts: Option<Vec<u32>> = version.split('.').map(part).collect();
    parts?.try_into().ok()
}

fn is_newer(version: &str) -> bool {
    parse(version).is_some_and(|v| Some(v) > parse(VERSION))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Manifest {
    version: String,
    sha256: String,
    /// `level` of its `remoteanything-setup`.
    setup: u32,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    checked: Option<u64>,
    newest: Option<Manifest>,
    /// Setup of the version before an update. Without one, installing has
    /// taken care of it.
    setup_done: Option<u32>,
}

pub struct Updates {
    on: bool,
    release: String,
    dirs: Dirs,
    root: Option<PathBuf>,
    known: Mutex<Known>,
    installing: Mutex<bool>,
    place: OnceCell<Option<Place>>,
}

impl Updates {
    pub fn new(dirs: &Dirs, on: bool) -> Result<Updates> {
        let known = match files::read_optional(&dirs.state.join("update.json"))? {
            // Only a memory of what can be asked again.
            Some(b) => serde_json::from_slice(&b).unwrap_or_default(),
            None => Known::default(),
        };
        let release = std::env::var(VARIABLE).ok().filter(|url| url.starts_with("http://127.0.0.1:"));
        Ok(Updates {
            on: on && cfg!(target_arch = "x86_64"),
            release: release.unwrap_or_else(|| RELEASE.into()),
            dirs: dirs.clone(),
            root: None,
            known: Mutex::new(known),
            installing: Mutex::new(false),
            place: OnceCell::new(),
        })
    }

    /// The directory given with `--root`, for the helper.
    pub fn with_root(mut self, root: Option<PathBuf>) -> Updates {
        self.root = root;
        self
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Looks for a new release once a day, for as long as the agent runs.
    pub async fn watch(&self) {
        if !self.on {
            return std::future::pending().await;
        }
        // Not in the rush of the login. Hourly, because the clock of a computer
        // that sleeps does not go on, and again when there was no connection.
        let mut wait = Duration::from_secs(60);
        loop {
            sleep(wait).await;
            wait = Duration::from_secs(3600);
            if is_due(self.known.lock().unwrap().checked, files::unix_time())
                && let Err(e) = self.look().await
            {
                tracing::info!("cannot look for a new version: {e:#}");
            }
        }
    }

    async fn look(&self) -> Result<Option<Manifest>> {
        let url = format!("{}/{MANIFEST}", self.release);
        let local = self.release != RELEASE;
        let signature = format!("{}/{SIGNATURE}", self.release);
        let fetch = move || described(&url, &signature, local);
        let answer = tokio::task::spawn_blocking(fetch).await??;
        // One that is not right counts as looked for, or it would be every hour.
        let newest = answer.map(|(bytes, signature)| manifest(&bytes, &signature, &KEYS)).transpose();
        let newest = newest.map(|m| m.filter(|m| is_newer(&m.version)));
        let known = newest.as_ref().ok().cloned().flatten();
        self.remember(|k| (k.checked, k.newest) = (Some(files::unix_time()), known))?;
        newest
    }

    fn remember(&self, edit: impl FnOnce(&mut Known)) -> Result<()> {
        let mut known = self.known.lock().unwrap();
        edit(&mut known);
        files::write_private(&self.dirs.state.join("update.json"), &serde_json::to_vec_pretty(&*known)?)
    }

    /// The last level of `remoteanything-setup` that was carried out.
    fn setup_done(&self) -> u32 {
        let noted = std::fs::read_to_string(self.dirs.state.join("setup")).ok();
        let noted = noted.and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        self.known.lock().unwrap().setup_done.unwrap_or_else(setup_level).max(noted)
    }

    fn need_on(&self) -> Result<(), Failure> {
        if self.on { Ok(()) } else { Err(Failure::unavailable("updates are off on this computer")) }
    }

    async fn place(&self) -> Option<&Place> {
        self.place.get_or_init(Place::find).await.as_ref()
    }

    pub async fn get(&self) -> Result<Update, Failure> {
        self.need_on()?;
        let possible = self.place().await.is_some();
        let done = self.setup_done();
        let known = self.known.lock().unwrap().clone();
        // Of an older program, if this one was installed by hand.
        let newest = known.newest.filter(|m| is_newer(&m.version));
        let failed = std::fs::read(self.dirs.state.join("update-failed.json")).ok();
        Ok(Update {
            version: VERSION.into(),
            available: newest.map(|m| Release { version: m.version, setup: m.setup > done }),
            possible,
            installing: *self.installing.lock().unwrap(),
            setup: setup_level() > done,
            checked: known.checked,
            failed: failed.and_then(|b| serde_json::from_slice(&b).ok()),
        })
    }

    /// Starts the update and returns at once.
    pub async fn install(self: &Arc<Self>) -> Result<Update, Failure> {
        self.need_on()?;
        let Some(place) = self.place().await.cloned() else {
            let text = "this copy of the agent cannot update itself, run install.sh on the computer";
            return Err(Failure::unavailable(text));
        };
        {
            let mut installing = self.installing.lock().unwrap();
            if *installing {
                return Err(Failure::unavailable("an update is in progress"));
            }
            *installing = true;
        }
        let updates = self.clone();
        // Not tied to the connection: a phone that goes away does not stop it.
        tokio::spawn(async move {
            let mut version = String::new();
            let result = updates.replace(&place, &mut version).await;
            let _ = std::fs::remove_dir_all(place.staged());
            if let Err(e) = result {
                tracing::warn!("the update failed: {e:#}");
                note_failure(&updates.dirs, &version, &format!("{e:#}"));
            }
            *updates.installing.lock().unwrap() = false;
        });
        self.get().await
    }

    /// Normally ends with this process.
    async fn replace(&self, place: &Place, version: &mut String) -> Result<()> {
        let _ = std::fs::remove_file(self.dirs.state.join("update-failed.json"));
        let newest = self.look().await.context("cannot look for the new version")?;
        let newest = newest.context("there is no newer version")?;
        version.clone_from(&newest.version);
        tracing::info!("updating from {VERSION} to {version}");
        let (url, local) = (format!("{}/{ARCHIVE}", self.release), self.release != RELEASE);
        let (staged, wanted) = (place.staged(), newest.clone());
        tokio::task::spawn_blocking(move || unpack(&url, local, &wanted, &staged)).await??;
        let done = self.setup_done();
        self.remember(|k| k.setup_done = Some(done))?;

        // The helper restarts this service, so it must not be part of it.
        let mut command = Command::new("systemd-run");
        command.args(["--user", "--wait", "--collect", "--quiet", "--unit=remoteanything-update"]);
        for name in ["PATH", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"] {
            if std::env::var_os(name).is_some() {
                command.arg(format!("--setenv={name}"));
            }
        }
        command.arg("--").arg(place.program(&place.name)).args(["--replace-by", version]);
        if let Some(root) = &self.root {
            command.arg("--root").arg(root);
        }
        let status = command.stdin(Stdio::null()).status().await.context("cannot start systemd-run")?;
        // It has noted the reason, unless it did not even start.
        if !status.success() && !self.dirs.state.join("update-failed.json").exists() {
            bail!("the helper for the update failed");
        }
        Ok(())
    }
}

/// Also after the clock was set back.
fn is_due(checked: Option<u64>, now: u64) -> bool {
    checked.is_none_or(|checked| checked > now || now - checked >= DAY)
}

fn note_failure(dirs: &Dirs, version: &str, message: &str) {
    let message = message.chars().take(300).collect();
    let failed = FailedUpdate { version: version.into(), message, at: files::unix_time() };
    let bytes = serde_json::to_vec_pretty(&failed).expect("plain data");
    if let Err(e) = files::write_private(&dirs.state.join("update-failed.json"), &bytes) {
        tracing::warn!("cannot note the failed update: {e:#}");
    }
}

fn agent(local: bool, time: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(!local)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(time))
        // GitHub keeps the files elsewhere.
        .max_redirects(5)
        .user_agent("remoteanything")
        .build()
        .into()
}

/// The description of the newest release and its signature, which is empty when
/// there is none. `None` for a release from before there was a description.
fn described(url: &str, signature: &str, local: bool) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
    let get = |url: &str| -> Result<Option<Vec<u8>>> {
        let mut answer = match agent(local, Duration::from_secs(60)).get(url).call() {
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            answer => answer?,
        };
        let mut bytes = Vec::new();
        answer.body_mut().as_reader().take(MAX_MANIFEST).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    };
    let Some(description) = get(url)? else { return Ok(None) };
    Ok(Some((description, get(signature)?.unwrap_or_default())))
}

/// Reads a description, after its signature turned out to be right.
fn manifest(bytes: &[u8], signature: &[u8], keys: &[&str]) -> Result<Manifest> {
    ensure!(!signature.is_empty(), "the release is not signed");
    let signature = Signature::from_slice(signature).context("the signature of the release is damaged")?;
    let is_right = |key: &&str| {
        let key = STANDARD.decode(key).ok().and_then(|key| <[u8; 32]>::try_from(key).ok());
        let key = key.and_then(|key| VerifyingKey::from_bytes(&key).ok());
        key.is_some_and(|key| key.verify_strict(bytes, &signature).is_ok())
    };
    ensure!(keys.iter().any(is_right), "the signature of the release is not right");
    let manifest: Manifest =
        serde_json::from_slice(bytes).context("the description of the release is damaged")?;
    // The version becomes part of messages and of a command.
    ensure!(parse(&manifest.version).is_some(), "the version of the release is not a number");
    Ok(manifest)
}

/// Downloads the archive and unpacks it, if it is the one in the manifest.
fn unpack(url: &str, local: bool, wanted: &Manifest, staged: &Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(staged);
    std::fs::create_dir(staged).with_context(|| format!("cannot create {}", staged.display()))?;
    let path = staged.join(ARCHIVE);
    let mut file = std::fs::File::create(&path)?;
    let mut answer = agent(local, DOWNLOAD_TIME).get(url).call().context("the download failed")?;
    let mut body = answer.body_mut().as_reader().take(MAX_ARCHIVE + 1);
    let (mut sum, mut length, mut buffer) = (Sha256::new(), 0, vec![0; 64 * 1024]);
    loop {
        let read = body.read(&mut buffer).context("the download failed")?;
        if read == 0 {
            break;
        }
        length += read as u64;
        ensure!(length <= MAX_ARCHIVE, "the download is too large");
        sum.update(&buffer[..read]);
        file.write_all(&buffer[..read]).context("the download cannot be stored")?;
    }
    drop(file);
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(sum == wanted.sha256, "the download is damaged, its checksum does not fit");
    let mut tar = std::process::Command::new("tar");
    tar.arg("-xzf").arg(&path).arg("-C").arg(staged).args(["--no-same-owner", "--no-same-permissions"]);
    ensure!(tar.status().context("cannot start tar")?.success(), "the download cannot be unpacked");
    std::fs::remove_file(&path)?;
    // Also shows that it runs here at all.
    let program = staged.join("remoteanything/bin/remoteanythingd");
    let said = std::process::Command::new(program).arg("--version").output();
    let said = said.context("the new version does not run here")?;
    let said = String::from_utf8_lossy(&said.stdout).trim().to_string();
    ensure!(said == format!("remoteanythingd {}", wanted.version), "the download holds another version");
    ensure!(is_newer(&wanted.version), "there is no newer version");
    Ok(())
}

/// Where `install.sh` put the version that runs:
/// `PREFIX/lib/remoteanything/NAME/bin/remoteanythingd`.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    prefix: PathBuf,
    name: String,
}

impl Place {
    fn of(program: &Path) -> Option<Place> {
        let version = program.parent().filter(|bin| bin.ends_with("bin"))?.parent()?;
        let prefix =
            version.parent().filter(|lib| lib.ends_with("lib/remoteanything"))?.parent()?.parent()?;
        let place = Place { prefix: prefix.into(), name: version.file_name()?.to_str()?.into() };
        (place.current()? == place.name).then_some(place)
    }

    /// Only if this process is the service, which can be restarted.
    async fn find() -> Option<Place> {
        let place = Place::of(&std::env::current_exe().ok()?)?;
        let mut command = Command::new("systemctl");
        command.args(["--user", "show", "--property=MainPID", "--value", UNIT]);
        let said = timeout(Duration::from_secs(10), command.output()).await.ok()?.ok()?;
        let is_service = String::from_utf8_lossy(&said.stdout).trim() == std::process::id().to_string();
        is_service.then_some(place)
    }

    fn lib(&self) -> PathBuf {
        self.prefix.join("lib/remoteanything")
    }

    fn staged(&self) -> PathBuf {
        self.lib().join(".download")
    }

    fn program(&self, name: &str) -> PathBuf {
        self.lib().join(name).join("bin/remoteanythingd")
    }

    /// The version that `current` leads to.
    fn current(&self) -> Option<String> {
        std::fs::read_link(self.lib().join("current")).ok()?.to_str().map(str::to_string)
    }

    fn switch(&self, name: &str) -> Result<()> {
        let new = self.lib().join(".current");
        let _ = std::fs::remove_file(&new);
        std::os::unix::fs::symlink(name, &new)?;
        Ok(std::fs::rename(new, self.lib().join("current"))?)
    }
}

/// The helper: installs the version that was unpacked, and goes back if that
/// does not work. Runs as the old version, which stays on the disk.
pub async fn replace_by(version: &str, dirs: &Dirs) -> Result<()> {
    let result = async {
        let place = Place::of(&std::env::current_exe()?).context("this is not an installed version")?;
        let unit = unit_file()?;
        let before = std::fs::read(&unit).with_context(|| format!("cannot read {}", unit.display()))?;
        let listened = status(dirs).await.is_ok_and(|s| !s.listening.is_empty());
        let changed = change(&place, version, listened, dirs).await;
        // The agent that downloaded it is gone when all went well.
        let _ = std::fs::remove_dir_all(place.staged());
        let Err(problem) = changed else { return Ok(()) };
        tracing::warn!("version {version} does not work, going back to {VERSION}: {problem:#}");
        let back = async {
            place.switch(&place.name)?;
            files::write_private(&unit, &before)?;
            restart().await?;
            works(VERSION, listened, dirs).await
        };
        match back.await {
            Ok(()) => Err(problem.context("the version from before runs again")),
            Err(e) => {
                tracing::error!("the version from before does not work either: {e:#}");
                Err(problem.context("the version from before did not start again"))
            }
        }
    }
    .await;
    if let Err(e) = &result {
        note_failure(dirs, version, &format!("{e:#}"));
    }
    result
}

async fn change(place: &Place, version: &str, listened: bool, dirs: &Dirs) -> Result<()> {
    let mut install = Command::new("sh");
    install.arg(place.staged().join("remoteanything/install.sh"));
    install.arg("--prefix").arg(&place.prefix).arg("--no-start").stdin(Stdio::null()).kill_on_drop(true);
    let status = timeout(INSTALL_TIME, install.status()).await.context("installing took too long")??;
    ensure!(status.success(), "the new version could not be installed");
    restart().await?;
    works(version, listened, dirs).await
}

async fn restart() -> Result<()> {
    // `reset-failed`, because a version that crashed often may not start again.
    for args in [&["daemon-reload"][..], &["reset-failed", UNIT], &["restart", UNIT]] {
        let mut command = Command::new("systemctl");
        command.arg("--user").args(args).stdin(Stdio::null());
        let status = timeout(INSTALL_TIME, command.status()).await.context("systemctl took too long")??;
        ensure!(status.success() || args[0] == "reset-failed", "the service did not start");
    }
    Ok(())
}

/// Waits until the agent answers as this version, listens if it did so before,
/// and is still the same after a while.
async fn works(version: &str, listened: bool, dirs: &Dirs) -> Result<()> {
    let good = async || {
        status(dirs).await.is_ok_and(|s| s.version == version && (!listened || !s.listening.is_empty()))
    };
    let pid = async || {
        let mut command = Command::new("systemctl");
        command.args(["--user", "show", "--property=MainPID", "--value", UNIT]);
        command.output().await.map(|o| o.stdout).unwrap_or_default()
    };
    let end = Instant::now() + START_TIME;
    while Instant::now() < end {
        if good().await {
            let first = pid().await;
            sleep(STEADY).await;
            if good().await && pid().await == first {
                return Ok(());
            }
        }
        sleep(Duration::from_millis(500)).await;
    }
    bail!("version {version} did not answer")
}

async fn status(dirs: &Dirs) -> Result<Status> {
    let ask = async {
        let (read, mut write) = UnixStream::connect(dirs.host_socket()).await?.into_split();
        write.write_all(format!("{}\n", serde_json::to_string(&HostRequest::Status)?).as_bytes()).await?;
        let mut line = String::new();
        BufReader::new(read).read_line(&mut line).await?;
        match serde_json::from_str(&line)? {
            LocalReply::Status(status) => Ok(status),
            _ => bail!("unexpected answer"),
        }
    };
    timeout(Duration::from_secs(5), ask).await?
}

/// Where `install.sh` writes it.
fn unit_file() -> Result<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|c| !c.is_empty()).map(PathBuf::from);
    let config = match config {
        Some(config) => config,
        None => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".config"),
    };
    Ok(config.join("systemd/user").join(UNIT))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    #[test]
    fn only_a_higher_number_is_newer() {
        let [major, minor, patch] = parse(VERSION).unwrap();
        assert!(
            is_newer(&format!("{major}.{minor}.{}", patch + 1)) && is_newer(&format!("{}.0.0", major + 1))
        );
        assert!(!is_newer(VERSION) && !is_newer("0.0.1"));
        assert!(parse("0.10.0") > parse("0.9.9"));
        for odd in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "v1.2.3",
            "9.9.9-rc1",
            "+9.9.9",
            "9..9",
            "9.9.99999999999",
            "9.9.9\n",
        ] {
            assert!(!is_newer(odd), "{odd}");
        }
    }

    #[test]
    fn asks_once_a_day() {
        assert!(is_due(None, 5) && is_due(Some(9), 5));
        assert!(!is_due(Some(1000), 1000 + DAY - 1) && is_due(Some(1000), 1000 + DAY));
    }

    #[test]
    fn only_an_installed_version_has_a_place() {
        let dir = tempfile::tempdir().unwrap();
        let place = Place { prefix: dir.path().into(), name: "0.2.0.x".into() };
        std::fs::create_dir_all(place.lib().join("0.2.0.x/bin")).unwrap();
        let program = place.program("0.2.0.x");
        assert_eq!(Place::of(&program), None, "nothing says that it is the one in use");
        place.switch("0.2.0.x").unwrap();
        assert_eq!(Place::of(&program), Some(place.clone()));
        place.switch("0.3.0.y").unwrap();
        assert_eq!(Place::of(&program), None);
        assert_eq!(Place::of(Path::new("/usr/bin/remoteanythingd")), None);
    }

    /// Answers every request with this, on this computer.
    fn serve(status: &'static str, body: Vec<u8>) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                lines.map_while(Result::ok).take_while(|l| !l.is_empty()).for_each(drop);
                let head = format!(
                    "HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), &body].concat());
            }
        });
        url
    }

    fn signed(bytes: &[u8], seed: u8) -> (String, Vec<u8>) {
        let key = SigningKey::from_bytes(&[seed; 32]);
        (STANDARD.encode(key.verifying_key().as_bytes()), key.sign(bytes).to_vec())
    }

    #[test]
    fn a_description_is_fetched_with_its_signature() {
        let there = serve("200 OK", b"x".to_vec());
        let missing = serve("404 Not Found", vec![]);
        assert_eq!(described(&there, &there, true).unwrap(), Some((b"x".to_vec(), b"x".to_vec())));
        assert_eq!(described(&there, &missing, true).unwrap(), Some((b"x".to_vec(), vec![])));
        assert_eq!(described(&missing, &there, true).unwrap(), None);
        assert!(described(&there, &there, false).is_err(), "without HTTPS only in tests");
        let broken = serve("500 Oh", vec![]);
        assert!(described(&broken, &there, true).is_err() && described(&there, &broken, true).is_err());
    }

    #[test]
    fn only_a_signed_release_counts() {
        let good = Manifest { version: "9.0.0".into(), sha256: "ab".into(), setup: 1 };
        let bytes = serde_json::to_vec(&good).unwrap();
        let (key, signature) = signed(&bytes, 1);
        let says = |bytes: &[u8], signature: &[u8], keys: &[&str]| {
            manifest(bytes, signature, keys).unwrap_err().to_string()
        };
        assert_eq!(manifest(&bytes, &signature, &[&key, ""]).unwrap(), good);
        assert_eq!(manifest(&bytes, &signature, &["", &key]).unwrap(), good, "the second key");

        assert!(says(&bytes, &[], &[&key]).contains("not signed"));
        assert!(says(&bytes, &signature[1..], &[&key]).contains("damaged"));
        let mut damaged = signature.clone();
        damaged[7] ^= 1;
        assert!(says(&bytes, &damaged, &[&key]).contains("not right"));
        let (_, foreign) = signed(&bytes, 2);
        assert!(says(&bytes, &foreign, &[&key]).contains("not right"));
        // Everything in it is covered.
        for (from, to) in [("9.0.0", "9.0.1"), ("\"ab\"", "\"ac\""), (":1", ":0")] {
            let other = String::from_utf8(bytes.clone()).unwrap().replace(from, to);
            assert_ne!(other.as_bytes(), bytes);
            assert!(says(other.as_bytes(), &signature, &[&key]).contains("not right"));
        }
        // An empty place is no key.
        for signature in [&signature, &vec![0; 64]] {
            assert!(says(&bytes, signature, &["", ""]).contains("not right"));
        }
        let odd = br#"{"version": "9.0.0 --root /", "sha256": "", "setup": 1}"#;
        let (key, signature) = signed(odd, 1);
        assert!(says(odd, &signature, &[&key]).contains("not a number"));
    }

    #[test]
    fn the_keys_in_the_program_are_keys() {
        assert!(!KEYS[0].is_empty());
        for key in KEYS.iter().filter(|key| !key.is_empty()) {
            let key: [u8; 32] = STANDARD.decode(key).unwrap().try_into().unwrap();
            assert!(!VerifyingKey::from_bytes(&key).unwrap().is_weak());
        }
    }

    #[test]
    fn the_archive_has_to_be_the_one_described() {
        let dir = tempfile::tempdir().unwrap();
        let archive = |said: &str| {
            let bin = dir.path().join("remoteanything/bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("remoteanythingd"), format!("#!/bin/sh\necho remoteanythingd {said}\n"))
                .unwrap();
            let make = "chmod +x remoteanything/bin/* && tar -czf a remoteanything";
            assert!(
                std::process::Command::new("sh")
                    .current_dir(&dir)
                    .args(["-c", make])
                    .status()
                    .unwrap()
                    .success()
            );
            std::fs::read(dir.path().join("a")).unwrap()
        };
        let staged = dir.path().join("staged");
        let described = |bytes: &[u8]| Manifest {
            version: "9.0.0".into(),
            sha256: crate::remotes::hash(bytes),
            setup: 1,
        };
        let good = archive("9.0.0");
        unpack(&serve("200 OK", good.clone()), true, &described(&good), &staged).unwrap();
        assert!(staged.join("remoteanything/bin/remoteanythingd").exists());
        let says = |bytes: Vec<u8>, wanted: &Manifest| {
            unpack(&serve("200 OK", bytes), true, wanted, &staged).unwrap_err().to_string()
        };
        assert!(says(good[..good.len() - 1].to_vec(), &described(&good)).contains("checksum"));
        assert!(!staged.join("remoteanything").exists(), "nothing of it is unpacked");
        let other = archive("9.0.1");
        assert!(says(other.clone(), &described(&other)).contains("another version"));
        let old = archive("0.0.1");
        let described = Manifest { version: "0.0.1".into(), ..described(&old) };
        assert!(says(old, &described).contains("no newer"));
    }

    #[test]
    fn the_setup_is_needed_until_it_was_run() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(Some(dir.path())).unwrap();
        dirs.create().unwrap();
        let updates = Updates::new(&dirs, true).unwrap();
        assert_eq!(updates.setup_done(), setup_level(), "installed by hand");
        updates.remember(|k| k.setup_done = Some(setup_level() - 1)).unwrap();
        let updates = Updates::new(&dirs, true).unwrap();
        assert!(updates.setup_done() < setup_level());
        std::fs::write(dirs.state.join("setup"), format!("{}\n", setup_level())).unwrap();
        assert_eq!(updates.setup_done(), setup_level());
    }
}
