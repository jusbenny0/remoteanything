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
//! What is going on is written down before anything changes. The helper is a
//! service of its own that also starts at the next login, so an update that was
//! cut off by a shutdown is confirmed or taken back then. It is always the old
//! program, because the new one may not run.
//!
//! `install.sh` keeps each version in a directory of its own and `current`
//! leads to one of them, so all programs change in one step.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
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
/// Only there during an update.
const HELPER: &str = "remoteanything-update.service";
/// Starts the agent at login.
const SESSION: &str = "graphical-session.target";

const DAY: u64 = 24 * 3600;
const MAX_MANIFEST: u64 = 16 * 1024;
const MAX_ARCHIVE: u64 = 200 * 1024 * 1024;
/// More than any release needs, so that a bad one does not fill the disk.
const MAX_UNPACKED: u64 = 500 * 1024 * 1024;
const MAX_FILES: usize = 2000;
const DOWNLOAD_TIME: Duration = Duration::from_secs(20 * 60);
const INSTALL_TIME: Duration = Duration::from_secs(120);
/// How long the new version may take to answer, and then has to last.
const START_TIME: Duration = Duration::from_secs(45);
/// The same after a login, when the computer has much to do.
const LOGIN_TIME: Duration = Duration::from_secs(120);
/// So many restarts mean that it will not get better.
const MAX_RESTARTS: u32 = 5;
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

/// An update that has begun and is neither confirmed nor taken back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Pending {
    version: String,
    phase: Phase,
    /// Name of the directory from before, and of the new one once it is there.
    before: String,
    after: Option<String>,
    /// The service file from before.
    service: String,
    /// Whether the agent listened anywhere before.
    listened: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    /// Nothing has changed yet.
    Ready,
    Installing,
    /// Installed, and has to show that it works.
    Watching,
    Back,
}

impl Pending {
    fn path(dirs: &Dirs) -> PathBuf {
        dirs.state.join("update-pending.json")
    }

    fn load(dirs: &Dirs) -> Result<Option<Pending>> {
        let bytes = files::read_optional(&Pending::path(dirs))?;
        bytes.map(|b| serde_json::from_slice(&b).context("the note about the update is damaged")).transpose()
    }

    /// On the disk when this returns, also after a power cut.
    fn save(&self, dirs: &Dirs) -> Result<()> {
        files::write_private(&Pending::path(dirs), &serde_json::to_vec_pretty(self)?)?;
        settle(&dirs.state)
    }
}

/// A failed update as it is kept, with the version that noted it.
#[derive(Serialize, Deserialize)]
struct Noted {
    by: String,
    #[serde(flatten)]
    failed: FailedUpdate,
}

