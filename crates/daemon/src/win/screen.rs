//! Pictures of a monitor. Windows lets every program take them without asking
//! anybody, so the agent asks itself, and shows as long as it sends them.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use hyper::body::Bytes;
use jpeg_encoder::{ColorType, Encoder};
use remoteanything_protocol::computer::Monitor;
use remoteanything_protocol::message::ErrorCode;
use tokio::sync::{mpsc, oneshot};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, GetDC, HALFTONE, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CreateWindowExW, DI_NORMAL, DestroyWindow, DispatchMessageW, DrawIconEx,
    EnumThreadWindows, GetCursorInfo, GetIconInfo, GetMessageW, HWND_TOPMOST, ICONINFO, IDNO, IDYES,
    MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_YESNO, MSG, MessageBoxW,
    PostMessageW, PostThreadMessageW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowDisplayAffinity, SetWindowPos,
    WDA_EXCLUDEFROMCAPTURE, WM_COMMAND, WM_QUIT, WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, w};

use super::input::ASKING;
use crate::error::Failure;
use crate::files;
use crate::screen::{ANSWER, RATE};

pub const OFFERED: bool = true;

/// A picture comes this often even if nothing has changed.
const STILL: Duration = Duration::from_secs(5);
/// What the file for the answer contains after a yes.
const YES: &[u8] = b"yes\n";
const BANNER: (i32, i32) = (420, 26);
/// Text in the middle, over the whole height.
const CENTERED: u32 = 0x201;

/// Pictures as long as nobody ends it.
pub struct Feed {
    pictures: mpsc::Receiver<Bytes>,
    _banner: Banner,
}

impl Feed {
    /// Why there may be none.
    pub const MISSING: &str = "Windows gives no picture of the screen";

    /// `token` is a file for the answer of the person, `who` is the device that asks.
    pub async fn open(
        token: &Path,
        wanted: &Monitor,
        _monitors: usize,
        size: (u32, u32),
        quality: u8,
        who: &str,
    ) -> Result<Feed, Failure> {
        if files::read_optional(token).ok().flatten().as_deref() != Some(YES) {
            if !ask(who).await? {
                let text = "nobody at the computer has allowed it to show its screen";
                return Err(Failure::new(ErrorCode::Forbidden, text));
            }
            files::write_private(token, YES).map_err(Failure::failed)?;
        }
        // The next picture is taken when somebody has taken the last one.
        let (sender, pictures) = mpsc::channel(1);
        let banner = Banner::show(wanted, who)?;
        let wanted = wanted.clone();
        std::thread::spawn(move || {
            if let Err(e) = send(&wanted, size, quality, &sender) {
                tracing::warn!("the pictures of the screen have ended: {e}");
            }
        });
        Ok(Feed { pictures, _banner: banner })
    }

    /// `None` at the end, also when the person or the desktop ends it.
    pub async fn next(&mut self) -> Option<Bytes> {
        self.pictures.recv().await
    }
}

/// Resets it whatever happens.
struct Asking;

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.store(false, Ordering::SeqCst);
    }
}

unsafe extern "system" fn say_no(window: HWND, _: LPARAM) -> BOOL {
    let _ = unsafe { PostMessageW(Some(window), WM_COMMAND, WPARAM(IDNO.0 as usize), LPARAM(0)) };
    true.into()
}

/// Asks at the computer. Meanwhile no device may press anything there.
async fn ask(who: &str) -> Result<bool, Failure> {
    if ASKING.swap(true, Ordering::SeqCst) {
        return Err(Failure::unavailable("another question waits for an answer on the computer"));
    }
    let who = remoteanything_protocol::text::visible(who, false);
    let text = format!(
        "May {who} see the screen of this computer?\n\nYes is remembered and also holds for other paired devices that \
         may see the screen."
    );
    let (thread, id) = oneshot::channel();
    let answer = tokio::task::spawn_blocking(move || {
        let _asking = Asking;
        let _ = thread.send(unsafe { GetCurrentThreadId() });
        let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SYSTEMMODAL | MB_SETFOREGROUND;
        unsafe { MessageBoxW(None, &HSTRING::from(text), w!("RemoteAnything"), style) == IDYES }
    });
    let id = id.await.map_err(Failure::failed)?;
    let mut answer = std::pin::pin!(answer);
    let late = tokio::time::timeout(ANSWER, &mut answer).await;
    match late {
        Ok(answer) => answer.map_err(Failure::failed),
        Err(_) => {
            // The question must not stay there for whoever comes later.
            unsafe {
                let _ = EnumThreadWindows(id, Some(say_no), LPARAM(0));
            }
            Ok(false)
        }
    }
}

/// Says on the screen who sees it. It is not in the pictures.
struct Banner {
    thread: u32,
}

impl Banner {
    fn show(monitor: &Monitor, who: &str) -> Result<Banner, Failure> {
        let text =
            HSTRING::from(format!("{} sees this screen", remoteanything_protocol::text::visible(who, false)));
        let (x, y) = (monitor.x + (monitor.width as i32 - BANNER.0) / 2, monitor.y);
        let (sender, made) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            super::aware();
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                &text,
                WS_POPUP | WS_BORDER | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(CENTERED),
                x,
                y,
                BANNER.0,
                BANNER.1,
                None,
                None,
                None,
                None,
            );
            let window = match window {
                Ok(window) => window,
                Err(e) => return drop(sender.send(Err(e))),
            };
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            let shown = SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                x,
                y,
                BANNER.0,
                BANNER.1,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            // There is a queue for messages by now, so the end can be sent.
            let _ = sender.send(shown.map(|()| GetCurrentThreadId()));
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            let _ = DestroyWindow(window);
        });
        let thread = made.recv_timeout(Duration::from_secs(5)).map_err(Failure::failed)?;
        Ok(Banner { thread: thread.map_err(Failure::failed)? })
    }
}

