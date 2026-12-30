//! Pictures of a monitor. The desktop asks the person and shows that the screen
//! is shared (ScreenCast portal), PipeWire carries the pictures, and GStreamer
//! makes them small.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use futures_util::StreamExt;
use hyper::StatusCode;
use hyper::body::Bytes;
use remoteanything_protocol::computer::{Monitor, Screen};
use remoteanything_protocol::handshake::{encode, same};
use remoteanything_protocol::message::ErrorCode;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::{Semaphore, watch};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::app::{App, Caller};
use crate::error::Failure;
use crate::files;
use crate::{session, web};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
/// The person may have to walk to the computer.
const ANSWER: Duration = Duration::from_secs(60);
/// Longest wait for a new picture.
const FRESH: Duration = Duration::from_secs(10);
/// Until the first picture has to be there.
const FIRST: Duration = Duration::from_secs(10);
const RATE: u32 = 15;
const MAX_PICTURE: usize = 32 * 1024 * 1024;
/// Every one of them keeps a processor busy.
const MAX_SHOWN: usize = 2;

/// The newest picture and its number, from 1 on.
type Newest = (u64, Bytes);

struct Shown {
    key: [u8; 32],
    pictures: watch::Receiver<Newest>,
    /// One request at a time.
    asking: std::sync::Arc<Semaphore>,
    task: tokio::task::AbortHandle,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct Screens {
    /// By connection.
    shown: Mutex<HashMap<u64, Shown>>,
    /// Lets the desktop remember the answer of the person.
    token: PathBuf,
}

impl Screens {
    pub fn new(state: &std::path::Path) -> Screens {
        Screens { shown: Mutex::default(), token: state.join("screen-token") }
    }

    pub fn stop(&self, owner: u64) {
        self.shown.lock().unwrap().remove(&owner);
    }

    /// Only if it is still the one with this key.
    fn ended(&self, owner: u64, key: &[u8; 32]) {
        let mut shown = self.shown.lock().unwrap();
        if shown.get(&owner).is_some_and(|s| s.key == *key) {
            shown.remove(&owner);
        }
    }
}

/// One stream that the portal has given.
struct Stream {
    node: u32,
    position: Option<(i32, i32)>,
    size: Option<(i32, i32)>,
}

/// A session of the portal. It ends with its connection to the bus.
struct Cast {
    bus: zbus::Connection,
    session: OwnedObjectPath,
    streams: Vec<Stream>,
    /// Tells when the person or the desktop ends it.
    closed: zbus::proxy::SignalStream<'static>,
}

type Options = HashMap<&'static str, Value<'static>>;

async fn portal(bus: &zbus::Connection) -> Result<zbus::Proxy<'static>, Failure> {
    let missing = |e| Failure::unavailable(format!("the desktop does not share the screen: {e}"));
    zbus::Proxy::new(bus, PORTAL, PATH, CAST).await.map_err(missing)
}

/// Calls a method that answers later, with a signal.
async fn ask<A>(
    bus: &zbus::Connection,
    method: &str,
    options: Options,
    args: impl FnOnce(Options) -> A,
) -> Result<HashMap<String, OwnedValue>, Failure>
where
    A: serde::Serialize + zbus::zvariant::DynamicType,
{
    let mut options = options;
    let token = format!("remoteanything{}", u64::from_le_bytes(files::random()));
    let name = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let path = format!("{PATH}/request/{name}/{token}");
    let request = zbus::Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request").await;
    // Listening first, because the answer may be faster than the call.
    let mut answers =
        request.map_err(Failure::failed)?.receive_signal("Response").await.map_err(Failure::failed)?;
    options.insert("handle_token", token.into());
    let missing = |e| Failure::unavailable(format!("the desktop does not share the screen: {e}"));
    portal(bus).await?.call_method(method, &args(options)).await.map_err(missing)?;
    let answer = tokio::time::timeout(ANSWER, answers.next()).await;
    let late = || Failure::failed("nobody answered the question on the computer");
    let answer = answer.map_err(|_| late())?.ok_or_else(late)?;
    let (code, results): (u32, HashMap<String, OwnedValue>) =
        answer.body().deserialize().map_err(Failure::failed)?;
    match code {
        0 => Ok(results),
        _ => Err(Failure::new(ErrorCode::Forbidden, "sharing the screen was refused on the computer")),
    }
}

