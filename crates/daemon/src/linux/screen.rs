//! The desktop asks the person and shows that the screen is shared (ScreenCast
//! portal), PipeWire carries the pictures, and GStreamer makes them small.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::Stdio;

use futures_util::StreamExt;
use hyper::body::Bytes;
use remoteanything_protocol::computer::Monitor;
use remoteanything_protocol::message::ErrorCode;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, ChildStdout};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::error::Failure;
use crate::files;
use crate::screen::{ANSWER, RATE};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
const MAX_PICTURE: usize = 32 * 1024 * 1024;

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

fn encoder(pipewire: OwnedFd, node: u32, size: (u32, u32), quality: u8) -> Result<Child, Failure> {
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

/// Pictures as long as nobody ends it.
pub struct Feed {
    from: BufReader<ChildStdout>,
    cast: Cast,
    _child: Child,
}

impl Feed {
    /// Why there may be none.
    pub const MISSING: &str = "no picture comes, are the PipeWire plugin and jpegenc of GStreamer installed?";

    /// `token` is a file for the answer of the person. The desktop itself shows
    /// who asks, so `_who` is not needed.
    pub async fn open(
        token: &Path,
        wanted: &Monitor,
        monitors: usize,
        size: (u32, u32),
        quality: u8,
        _who: &str,
    ) -> Result<Feed, Failure> {
        let old = files::read_optional(token).ok().flatten();
        let mut old = old.and_then(|t| String::from_utf8(t).ok());
        let (cast, node) = loop {
            let again = old.is_some();
            let (cast, new) = Cast::open(old.take()).await?;
            if let Some(new) = new {
                files::write_private(token, new.as_bytes()).map_err(Failure::failed)?;
            }
            match choose(&cast.streams, wanted, monitors) {
                Some(node) => break (cast, node),
                // The remembered answer was about another monitor: ask again.
                None if again => continue,
                None => {
                    let text = "this monitor was not chosen on the computer";
                    return Err(Failure::new(ErrorCode::Forbidden, text));
                }
            }
        };
        let mut child = encoder(cast.pipewire().await?, node, size, quality)?;
        let from = BufReader::new(child.stdout.take().expect("piped"));
        Ok(Feed { from, cast, _child: child })
    }

    /// `None` at the end, also when the person or the desktop ends it.
    pub async fn next(&mut self) -> Option<Bytes> {
        tokio::select! {
            new = picture(&mut self.from) => new.ok(),
            _ = self.cast.closed.next() => None,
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
    fn the_chosen_monitor_and_no_other() {
        let stream = |node, position, size| Stream { node, position, size };
        let (a, b) = (monitor("a", 0, 0, 100, 50), monitor("b", 100, 0, 100, 50));
        let streams = [stream(7, Some((0, 0)), Some((100, 50))), stream(8, Some((100, 0)), None)];
        assert_eq!((choose(&streams, &a, 2), choose(&streams, &b, 2)), (Some(7), Some(8)));
        assert_eq!(choose(&streams[..1], &b, 2), None);
        let unknown = [stream(9, None, None)];
        assert_eq!((choose(&unknown, &a, 2), choose(&unknown, &a, 1)), (None, Some(9)));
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