/// Writes everything on that disk down now, names of files too.
fn settle(dir: &Path) -> Result<()> {
    let dir = std::fs::File::open(dir).with_context(|| format!("cannot open {}", dir.display()))?;
    Ok(rustix::fs::syncfs(dir)?)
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
        Ok(Update {
            version: VERSION.into(),
            available: newest.map(|m| Release { version: m.version, setup: m.setup > done }),
            possible,
            package: package(),
            installing: *self.installing.lock().unwrap(),
            setup: setup_level() > done,
            checked: known.checked,
            failed: failure(&self.dirs),
        })
    }

    /// Starts the update and returns at once.
    pub async fn install(self: &Arc<Self>) -> Result<Update, Failure> {
        self.need_on()?;
        let Some(place) = self.place().await.cloned() else {
            return Err(Failure::unavailable(match package().as_deref() {
                Some("rpm") => {
                    "RemoteAnything is a package on this computer. Download the new remoteanything-x86_64.rpm there and run: sudo dnf install ./remoteanything-x86_64.rpm"
                }
                Some(_) => {
                    "RemoteAnything is a package on this computer. Download the new remoteanything-amd64.deb there and run: sudo apt install ./remoteanything-amd64.deb"
                }
                None => "this copy of the agent cannot update itself, run install.sh on the computer",
            }));
        };
        {
            let mut installing = self.installing.lock().unwrap();
            // The version from before may still watch this one.
            if *installing || is_pending(&self.dirs) {
                return Err(Failure::unavailable("an update is in progress"));
            }
            *installing = true;
            // What went wrong earlier does not belong to this one.
            let _ = std::fs::remove_file(failure_file(&self.dirs));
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
        let newest = self.look().await.context("cannot look for the new version")?;
        let Some(newest) = newest else {
            // Not a failure: somebody pressed twice, or it was done at the computer.
            tracing::info!("there is no newer version");
            return Ok(());
        };
        version.clone_from(&newest.version);
        tracing::info!("updating from {VERSION} to {version}");
        let (url, local) = (format!("{}/{ARCHIVE}", self.release), self.release != RELEASE);
        let (staged, wanted) = (place.staged(), newest.clone());
        tokio::task::spawn_blocking(move || unpack(&url, local, &wanted, &staged)).await??;
        let done = self.setup_done();
        self.remember(|k| k.setup_done = Some(done))?;

        let unit = unit_file(UNIT)?;
        let service =
            std::fs::read_to_string(&unit).with_context(|| format!("cannot read {}", unit.display()))?;
        let pending = Pending {
            version: version.clone(),
            phase: Phase::Ready,
            before: place.name.clone(),
            after: None,
            service,
            listened: status(&self.dirs).await.is_ok_and(|s| !s.listening.is_empty()),
        };
        pending.save(&self.dirs)?;
        // It restarts this service, so it must not be part of it.
        let started = async {
            add_helper(&place.program(&place.name), self.root.as_deref(), &self.dirs)?;
            systemctl(&["daemon-reload"]).await?;
            // Normally this process ends while it waits here.
            let mut command = Command::new("systemctl");
            command.args(["--user", "start", "--wait", HELPER]).stdin(Stdio::null());
            Ok(command.status().await.context("cannot start systemctl")?.success())
        };
        let started: Result<bool> = started.await;
        if Pending::path(&self.dirs).exists() && place.current().as_ref() == Some(&place.name) {
            clean_up(place, &self.dirs);
            started?;
            bail!("the helper for the update did not work");
        }
        // Otherwise it has noted the reason itself.
        Ok(())
    }
}

/// Also after the clock was set back.
fn is_due(checked: Option<u64>, now: u64) -> bool {
    checked.is_none_or(|checked| checked > now || now - checked >= DAY)
}

fn failure_file(dirs: &Dirs) -> PathBuf {
    dirs.state.join("update-failed.json")
}

fn note_failure(dirs: &Dirs, version: &str, message: &str) {
    let message = message.chars().take(300).collect();
    let failed = FailedUpdate { version: version.into(), message, at: files::unix_time() };
    let noted = Noted { by: VERSION.into(), failed };
    let bytes = serde_json::to_vec_pretty(&noted).expect("plain data");
    if let Err(e) = files::write_private(&failure_file(dirs), &bytes) {
        tracing::warn!("cannot note the failed update: {e:#}");
    }
}

/// The last failure, unless another version runs by now.
fn failure(dirs: &Dirs) -> Option<FailedUpdate> {
    let noted: Noted = serde_json::from_slice(&std::fs::read(failure_file(dirs)).ok()?).ok()?;
    (noted.by == VERSION).then_some(noted.failed)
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
    expand(&path, staged, MAX_UNPACKED, MAX_FILES)?;
    // Also shows that it runs here at all.
    let program = staged.join("remoteanything/bin/remoteanythingd");
    let said = std::process::Command::new(program).arg("--version").output();
    let said = said.context("the new version does not run here")?;
    let said = String::from_utf8_lossy(&said.stdout).trim().to_string();
    ensure!(said == format!("remoteanythingd {}", wanted.version), "the download holds another version");
    ensure!(is_newer(&wanted.version), "there is no newer version");
    Ok(())
}

