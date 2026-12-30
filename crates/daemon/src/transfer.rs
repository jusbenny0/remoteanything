//! Files on their way between a device and an allowed folder, over HTTPS.
//! `docs/PROTOCOL.md` describes the rules under "Large data".

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use http_body_util::{BodyExt, StreamBody};
use hyper::body::{Body, Bytes, Frame};
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, StatusCode};
use remoteanything_protocol::computer::Transfer;
use remoteanything_protocol::handshake::encode;
use remoteanything_protocol::message::{ErrorCode, Permission};
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags};
use rustix::io::Errno;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::app::{App, Caller};
use crate::error::Failure;
use crate::folders::{self, Opened};
use crate::{files, web};

/// Time to begin with an address.
const START: Duration = Duration::from_secs(60);
/// Longest time without a single byte.
pub const STALLED: Duration = Duration::from_secs(30);
/// At the same time for one device.
const PER_DEVICE: usize = 2;
/// Addresses of one connection that wait to be used.
const MAX_TICKETS: usize = 32;
/// An upload has to leave this much room.
const SPARE: u64 = 1024 * 1024 * 1024;
/// How often an upload looks again, because others fill the disk too.
const LOOK_EVERY: u64 = 64 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

enum Kind {
    Download(Opened),
    Upload { folder: OwnedFd, size: u64 },
}

struct Ticket {
    owner: u64,
    device: String,
    name: String,
    kind: Kind,
    until: Instant,
}

#[derive(Default)]
pub struct Transfers {
    tickets: Mutex<HashMap<String, Ticket>>,
    moving: Mutex<Vec<(String, Weak<Moving>)>>,
}

/// A transfer in progress. It ends when `stop` is cancelled.
pub struct Moving {
    pub stop: CancellationToken,
    last: Mutex<Instant>,
    /// Bytes of an upload that are still to come.
    left: AtomicU64,
}

impl Moving {
    fn progress(&self) {
        *self.last.lock().unwrap() = Instant::now();
    }

    pub fn is_stalled(&self) -> bool {
        self.last.lock().unwrap().elapsed() > STALLED
    }
}

/// What the HTTP connection of a transfer has to know, because a transfer that
/// makes no progress is not asked for anything.
pub struct Activity(Mutex<Weak<Moving>>, Mutex<Instant>);

impl Default for Activity {
    fn default() -> Activity {
        Activity(Mutex::default(), Mutex::new(Instant::now()))
    }
}

impl Activity {
    /// Pictures of the screen are asked for one after the other.
    pub fn go_on(&self) {
        *self.1.lock().unwrap() = Instant::now();
    }

    /// Since when the time for pages counts.
    pub fn since(&self) -> Instant {
        *self.1.lock().unwrap()
    }

    pub fn current(&self) -> Option<Arc<Moving>> {
        self.0.lock().unwrap().upgrade()
    }
}

impl Transfers {
    fn offer(&self, caller: &Caller, name: &str, kind: Kind) -> Result<String, Failure> {
        let mut tickets = self.tickets.lock().unwrap();
        let now = Instant::now();
        tickets.retain(|_, t| t.until > now);
        if tickets.values().filter(|t| t.owner == caller.owner).count() >= MAX_TICKETS {
            return Err(Failure::new(ErrorCode::RateLimited, "too many transfers are waiting"));
        }
        if let Kind::Upload { folder, size } = &kind {
            // Other uploads have been promised their room too. Which of them go to
            // another disk is not looked at.
            let waiting = tickets.values().map(|t| match t.kind {
                Kind::Upload { size, .. } => size,
                Kind::Download(_) => 0,
            });
            let moving = self.moving.lock().unwrap();
            let running = moving.iter().filter_map(|(_, m)| Some(m.upgrade()?.left.load(Ordering::Relaxed)));
            has_room(folder, waiting.chain(running).fold(*size, u64::saturating_add))?;
        }
        let secret = encode(&files::random::<32>());
        let (owner, device) = (caller.owner, caller.device.clone());
        tickets.insert(secret.clone(), Ticket { owner, device, name: name.into(), kind, until: now + START });
        Ok(format!("/t/{secret}"))
    }