impl Cast {
    /// Asks for all monitors. `token` is the answer of last time; the new one
    /// is returned.
    async fn open(token: Option<String>) -> Result<(Cast, Option<String>), Failure> {
        let bus = zbus::connection::Builder::session().map_err(Failure::unavailable)?.build().await;
        let bus = bus.map_err(|e| Failure::unavailable(format!("no session bus: {e}")))?;
        let own = format!("remoteanything{}", u64::from_le_bytes(files::random()));
        let options = Options::from([("session_handle_token", own.into())]);
        let created = ask(&bus, "CreateSession", options, |o| (o,)).await?;
        let session = created.get("session_handle").and_then(|v| <&str>::try_from(v).ok());
        let session = session.and_then(|s| OwnedObjectPath::try_from(s).ok());
        let session = session.ok_or_else(|| Failure::failed("the portal made no session"))?;

        let path: ObjectPath<'static> = session.clone().into_inner();
        let about = zbus::Proxy::new(&bus, PORTAL, path, "org.freedesktop.portal.Session").await;
        let closed = about.map_err(Failure::failed)?.receive_signal("Closed").await;
        let closed = closed.map_err(Failure::failed)?;

        let mut options = Options::from([
            ("types", 1u32.into()), // Monitors
            ("multiple", true.into()),
            ("persist_mode", 2u32.into()), // Until the person takes it back
        ]);
        let modes: u32 = portal(&bus).await?.get_property("AvailableCursorModes").await.unwrap_or(0);
        if modes & 2 != 0 {
            options.insert("cursor_mode", 2u32.into()); // Part of the picture
        }
        options.extend(token.map(|t| ("restore_token", t.into())));
        ask(&bus, "SelectSources", options, |o| (&session, o)).await?;
        let started = ask(&bus, "Start", Options::new(), |o| (&session, "", o)).await?;
        let token = started.get("restore_token").and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
        let streams = started.get("streams").and_then(|v| v.try_clone().ok());
        let streams = streams.and_then(|v| Vec::<(u32, HashMap<String, OwnedValue>)>::try_from(v).ok());
        let pair = |p: &HashMap<String, OwnedValue>, key| {
            p.get(key).and_then(|v| <(i32, i32)>::try_from(v.try_clone().ok()?).ok())
        };
        let streams = streams.unwrap_or_default().into_iter().map(|(node, p)| Stream {
            node,
            position: pair(&p, "position"),
            size: pair(&p, "size"),
        });
        let streams = streams.collect();
        Ok((Cast { bus, session, streams, closed }, token))
    }

    async fn pipewire(&self) -> Result<OwnedFd, Failure> {
        let args = (&self.session, Options::new());
        let answer = portal(&self.bus).await?.call_method("OpenPipeWireRemote", &args).await;
        let answer = answer.map_err(Failure::failed)?;
        let fd: zbus::zvariant::OwnedFd = answer.body().deserialize().map_err(Failure::failed)?;
        Ok(fd.into())
    }
}

/// The stream of a monitor. Without a position only a single one is certain.
fn choose(streams: &[Stream], wanted: &Monitor, monitors: usize) -> Option<u32> {
    let here = |s: &&Stream| s.position == Some((wanted.x, wanted.y));
    let whole =
        |s: &&Stream| s.size.is_none_or(|(w, h)| (w as u32, h as u32) == (wanted.width, wanted.height));
    let certain = |s: &&Stream| s.position.is_none() && monitors == 1;
    streams.iter().find(|s| (here(s) || certain(s)) && whole(s)).map(|s| s.node)
}

/// Size of the pictures: never larger, and even, as the encoder wants it.
fn fit(monitor: &Monitor, max_width: u32) -> (u32, u32) {
    let width = monitor.width.min(max_width).max(16);
    let height = (f64::from(monitor.height) * f64::from(width) / f64::from(monitor.width.max(1))).round();
    (width & !1, (height as u32).max(2) & !1)
}

fn encoder(
    pipewire: OwnedFd,
    node: u32,
    size: (u32, u32),
    quality: u8,
) -> Result<tokio::process::Child, Failure> {
    let (path, quality) = (format!("path={node}"), format!("quality={quality}"));
    let rate = format!("max-rate={RATE}");
    let caps = format!("video/x-raw,format=I420,width={},height={},pixel-aspect-ratio=1/1", size.0, size.1);
    let pipeline = [
        &["pipewiresrc", "fd=0", path.as_str(), "do-timestamp=true"][..],
        // Old pictures are thrown away instead of waiting.
        &["queue", "leaky=downstream", "max-size-buffers=1"],
        &["videorate", "drop-only=true", &rate],
        &["videoconvert"],
        &["videoscale", "add-borders=false"],
        &[&caps],
        &["jpegenc", &quality],
        &["multipartmux", "boundary=picture"],
        &["fdsink", "fd=1", "sync=false"],
    ];
    let mut command = tokio::process::Command::new("gst-launch-1.0");
    command.arg("-q").args(pipeline.join(&["!"][..]));
    // The connection to PipeWire that the portal opened, which sees only this.
    command.stdin(Stdio::from(pipewire)).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    command.spawn().map_err(|e| Failure::unavailable(format!("GStreamer (gst-launch-1.0): {e}")))
}