/// Unpacks an archive there and deletes it. Unpacks nothing that is larger or
/// has more files.
fn expand(archive: &Path, to: &Path, max_bytes: u64, max_files: usize) -> Result<()> {
    let start = |program: &str, args: &[&str], file: &Path| {
        let mut command = std::process::Command::new(program);
        command.args(args).arg(file).stdin(Stdio::null()).stdout(Stdio::piped()).current_dir(to);
        command.spawn().with_context(|| format!("cannot start {program}"))
    };
    let plain = archive.with_extension("tar");
    let mut gzip = start("gzip", &["-dc"], archive)?;
    let mut out = gzip.stdout.take().expect("it is piped").take(max_bytes + 1);
    let length = std::io::copy(&mut out, &mut std::fs::File::create(&plain)?);
    // Ends gzip too, which cannot write any more.
    drop(out);
    let good = gzip.wait()?.success();
    ensure!(length.context("the download cannot be stored")? <= max_bytes, "the release is too large");
    ensure!(good, "the download cannot be unpacked");
    std::fs::remove_file(archive)?;

    // Every file is a line, line breaks in names are written in another way.
    let mut list = start("tar", &["-tf"], &plain)?;
    let lines = std::io::BufReader::new(list.stdout.take().expect("it is piped"));
    let count = std::io::BufRead::split(lines, b'\n').take(max_files + 1).count();
    let good = list.wait()?.success();
    ensure!(count <= max_files, "the release has too many files");
    let mut tar = start("tar", &["--no-same-owner", "--no-same-permissions", "-xf"], &plain)?;
    ensure!(good && tar.wait()?.success(), "the download cannot be unpacked");
    Ok(std::fs::remove_file(&plain)?)
}

/// Where `install.sh` put the version that runs:
/// `PREFIX/lib/remoteanything/NAME/bin/remoteanythingd`.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    prefix: PathBuf,
    name: String,
}

/// `rpm` or `deb` if this program came in one, see `scripts/packages.sh`.
fn package() -> Option<String> {
    let program = std::env::current_exe().ok()?;
    let share = program.parent().filter(|bin| *bin == Path::new("/usr/bin"))?.with_file_name("share");
    let kind = std::fs::read_to_string(share.join("remoteanything/package")).ok()?;
    Some(kind.trim().to_string()).filter(|kind| ["rpm", "deb"].contains(&kind.as_str()))
}

impl Place {
    fn of(program: &Path) -> Option<Place> {
        let version = program.parent().filter(|bin| bin.ends_with("bin"))?.parent()?;
        let prefix =
            version.parent().filter(|lib| lib.ends_with("lib/remoteanything"))?.parent()?.parent()?;
        Some(Place { prefix: prefix.into(), name: version.file_name()?.to_str()?.into() })
    }