    /// The connection has ended. What has started goes on.
    pub fn forget(&self, owner: u64) {
        self.tickets.lock().unwrap().retain(|_, t| t.owner != owner);
    }

    /// The device was removed or its permissions have changed.
    pub fn stop(&self, device: &str) {
        self.tickets.lock().unwrap().retain(|_, t| t.device != device);
        for (_, moving) in self.moving.lock().unwrap().iter().filter(|(d, _)| d == device) {
            if let Some(m) = moving.upgrade() {
                m.stop.cancel();
            }
        }
    }

    /// Takes the ticket, which works once.
    fn begin(&self, secret: &str, method: &Method) -> Result<(Ticket, Arc<Moving>), web::Response> {
        let nothing = || web::plain(StatusCode::NOT_FOUND, "there is nothing here");
        // Both locks to the end: `stop` sees either the ticket or the transfer.
        let mut tickets = self.tickets.lock().unwrap();
        let mut moving = self.moving.lock().unwrap();
        let ticket = tickets.get(secret).filter(|t| t.until > Instant::now()).ok_or_else(nothing)?;
        let expected = if matches!(ticket.kind, Kind::Download(_)) { Method::GET } else { Method::PUT };
        if *method != expected {
            return Err(web::plain(StatusCode::METHOD_NOT_ALLOWED, "this address is for something else"));
        }
        moving.retain(|(_, m)| m.strong_count() > 0);
        if moving.iter().filter(|(device, _)| *device == ticket.device).count() >= PER_DEVICE {
            let text = "two transfers at a time are enough";
            return Err(web::failure(StatusCode::TOO_MANY_REQUESTS, ErrorCode::RateLimited, text));
        }
        let ticket = tickets.remove(secret).expect("found above");
        let left = AtomicU64::new(match ticket.kind {
            Kind::Upload { size, .. } => size,
            Kind::Download(_) => 0,
        });
        let new = Arc::new(Moving { stop: CancellationToken::new(), last: Mutex::new(Instant::now()), left });
        moving.push((ticket.device.clone(), Arc::downgrade(&new)));
        Ok((ticket, new))
    }
}

impl App {
    pub fn download(&self, caller: &Caller, path: &str, version: Option<&str>) -> Result<Transfer, Failure> {
        let file = self.folders.file(path)?;
        if version.is_some_and(|v| v != file.version()) {
            return Err(Failure::failed("the file has changed, download it from the beginning"));
        }
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let (size, version) = (file.size(), Some(file.version()));
        let url = self.transfers.offer(caller, &name, Kind::Download(file))?;
        Ok(Transfer { url, name, size, version })
    }