/// Reads the next picture of `multipartmux`.
async fn picture(from: &mut (impl AsyncBufRead + Unpin)) -> std::io::Result<Bytes> {
    let wrong = |what| std::io::Error::new(std::io::ErrorKind::InvalidData, what);
    let mut length = None;
    loop {
        let mut line = String::new();
        if (&mut *from).take(1000).read_line(&mut line).await? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end();
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        } else if line.is_empty()
            && let Some(length) = length
        {
            if length > MAX_PICTURE {
                return Err(wrong("the picture is too large"));
            }
            let mut bytes = vec![0; length];
            from.read_exact(&mut bytes).await?;
            return Ok(bytes.into());
        }
    }
}

/// The union of all monitors: position and size.
fn whole(monitors: &[Monitor]) -> Option<(f64, f64, f64, f64)> {
    let left = monitors.iter().map(|m| m.x).min()?;
    let top = monitors.iter().map(|m| m.y).min()?;
    let right = monitors.iter().map(|m| i64::from(m.x) + i64::from(m.width)).max()?;
    let bottom = monitors.iter().map(|m| i64::from(m.y) + i64::from(m.height)).max()?;
    let size = |from: i32, to: i64| (to - i64::from(from)).max(1) as f64;
    Some((left.into(), top.into(), size(left, right), size(top, bottom)))
}

/// A place on one monitor as a part of all of them together.
fn place(monitors: &[Monitor], id: &str, x: f64, y: f64) -> Option<(f64, f64)> {
    let m = monitors.iter().find(|m| m.id == id)?;
    let (left, top, width, height) = whole(monitors)?;
    // The last pixel, not the first one of the monitor next to it.
    let at = |start: i32, size: u32, part: f64| f64::from(start) + part * f64::from(size.max(1) - 1);
    Some(((at(m.x, m.width, x) - left) / width, (at(m.y, m.height, y) - top) / height))
}

impl App {
    pub async fn monitors(&self) -> Result<Vec<Monitor>, Failure> {
        Ok(self.desk.now().await?.monitors.clone())
    }

    /// Where `pointer.move_to` leads. Answers at once, from the last list.
    pub fn place(&self, monitor: &str, x: f64, y: f64) -> Result<(f64, f64), Failure> {
        let known = self.desk.last().map_err(|_| Failure::not_found("ask for screen.monitors first"))?;
        place(&known.monitors, monitor, x, y).ok_or_else(|| Failure::not_found("there is no such monitor"))
    }

    pub async fn start_screen(
        self: &std::sync::Arc<Self>,
        caller: &Caller,
        monitor: &str,
        max_width: u32,
        quality: u8,
    ) -> Result<Screen, Failure> {
        if session::is_locked().await? {
            return Err(Failure::unavailable("the computer is locked"));
        }
        let monitors = self.monitors().await?;
        let wanted = monitors.iter().find(|m| m.id == monitor);
        let wanted = wanted.ok_or_else(|| Failure::not_found("there is no such monitor"))?;
        self.screens.stop(caller.owner);
        let full = || Failure::new(ErrorCode::RateLimited, "the screen is already sent to others");
        if self.screens.shown.lock().unwrap().len() >= MAX_SHOWN {
            return Err(full());
        }

        let old = files::read_optional(&self.screens.token).ok().flatten();
        let mut old = old.and_then(|t| String::from_utf8(t).ok());
        let (mut cast, node) = loop {
            let again = old.is_some();
            let (cast, token) = Cast::open(old.take()).await?;
            if let Some(token) = token {
                files::write_private(&self.screens.token, token.as_bytes()).map_err(Failure::failed)?;
            }
            match choose(&cast.streams, wanted, monitors.len()) {
                Some(node) => break (cast, node),
                // The remembered answer was about another monitor: ask again.
                None if again => continue,
                None => {
                    let text = "this monitor was not chosen on the computer";
                    return Err(Failure::new(ErrorCode::Forbidden, text));
                }
            }
        };
        let size = fit(wanted, max_width);
        let mut child = encoder(cast.pipewire().await?, node, size, quality)?;
        let mut from = BufReader::new(child.stdout.take().expect("piped"));
        let first = tokio::time::timeout(FIRST, picture(&mut from)).await;
        let none = |_| {
            Failure::unavailable(
                "no picture comes, are the PipeWire plugin and jpegenc of GStreamer installed?",
            )
        };
        let first = first.map_err(|_| none(()))?.map_err(|_| none(()))?;

        let (sender, pictures) = watch::channel((1, first));
        let key: [u8; 32] = files::random();
        let (app, gone, owner, mine) = (self.clone(), caller.gone.clone(), caller.owner, key);
        let mut shown = self.screens.shown.lock().unwrap();
        // Checked under the lock: the end of the connection takes it as well.
        if gone.is_cancelled() {
            return Err(Failure::disconnected());
        }
        if shown.len() >= MAX_SHOWN {
            return Err(full());
        }
        let task = tokio::spawn(async move {
            let _child = child;
            let pictures = async {
                while let Ok(new) = picture(&mut from).await {
                    sender.send_modify(|old| *old = (old.0 + 1, new));
                }
            };
            tokio::select! {
                () = pictures => {}
                _ = cast.closed.next() => {}
                () = gone.cancelled() => {}
                () = session::locked() => {}
            }
            app.screens.ended(owner, &mine);
        });
        let asking = Semaphore::new(1).into();
        let new = Shown { key, pictures, asking, task: task.abort_handle() };
        shown.insert(owner, new);
        let url = format!("/t/{}/screen", encode(&caller.secret));
        Ok(Screen { url, key: encode(&key), width: size.0, height: size.1 })
    }

