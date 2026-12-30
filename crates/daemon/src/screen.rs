//! Pictures of a monitor. The person at the computer has to agree first. How
//! they are asked and where the pictures come from depends on the system.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use hyper::StatusCode;
use hyper::body::Bytes;
use remoteanything_protocol::computer::{Monitor, Screen};
use remoteanything_protocol::handshake::{encode, same};
use remoteanything_protocol::message::ErrorCode;
use tokio::sync::{Semaphore, watch};

use crate::app::{App, Caller};
use crate::error::Failure;
use crate::files;
use crate::sys::screen::Feed;
use crate::{session, web};

/// The person may have to walk to the computer.
pub const ANSWER: Duration = Duration::from_secs(60);
/// Pictures in a second at most.
pub const RATE: u32 = 15;
/// Longest wait for a new picture.
const FRESH: Duration = Duration::from_secs(10);
/// Until the first picture has to be there.
const FIRST: Duration = Duration::from_secs(10);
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

/// Size of the pictures: never larger, and even, as the encoder wants it.
fn fit(monitor: &Monitor, max_width: u32) -> (u32, u32) {
    let width = monitor.width.min(max_width).max(16);
    let height = (f64::from(monitor.height) * f64::from(width) / f64::from(monitor.width.max(1))).round();
    (width & !1, (height as u32).max(2) & !1)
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

        let size = fit(wanted, max_width);
        let mut feed =
            Feed::open(&self.screens.token, wanted, monitors.len(), size, quality, &caller.name).await?;
        let first = tokio::time::timeout(FIRST, feed.next()).await.ok().flatten();
        let first = first.ok_or_else(|| Failure::unavailable(Feed::MISSING))?;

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
            let pictures = async {
                while let Some(new) = feed.next().await {
                    sender.send_modify(|old| *old = (old.0 + 1, new));
                }
            };
            tokio::select! {
                () = pictures => {}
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
    fn sizes() {
        let m = monitor("a", 0, 0, 1920, 1080);
        assert_eq!((fit(&m, 960), fit(&m, 7680), fit(&m, 101)), ((960, 540), (1920, 1080), (100, 56)));
    }
}