    pub fn upload(&self, caller: &Caller, folder: &str, name: &str, size: u64) -> Result<Transfer, Failure> {
        if !folders::is_name(name) || name.starts_with('.') || name.chars().any(char::is_control) {
            return Err(Failure::bad_request("this is not a name for a file"));
        }
        let folder = self.folders.folder(folder)?.handle;
        if rustix::fs::statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
            return Err(exists(name));
        }
        let url = self.transfers.offer(caller, name, Kind::Upload { folder, size })?;
        Ok(Transfer { url, name: name.into(), size, version: None })
    }

    /// Shows a file or folder with the application the desktop uses for it.
    pub async fn open_file(&self, path: &str) -> Result<(), Failure> {
        let opened = self.folders.open(path, OFlags::RDONLY)?;
        let real = opened.path()?;
        let name = path.rsplit('/').next().unwrap_or_default();
        if opened.is_file() && folders::is_program(name, opened.handle) {
            return Err(Failure::new(ErrorCode::Forbidden, "programs and scripts are not opened"));
        }
        // An absolute path, so never an option. The application may live long.
        let mut child = tokio::process::Command::new("xdg-open")
            .arg(real)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| Failure::unavailable(format!("xdg-open: {e}")))?;
        match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
            Ok(Ok(status)) if !status.success() => Err(Failure::failed("no application opens this")),
            _ => Ok(()),
        }
    }

    /// Answers `/t/<secret>` for one file.
    pub async fn transfer(&self, secret: &str, request: web::Request, activity: &Activity) -> web::Response {
        let (ticket, moving) = match self.transfers.begin(secret, request.method()) {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        // The ticket may be older than the last change of permissions.
        let allowed =
            self.devices.get(&ticket.device).is_some_and(|d| d.permissions.contains(&Permission::Files));
        if !allowed {
            return web::plain(StatusCode::NOT_FOUND, "there is nothing here");
        }
        *activity.0.lock().unwrap() = Arc::downgrade(&moving);
        match ticket.kind {
            Kind::Download(file) => send(file, &ticket.name, request.headers(), moving).await,
            Kind::Upload { folder, size } => {
                let received = tokio::select! {
                    biased;
                    () = moving.stop.cancelled() => Err(Failure::disconnected()),
                    r = receive(folder, &ticket.name, size, request, &moving) => r,
                };
                match received {
                    Ok(()) => web::plain(StatusCode::CREATED, "saved"),
                    Err(e) => web::failure(StatusCode::BAD_REQUEST, e.code, &e.message),
                }
            }
        }
    }
}

/// Whether so many bytes fit and leave some room.
fn has_room(folder: &OwnedFd, bytes: u64) -> Result<(), Failure> {
    let space = rustix::fs::fstatvfs(folder).map_err(Failure::failed)?;
    if bytes.saturating_add(SPARE) > space.f_bavail.saturating_mul(space.f_frsize) {
        return Err(Failure::failed("there is not enough room on the computer"));
    }
    Ok(())
}

fn exists(name: &str) -> Failure {
    Failure::failed(format!("{name:?} exists already"))
}

/// First and last byte to send, or `None` for a range outside of the file.
/// Anything but one simple range is ignored, as HTTP allows.
fn range(headers: &HeaderMap, size: u64) -> Option<Option<(u64, u64)>> {
    let asked =
        headers.get(header::RANGE).and_then(|r| r.to_str().ok()?.strip_prefix("bytes=")?.split_once('-'));
    let Some((first, last)) = asked else { return Some(None) };
    let Ok(first) = first.parse::<u64>() else { return Some(None) };
    let last = match last {
        "" => u64::MAX,
        text => match text.parse() {
            Ok(last) if last >= first => last,
            _ => return Some(None),
        },
    };
    (first < size).then(|| Some((first, last.min(size - 1))))
}

async fn send(file: Opened, name: &str, headers: &HeaderMap, moving: Arc<Moving>) -> web::Response {
    let size = file.size();
    let Some(part) = range(headers, size) else {
        let mut answer = web::plain(StatusCode::RANGE_NOT_SATISFIABLE, "the file is shorter");
        let whole = HeaderValue::from_str(&format!("bytes */{size}")).expect("a number");
        answer.headers_mut().insert(header::CONTENT_RANGE, whole);
        return answer;
    };
    let (first, length) = part.map_or((0, size), |(first, last)| (first, last - first + 1));
    let mut file = tokio::fs::File::from_std(std::fs::File::from(file.handle));
    if file.seek(std::io::SeekFrom::Start(first)).await.is_err() {
        return web::plain(StatusCode::INTERNAL_SERVER_ERROR, "the file cannot be read");
    }
    let chunks =
        futures_util::stream::try_unfold((file, length, moving), async |(mut file, left, moving)| {
            if left == 0 {
                return Ok(None);
            }
            let mut chunk = vec![0; CHUNK.min(usize::try_from(left).unwrap_or(CHUNK))];
            let n = tokio::select! {
                biased;
                () = moving.stop.cancelled() => return Err(std::io::ErrorKind::ConnectionAborted.into()),
                n = file.read(&mut chunk) => n?,
            };
            if n == 0 {
                // Shorter than promised, so the other side has to notice.
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
            }
            moving.progress();
            chunk.truncate(n);
            Ok(Some((Frame::data(Bytes::from(chunk)), (file, left - n as u64, moving))))
        });
    let mut answer = web::Response::new(StreamBody::new(chunks).boxed_unsync());
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let own = answer.headers_mut();
    let mut set = |name, value: String| {
        own.insert(name, HeaderValue::from_str(&value).expect("only plain characters"));
    };
    set(header::CONTENT_TYPE, "application/octet-stream".into());
    set(header::CONTENT_LENGTH, length.to_string());
    set(header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{encoded}"));
    set(header::ACCEPT_RANGES, "bytes".into());
    if part.is_some() {
        set(header::CONTENT_RANGE, format!("bytes {first}-{}/{size}", first + length - 1));
        *answer.status_mut() = StatusCode::PARTIAL_CONTENT;
    }
    web::private(answer.headers_mut());
    answer
}

/// A file that is not complete yet. Deleted unless it gets its name.
struct Part<'a> {
    folder: &'a OwnedFd,
    name: String,
}