    /// Answers with a picture newer than `after`.
    pub async fn picture(&self, owner: u64, key: [u8; 32], after: u64) -> web::Response {
        let nothing = || web::plain(StatusCode::NOT_FOUND, "there is nothing here");
        let found = {
            let shown = self.screens.shown.lock().unwrap();
            let mine = shown.get(&owner).filter(|s| same(&s.key, &key));
            mine.map(|s| (s.pictures.clone(), s.asking.clone()))
        };
        let Some((mut pictures, asking)) = found else { return nothing() };
        let Ok(_one) = asking.try_acquire() else {
            let text = "ask for one picture at a time";
            return web::failure(StatusCode::TOO_MANY_REQUESTS, ErrorCode::RateLimited, text);
        };
        // A number from an earlier start says nothing about these.
        let after = if after > pictures.borrow().0 { 0 } else { after };
        let newest = tokio::time::timeout(FRESH, pictures.wait_for(|p| p.0 > after)).await;
        match newest {
            Ok(Ok(p)) => web::frame(p.0, p.1.clone()),
            Ok(Err(_)) => nothing(),
            Err(_) => web::nothing_new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, x: i32, y: i32, width: u32, height: u32) -> Monitor {
        Monitor { id: id.into(), name: id.into(), x, y, width, height }
    }

    #[test]
    fn places_on_two_monitors() {
        let both = [monitor("a", 0, 0, 100, 50), monitor("b", 100, 50, 100, 50)];
        assert_eq!(place(&both, "a", 0.0, 0.0), Some((0.0, 0.0)));
        assert_eq!(place(&both, "a", 1.0, 1.0), Some((99.0 / 200.0, 49.0 / 100.0)));
        assert_eq!(place(&both, "b", 0.0, 0.0), Some((0.5, 0.5)));
        assert_eq!(place(&both, "c", 0.0, 0.0), None);
        // Left of the first one.
        let left = [monitor("a", 0, 0, 100, 50), monitor("b", -100, 0, 100, 50)];
        assert_eq!(place(&left, "a", 0.0, 0.0), Some((0.5, 0.0)));
    }

    #[test]
    fn the_chosen_monitor_and_no_other() {
        let stream = |node, position, size| Stream { node, position, size };
        let (a, b) = (monitor("a", 0, 0, 100, 50), monitor("b", 100, 0, 100, 50));
        let streams = [stream(7, Some((0, 0)), Some((100, 50))), stream(8, Some((100, 0)), None)];
        assert_eq!((choose(&streams, &a, 2), choose(&streams, &b, 2)), (Some(7), Some(8)));
        assert_eq!(choose(&streams[..1], &b, 2), None);
        let unknown = [stream(9, None, None)];
        assert_eq!((choose(&unknown, &a, 2), choose(&unknown, &a, 1)), (None, Some(9)));
    }

    #[test]
    fn sizes() {
        let m = monitor("a", 0, 0, 1920, 1080);
        assert_eq!((fit(&m, 960), fit(&m, 7680), fit(&m, 101)), ((960, 540), (1920, 1080), (100, 56)));
    }

    #[tokio::test]
    async fn reads_pictures() {
        let text = "\r\n--picture\r\nContent-Type: image/jpeg\r\nContent-Length: 4\r\n\r\na\n\r\n\r\n--picture\r\n\
                    Content-Type: image/jpeg\r\nContent-Length: 2\r\n\r\nxy\r\n";
        let mut from = BufReader::new(text.as_bytes());
        assert_eq!(picture(&mut from).await.unwrap(), "a\n\r\n");
        assert_eq!(picture(&mut from).await.unwrap(), "xy");
        assert!(picture(&mut from).await.is_err());
        let mut large = BufReader::new(&b"Content-Length: 99999999999\r\n\r\n"[..]);
        assert!(picture(&mut large).await.is_err());
    }
}