    /// Only if this process is the service, which can be restarted.
    async fn find() -> Option<Place> {
        let place = Place::of(&std::env::current_exe().ok()?)?;
        let is_service = property("MainPID").await == std::process::id().to_string();
        (is_service && place.current().as_ref() == Some(&place.name)).then_some(place)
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

/// The helper: brings the update that is written down to an end, whatever that
/// is. Runs as the old version, which stays on the disk.
pub async fn finish(dirs: &Dirs) -> Result<()> {
    let place = Place::of(&std::env::current_exe()?).context("this is not an installed version")?;
    // A note that says nothing to this helper would stop every later update.
    let mut pending = match Pending::load(dirs) {
        Ok(Some(pending)) if pending.before == place.name => pending,
        other => {
            clean_up(&place, dirs);
            return other.map(|_| ());
        }
    };
    let version = pending.version.clone();
    let current = place.current();
    let ours = |name: &String| match &pending.after {
        Some(after) => name == after,
        None => name.starts_with(&format!("{version}.")),
    };
    if !current.as_ref().is_some_and(|name| *name == place.name || ours(name)) {
        tracing::info!("another version was installed in between, nothing to finish");
        clean_up(&place, dirs);
        return Ok(());
    }

    let result = match pending.phase {
        Phase::Ready => install(&place, &mut pending, dirs).await,
        Phase::Installing => Err(anyhow!("the computer was turned off while it was installed")),
        // After a login, which has started the new version.
        Phase::Watching => works(&version, pending.listened, LOGIN_TIME, dirs).await,
        Phase::Back => Err(anyhow!("version {version} did not work")),
    };
    if let Err(problem) = result {
        if systemctl_says(&["is-system-running"]).await == "stopping" {
            // Then nothing can be told. This starts again at the next login.
            bail!("the session ends");
        }
        tracing::warn!("version {version} does not work, going back to {VERSION}: {problem:#}");
        pending.phase = Phase::Back;
        // Without the note, a login in between would only look once more.
        let noted = pending.save(dirs);
        let back = go_back(&place, &pending, dirs).await;
        let end = match &back {
            Ok(()) => "the version from before runs again",
            Err(_) => "the version from before did not start again",
        };
        note_failure(dirs, &version, &format!("{end}: {problem:#}"));
        noted.and(back)?;
    } else {
        tracing::info!("version {version} works");
    }
    clean_up(&place, dirs);
    Ok(())
}

async fn install(place: &Place, pending: &mut Pending, dirs: &Dirs) -> Result<()> {
    pending.phase = Phase::Installing;
    pending.save(dirs)?;
    let mut install = Command::new("sh");
    install.arg(place.staged().join("remoteanything/install.sh"));
    install.arg("--prefix").arg(&place.prefix).arg("--no-start").stdin(Stdio::null()).kill_on_drop(true);
    let status = timeout(INSTALL_TIME, install.status()).await.context("installing took too long")??;
    ensure!(status.success(), "the new version could not be installed");
    settle(&place.lib())?;
    settle(unit_file(UNIT)?.parent().expect("it is in a directory"))?;
    pending.after = place.current();
    pending.phase = Phase::Watching;
    pending.save(dirs)?;
    restart().await?;
    works(&pending.version, pending.listened, START_TIME, dirs).await
}

/// Can be done again when it was cut off.
async fn go_back(place: &Place, pending: &Pending, dirs: &Dirs) -> Result<()> {
    place.switch(&pending.before)?;
    settle(&place.lib())?;
    let unit = unit_file(UNIT)?;
    files::write_private(&unit, pending.service.as_bytes())?;
    settle(unit.parent().expect("it is in a directory"))?;
    restart().await?;
    works(VERSION, pending.listened, START_TIME, dirs).await
}

/// The update is over. The note goes first: without it, the helper does nothing.
fn clean_up(place: &Place, dirs: &Dirs) {
    let _ = std::fs::remove_dir_all(place.staged());
    let _ = std::fs::remove_file(Pending::path(dirs));
    let _ = settle(&dirs.state);
    for file in [helper_link(), unit_file(HELPER)].into_iter().flatten() {
        let _ = std::fs::remove_file(file);
    }
}

/// Without the helper nobody ends it: the computer was turned off before it was
/// there, or another version was installed by hand. The next update begins anew.
fn is_pending(dirs: &Dirs) -> bool {
    Pending::path(dirs).exists() && unit_file(HELPER).is_ok_and(|unit| unit.exists())
}

fn helper_link() -> Result<PathBuf> {
    Ok(unit_file(&format!("{SESSION}.wants"))?.join(HELPER))
}

/// Writes the service of the helper, which starts at login until it is removed.
fn add_helper(program: &Path, root: Option<&Path>, dirs: &Dirs) -> Result<()> {
    let (unit, link) = (unit_file(HELPER)?, helper_link()?);
    let text = helper(program, root, &Pending::path(dirs), |name| std::env::var(name).ok())?;
    files::write_private(&unit, text.as_bytes())?;
    std::fs::create_dir_all(link.parent().expect("it is in a directory"))?;
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(format!("../{HELPER}"), &link)?;
    settle(unit.parent().expect("it is in a directory"))
}

/// Ends with the session as the agent does, or it would find the agent gone and
/// take that for a failure.
fn helper(
    program: &Path,
    root: Option<&Path>,
    note: &Path,
    variable: impl Fn(&str) -> Option<String>,
) -> Result<String> {
    let text = |path: &Path| path.to_str().map(str::to_string).context("a directory has an odd name");
    let mut command = format!("{} --finish-update", quoted(&text(program)?)?);
    if let Some(root) = root {
        command += &format!(" --root {}", quoted(&text(root)?)?);
    }
    let note = text(note)?.replace('%', "%%");
    let mut environment = String::new();
    for name in ["PATH", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = variable(name) {
            // A dollar means nothing here, other than in a command.
            let setting = quoted(&format!("{name}={value}"))?.replace("$$", "$");
            environment += &format!("Environment={setting}\n");
        }
    }
    Ok(format!(
        "[Unit]\nDescription=Finishes an update of RemoteAnything\nPartOf={SESSION}\nAfter={SESSION}\n\
         ConditionPathExists={note}\n\n[Service]\nType=exec\nExecStart={command}\n{environment}"
    ))
}

/// One word in a service file.
fn quoted(word: &str) -> Result<String> {
    ensure!(!word.chars().any(char::is_control), "a directory has an odd name");
    let word = word.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%").replace('$', "$$");
    Ok(format!("\"{word}\""))
}

async fn systemctl(args: &[&str]) -> Result<()> {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(args).stdin(Stdio::null()).kill_on_drop(true);
    let status = timeout(INSTALL_TIME, command.status()).await.context("systemctl took too long")??;
    ensure!(status.success(), "systemctl {} failed", args[0]);
    Ok(())
}

async fn systemctl_says(args: &[&str]) -> String {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(args).stdin(Stdio::null()).kill_on_drop(true);
    let said = timeout(Duration::from_secs(10), command.output()).await;
    said.ok().and_then(Result::ok).map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).trim().into())
}