impl Drop for Part<'_> {
    fn drop(&mut self) {
        let _ = rustix::fs::unlinkat(self.folder, &self.name, AtFlags::empty());
    }
}

async fn receive(
    folder: OwnedFd,
    name: &str,
    size: u64,
    request: web::Request,
    moving: &Moving,
) -> Result<(), Failure> {
    let wrong = || Failure::bad_request(format!("exactly {size} bytes were announced"));
    let mut body = request.into_body();
    if body.size_hint().exact().is_some_and(|n| n != size) {
        return Err(wrong());
    }
    let part = Part { folder: &folder, name: format!(".{}.part", encode(&files::random::<12>())) };
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode = Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH;
    let file = rustix::fs::openat(&folder, &part.name, flags, mode)
        .map_err(|e| Failure::failed(format!("this folder cannot be written to: {e}")))?;
    let mut file = tokio::fs::File::from_std(std::fs::File::from(file));
    let (mut left, mut look) = (size, size);
    while let Some(frame) = tokio::time::timeout(STALLED, body.frame()).await.map_err(|_| wrong())? {
        let Ok(bytes) = frame.map_err(|_| wrong())?.into_data() else { continue };
        if left <= look {
            has_room(&folder, left)?;
            look = left.saturating_sub(LOOK_EVERY);
        }
        left = left.checked_sub(bytes.len() as u64).ok_or_else(wrong)?;
        file.write_all(&bytes).await.map_err(Failure::failed)?;
        moving.left.store(left, Ordering::Relaxed);
        moving.progress();
    }
    if left > 0 {
        return Err(wrong());
    }
    file.flush().await.map_err(Failure::failed)?;
    drop(file);
    match rustix::fs::renameat_with(&folder, &part.name, &folder, name, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => Err(exists(name)),
        // Some file systems do not know this; a second name does the same.
        Err(Errno::INVAL | Errno::NOSYS) => {
            rustix::fs::linkat(&folder, &part.name, &folder, name, AtFlags::empty()).map_err(|e| match e {
                Errno::EXIST => exists(name),
                e => Failure::failed(format!("the file cannot get its name here: {e}")),
            })
        }
        Err(e) => Err(Failure::failed(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let of = |text: &str| {
            let headers = HeaderMap::from_iter([(header::RANGE, HeaderValue::from_str(text).unwrap())]);
            range(&headers, 100)
        };
        assert_eq!(of("bytes=0-"), Some(Some((0, 99))));
        assert_eq!(of("bytes=10-19"), Some(Some((10, 19))));
        assert_eq!(of("bytes=99-500"), Some(Some((99, 99))));
        assert_eq!(of("bytes=100-"), None);
        for whole in ["bytes=-5", "bytes=5-2", "bytes=0-1,5-6", "lines=1-2", "bytes=a-"] {
            assert_eq!(of(whole), Some(None), "{whole}");
        }
        assert_eq!(range(&HeaderMap::new(), 0), Some(None));
    }
}