impl Drop for Banner {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// A picture in memory that the system draws into.
struct Canvas {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u8,
    size: (u32, u32),
}

impl Canvas {
    fn new(size: (u32, u32)) -> windows::core::Result<Canvas> {
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.0 as i32,
                    // The first line at the top.
                    biHeight: -(size.1 as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = std::ptr::null_mut();
            match CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut pixels, None, 0) {
                Ok(bitmap) => {
                    let before = SelectObject(memory, bitmap.into());
                    SetStretchBltMode(memory, HALFTONE);
                    let _ = SetBrushOrgEx(memory, 0, 0, None);
                    Ok(Canvas { screen, memory, bitmap, before, pixels: pixels.cast(), size })
                }
                Err(e) => {
                    let _ = DeleteDC(memory);
                    ReleaseDC(None, screen);
                    Err(e)
                }
            }
        }
    }

    fn take(&mut self, m: &Monitor) -> windows::core::Result<&[u8]> {
        let (width, height) = (self.size.0 as i32, self.size.1 as i32);
        unsafe {
            let (from, to) = (Some(self.screen), self.memory);
            StretchBlt(to, 0, 0, width, height, from, m.x, m.y, m.width as i32, m.height as i32, SRCCOPY)
                .ok()?;
            self.pointer(m);
            let _ = GdiFlush();
            Ok(std::slice::from_raw_parts(self.pixels, (self.size.0 * self.size.1 * 4) as usize))
        }
    }

    /// The system leaves it out of pictures.
    unsafe fn pointer(&self, m: &Monitor) {
        unsafe {
            let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
            if GetCursorInfo(&mut info).is_err() || info.flags != CURSOR_SHOWING {
                return;
            }
            let mut icon = ICONINFO::default();
            if GetIconInfo(info.hCursor.into(), &mut icon).is_err() {
                return;
            }
            let _ = DeleteObject(icon.hbmMask.into());
            let _ = DeleteObject(icon.hbmColor.into());
            let POINT { x, y } = info.ptScreenPos;
            let scaled = |at: i32, start: i32, whole: u32, part: u32| {
                (i64::from(at - start) * i64::from(part) / i64::from(whole.max(1))) as i32
            };
            let x = scaled(x, m.x, m.width, self.size.0) - icon.xHotspot as i32;
            let y = scaled(y, m.y, m.height, self.size.1) - icon.yHotspot as i32;
            let _ = DrawIconEx(self.memory, x, y, info.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            ReleaseDC(None, self.screen);
        }
    }
}

fn encode(pixels: &[u8], size: (u32, u32), quality: u8) -> Result<Bytes, String> {
    let mut file = Vec::new();
    let encoder = Encoder::new(&mut file, quality.clamp(1, 100));
    let made = encoder.encode(pixels, size.0 as u16, size.1 as u16, ColorType::Bgra);
    made.map(|()| file.into()).map_err(|e| e.to_string())
}

/// Sends pictures until nobody takes them any more.
fn send(m: &Monitor, size: (u32, u32), quality: u8, to: &mpsc::Sender<Bytes>) -> Result<(), String> {
    super::aware();
    let mut canvas = Canvas::new(size).map_err(|e| e.to_string())?;
    let (mut last, mut sent) = (Vec::new(), None::<Instant>);
    while !to.is_closed() {
        let start = Instant::now();
        // While the system asks for a permission there is nothing to see. That
        // passes, and a locked screen ends the pictures elsewhere.
        if let Ok(pixels) = canvas.take(m) {
            let is_due = sent.is_none_or(|at| at.elapsed() >= STILL);
            if is_due || last != pixels {
                last.clear();
                last.extend_from_slice(pixels);
                if to.blocking_send(encode(pixels, size, quality)?).is_err() {
                    break;
                }
                sent = Some(Instant::now());
            }
        }
        std::thread::sleep(Duration::from_secs(1).div_f64(RATE.into()).saturating_sub(start.elapsed()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn pictures_come_after_a_yes() {
        let dir = tempfile::tempdir().unwrap();
        let token = dir.path().join("token");
        std::fs::write(&token, YES).unwrap();
        let monitors = super::super::windows::monitors();
        let mut feed = Feed::open(&token, &monitors[0], 1, (320, 200), 60, "Phone").await.unwrap();
        for _ in 0..2 {
            let picture = tokio::time::timeout(STILL * 2, feed.next()).await.unwrap().unwrap();
            assert_eq!(crate::media::kind_of(&picture), Some("image/jpeg"));
        }
    }

    /// Nobody is there to answer, so the test says no in the same way as the
    /// end of the time does.
    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_yes_there_is_nothing() {
        let asked = tokio::spawn(ask("Phone"));
        let until = Instant::now() + Duration::from_secs(20);
        while !asked.is_finished() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(200)).await;
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
                if let Ok(window) = FindWindowW(w!("#32770"), w!("RemoteAnything")) {
                    assert!(ASKING.load(Ordering::SeqCst));
                    say_no(window, LPARAM(0)).unwrap();
                }
            }
        }
        assert!(!asked.await.unwrap().unwrap());
        assert!(!ASKING.load(Ordering::SeqCst));
    }
}