/// Of the service of the agent.
async fn property(name: &str) -> String {
    systemctl_says(&["show", &format!("--property={name}"), "--value", UNIT]).await
}

async fn restart() -> Result<()> {
    systemctl(&["daemon-reload"]).await?;
    // A version that crashed often may not start again otherwise.
    let _ = systemctl(&["reset-failed", UNIT]).await;
    systemctl(&["restart", UNIT]).await.context("the service did not start")
}

/// Waits until the agent answers as this version, listens if it did so before,
/// and is still the same after a while.
async fn works(version: &str, listened: bool, time: Duration, dirs: &Dirs) -> Result<()> {
    let good = async || {
        status(dirs).await.is_ok_and(|s| s.version == version && (!listened || !s.listening.is_empty()))
    };
    let restarts = async || property("NRestarts").await.parse::<u32>().unwrap_or(0);
    let (end, before) = (Instant::now() + time, restarts().await);
    while Instant::now() < end {
        if good().await {
            let first = property("MainPID").await;
            sleep(STEADY).await;
            if good().await && property("MainPID").await == first {
                return Ok(());
            }
        }
        let gave_up = property("ActiveState").await == "failed";
        ensure!(!gave_up && restarts().await < before + MAX_RESTARTS, "version {version} does not start");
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
fn unit_file(name: &str) -> Result<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|c| !c.is_empty()).map(PathBuf::from);
    let config = match config {
        Some(config) => config,
        None => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".config"),
    };
    Ok(config.join("systemd/user").join(name))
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
        assert_eq!(Place::of(&program), Some(place.clone()));
        assert_eq!(place.current(), None);
        for name in ["0.2.0.x", "0.3.0.y", "0.2.0.x"] {
            place.switch(name).unwrap();
            assert_eq!(place.current().as_deref(), Some(name));
        }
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
    fn an_archive_has_limits() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("in")).unwrap();
        for name in ["a", "b"] {
            std::fs::write(dir.path().join("in").join(name), vec![0; 50_000]).unwrap();
        }
        let expand = |max_bytes, max_files| {
            let to = tempfile::tempdir().unwrap();
            let archive = to.path().join("x.tar.gz");
            let mut tar = std::process::Command::new("tar");
            assert!(tar.arg("-czf").arg(&archive).arg("in").current_dir(&dir).status().unwrap().success());
            assert!(std::fs::metadata(&archive).unwrap().len() < 1000, "small until it is unpacked");
            let result = super::expand(&archive, to.path(), max_bytes, max_files);
            assert_eq!(to.path().join("in/b").exists(), result.is_ok());
            result.map_err(|e| e.to_string())
        };
        // The directory counts too.
        assert_eq!(expand(200_000, 3), Ok(()));
        assert_eq!(expand(200_000, 2), Err("the release has too many files".into()));
        assert_eq!(expand(100_000, 3), Err("the release is too large".into()));
        let broken = dir.path().join("y.tar.gz");
        std::fs::write(&broken, "x").unwrap();
        assert!(super::expand(&broken, dir.path(), 1000, 3).is_err());
    }

    #[test]
    fn a_failure_is_only_told_by_the_version_that_had_it() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(Some(dir.path())).unwrap();
        dirs.create().unwrap();
        assert_eq!(failure(&dirs), None);
        note_failure(&dirs, "9.0.0", "x");
        assert_eq!(failure(&dirs).unwrap().version, "9.0.0");
        let text = std::fs::read_to_string(failure_file(&dirs)).unwrap();
        std::fs::write(failure_file(&dirs), text.replace(VERSION, "0.0.1")).unwrap();
        assert_eq!(failure(&dirs), None, "another version runs now");
    }

    #[tokio::test]
    async fn the_next_update_forgets_the_failure_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(Some(dir.path())).unwrap();
        dirs.create().unwrap();
        let mut updates = Updates::new(&dirs, true).unwrap();
        updates.on = true;
        // There is no newer release, so it ends after a look.
        updates.release = serve("404 Not Found", vec![]).trim_end_matches("/x").into();
        updates.place.set(Some(Place { prefix: dir.path().into(), name: "0.2.0.x".into() })).unwrap();
        let updates = Arc::new(updates);
        note_failure(&dirs, "9.0.0", "x");
        assert!(updates.get().await.unwrap().failed.is_some());
        let begun = updates.install().await.unwrap();
        assert!(begun.installing && begun.failed.is_none());
    }

    #[test]
    fn a_pending_update_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(Some(dir.path())).unwrap();
        dirs.create().unwrap();
        assert_eq!(Pending::load(&dirs).unwrap(), None);
        let pending = Pending {
            version: "9.0.0".into(),
            phase: Phase::Watching,
            before: "0.2.0.x".into(),
            after: Some("9.0.0.y".into()),
            service: "[Service]\n".into(),
            listened: true,
        };
        pending.save(&dirs).unwrap();
        assert_eq!(Pending::load(&dirs).unwrap(), Some(pending));
    }

    #[test]
    fn the_service_of_the_helper_can_have_odd_directories() {
        let variable = |name: &str| (name == "XDG_STATE_HOME").then(|| "/s $1 %h".to_string());
        let text = helper(Path::new("/a b/$c"), Some(Path::new("/r\"\\")), Path::new("/n %t"), variable);
        let text = text.unwrap();
        assert!(text.contains("ExecStart=\"/a b/$$c\" --finish-update --root \"/r\\\"\\\\\"\n"), "{text}");
        assert!(text.contains("\nEnvironment=\"XDG_STATE_HOME=/s $1 %%h\"\n"), "{text}");
        assert!(text.contains("\nConditionPathExists=/n %%t\n"), "{text}");
        assert!(helper(Path::new("/a\nb"), None, Path::new("/n"), |_| None).is_err());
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
