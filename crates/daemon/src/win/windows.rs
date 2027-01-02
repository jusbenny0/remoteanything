//! Windows of the desktop. The system reports changes only to programs that
//! have windows themselves, so the list is read again and again while somebody
//! wants to know.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use remoteanything_protocol::computer::{Monitor, WindowAction};
use tokio::sync::{Mutex, watch};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow,
    ShowWindowAsync, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

use super::process::{Owned, is_above_us};
use super::{apps, input};
use crate::error::Failure;
use crate::windows::{Front, Report, Window, Windows};

const F11: u16 = 87;
const PAUSE: Duration = Duration::from_millis(300);
/// How long a window may take to come to the front.
const PATIENCE: Duration = Duration::from_secs(1);
/// Windows of the shell that no list shows.
const SHELL: [&str; 4] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
/// The frame around applications from the store.
const FRAME: &str = "ApplicationFrameWindow";

pub struct Desk {
    report: watch::Sender<Report>,
    /// Whether something reads the list again and again.
    reading: Arc<Mutex<bool>>,
    /// The report is what a test says.
    #[cfg(test)]
    pretends: std::sync::atomic::AtomicBool,
}

impl Desk {
    pub fn new(_runtime: &Path) -> Desk {
        Desk {
            report: watch::Sender::new(Err("nobody has asked for the windows yet".into())),
            reading: Arc::default(),
            #[cfg(test)]
            pretends: std::sync::atomic::AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    pub fn pretend(&self, windows: Windows) {
        self.pretends.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = self.report.send_replace(Ok(Arc::new(windows)));
    }

    fn is_real(&self) -> bool {
        #[cfg(test)]
        return !self.pretends.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(test))]
        true
    }

    /// The windows now, and every change after that.
    pub async fn watch(&self) -> Result<watch::Receiver<Report>, Failure> {
        let receiver = self.report.subscribe();
        if !self.is_real() {
            return Ok(receiver);
        }
        let mut reading = self.reading.lock().await;
        renew(&self.report).await;
        if !*reading {
            *reading = true;
            let (report, reading) = (self.report.clone(), self.reading.clone());
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(PAUSE).await;
                    if report.receiver_count() == 0 {
                        // Somebody may have come between that and the lock.
                        let mut reading = reading.lock().await;
                        if report.receiver_count() == 0 {
                            *reading = false;
                            return;
                        }
                    }
                    renew(&report).await;
                }
            });
        }
        Ok(receiver)
    }

    pub async fn now(&self) -> Result<Arc<Windows>, Failure> {
        if self.is_real() {
            renew(&self.report).await;
        }
        self.last().map_err(Failure::unavailable)
    }

    /// The last report, without asking or waiting.
    pub fn last(&self) -> Report {
        self.report.borrow().clone()
    }

    /// Whether this desktop can tell about its windows at all.
    pub async fn is_offered(&self) -> bool {
        true
    }

    pub async fn control(&self, window: &str, action: WindowAction) -> Result<(), Failure> {
        let gone = || Failure::not_found("this window or desktop is gone");
        let (number, pid) = parse(window).ok_or_else(gone)?;
        let work = move || act(number, pid, action).unwrap_or_else(|| Err(gone()));
        tokio::task::spawn_blocking(work).await.map_err(Failure::failed)?
    }

    /// Windows has no official way to do this, so no desktops are listed.
    pub async fn switch(&self, _desktop: &str) -> Result<(), Failure> {
        Err(Failure::unavailable("switching between desktops is not supported on Windows"))
    }

    pub async fn close(&self) {}
}

async fn renew(report: &watch::Sender<Report>) {
    let new = tokio::task::spawn_blocking(look).await.map(Arc::new).map_err(|e| e.to_string());
    report.send_if_modified(|old| {
        let changed = *old != new;
        *old = new;
        changed
    });
}

/// The number of a window is used again for others, so the program belongs to
/// its ID.
fn parse(id: &str) -> Option<(isize, u32)> {
    let (number, pid) = id.split_once('-')?;
    Some((isize::from_str_radix(number, 16).ok()?, pid.parse().ok()?))
}

fn program_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

fn all() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut found as isize)) };
    found
}

fn class(window: HWND) -> String {
    let mut text = [0; 128];
    let count = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(&text[..count.max(0) as usize])
}

fn title(window: HWND) -> String {
    let mut text = [0; 512];
    let count = unsafe { GetWindowTextW(window, &mut text) };
    let text = String::from_utf16_lossy(&text[..count.max(0) as usize]);
    text.chars().filter(|c| !c.is_control()).collect()
}

/// Whether it is one of those that Alt+Tab shows.
fn is_listed(window: HWND) -> bool {
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let own = style & WS_EX_APPWINDOW.0 != 0
            || style & WS_EX_TOOLWINDOW.0 == 0
                && GetWindow(window, GW_OWNER).unwrap_or_default().is_invalid();
        if !own || !IsWindowVisible(window).as_bool() {
            return false;
        }
        // Those on other desktops, and applications that only wait.
        let mut cloaked = 0u32;
        let place = (&raw mut cloaked).cast();
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, place, size_of::<u32>() as u32);
        cloaked == 0 && !SHELL.contains(&class(window).as_str())
    }
}

/// The ID of its application and the name of its program.
fn names(window: HWND) -> (String, String) {
    let mut pid = program_of(window);
    if class(window) == FRAME {
        let mut inner: Vec<HWND> = Vec::new();
        let _ = unsafe { EnumChildWindows(Some(window), Some(collect), LPARAM(&raw mut inner as isize)) };
        pid = inner.into_iter().map(program_of).find(|p| *p != pid).unwrap_or(pid);
    }
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return Default::default();
    };
    let process = Owned(process);
    let mut text = [0; 1024];
    let mut size = text.len() as u32;
    let program = unsafe {
        let place = PWSTR(text.as_mut_ptr());
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, place, &mut size)
    };
    let program = program.ok().map(|()| String::from_utf16_lossy(&text[..size as usize]));
    let mut size = text.len() as u32;
    let packaged = unsafe { GetApplicationUserModelId(process.0, &mut size, Some(PWSTR(text.as_mut_ptr()))) };
    let package = packaged.is_ok().then(|| String::from_utf16_lossy(&text[..size.max(1) as usize - 1]));
    let class = program.as_deref().and_then(apps::stem).unwrap_or_default();
    (apps::id(program.as_deref(), package.as_deref()), class)
}

fn rectangle(window: HWND) -> RECT {
    let mut found = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut found) };
    found
}

fn monitor(handle: HMONITOR) -> Option<(RECT, String)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let found = unsafe { GetMonitorInfoW(handle, (&raw mut info).cast()) }.as_bool();
    let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
    let name = String::from_utf16_lossy(&info.szDevice[..end]);
    // `\\.\DISPLAY1`
    let name = name.trim_start_matches(['\\', '.']).to_string();
    found.then_some((info.monitorInfo.rcMonitor, name))
}

unsafe extern "system" fn collect_monitor(handle: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(handle) };
    true.into()
}

pub fn monitors() -> Vec<Monitor> {
    let mut found: Vec<HMONITOR> = Vec::new();
    let list = LPARAM(&raw mut found as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect_monitor), list) };
    let mut monitors: Vec<Monitor> = found
        .into_iter()
        .filter_map(monitor)
        .map(|(r, id)| Monitor {
            name: id.replace("DISPLAY", "Display "),
            id,
            x: r.left,
            y: r.top,
            width: (r.right - r.left).max(0) as u32,
            height: (r.bottom - r.top).max(0) as u32,
        })
        .collect();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    monitors
}

fn is_full(window: HWND) -> bool {
    let whole = monitor(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) });
    // Those with a frame are larger than the screen when they are maximized.
    whole.is_some_and(|(whole, _)| whole == rectangle(window))
}

/// Everything the desktop shows now.
fn look() -> Windows {
    let front = unsafe { GetForegroundWindow() };
    let mut windows = Vec::new();
    for window in all().into_iter().filter(|w| is_listed(*w)) {
        let title = title(window);
        if title.is_empty() {
            continue;
        }
        let (app, window_class) = names(window);
        let maximized = unsafe { IsZoomed(window) }.as_bool();
        windows.push(Window {
            id: format!("{:x}-{}", window.0 as usize, program_of(window)),
            title,
            app,
            window_class,
            active: window == front,
            minimized: unsafe { IsIconic(window) }.as_bool(),
            fullscreen: is_full(window),
            maximized,
            desktops: Vec::new(),
        });
    }
    let is_program = !front.is_invalid() && !SHELL.contains(&class(front).as_str());
    let front = is_program.then(|| {
        let (app, window_class) = names(front);
        Front { app, window_class }
    });
    Windows { windows, desktops: Vec::new(), monitors: monitors(), front }
}

/// `None` if there is no such window any more.
fn act(number: isize, pid: u32, action: WindowAction) -> Option<Result<(), Failure>> {
    let window = HWND(number as *mut _);
    if !unsafe { IsWindow(Some(window)) }.as_bool() || program_of(window) != pid || !is_listed(window) {
        return None;
    }
    // It would be dropped without telling.
    if action != WindowAction::Focus && is_above_us(pid) {
        let text = "this window runs as administrator, and Windows lets nobody else control it";
        return Some(Err(Failure::unavailable(text)));
    }
    let show = |how| unsafe {
        let _ = ShowWindowAsync(window, how);
        Ok(())
    };
    Some(match action {
        WindowAction::Focus => focus(window),
        WindowAction::Close => {
            let sent = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            sent.map_err(|e| match e.code() == ERROR_ACCESS_DENIED.to_hresult() {
                true => Failure::unavailable("Windows does not let anybody close this window"),
                false => Failure::failed(e),
            })
        }
        WindowAction::Minimize => show(SW_MINIMIZE),
        WindowAction::Maximize if unsafe { IsZoomed(window) }.as_bool() => show(SW_RESTORE),
        WindowAction::Maximize => show(SW_MAXIMIZE),
        WindowAction::Fullscreen => fill(window),
    })
}

/// Only the application itself can do it, and nearly all know F11.
fn fill(window: HWND) -> Result<(), Failure> {
    let before = is_full(window);
    focus(window)?;
    input::press(F11).map_err(Failure::failed)?;
    let until = std::time::Instant::now() + PATIENCE;
    while std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        if is_full(window) != before {
            return Ok(());
        }
    }
    Err(Failure::unavailable("this application does not fill the screen with F11"))
}

fn focus(window: HWND) -> Result<(), Failure> {
    let is_front = || unsafe { GetForegroundWindow() } == window;
    if is_front() {
        return Ok(());
    }
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        // Only the program that had the last input may do it. A movement of the
        // mouse by nothing is one.
        let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(window);
    }
    let until = std::time::Instant::now() + PATIENCE;
    while std::time::Instant::now() < until {
        if is_front() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(Failure::failed("Windows did not bring the window to the front"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_the_desktop_and_ignores_strange_ids() {
        let desk = Desk::new(Path::new("x"));
        let now = desk.now().await.unwrap();
        assert!(!now.monitors.is_empty() && now.monitors.iter().all(|m| m.width > 0 && !m.id.is_empty()));
        assert!(now.windows.iter().all(|w| parse(&w.id).is_some()));
        assert!(desk.last().is_ok());
        for id in ["", "-", "x-1", "0-0", "ffffff-4", "1"] {
            let e = desk.control(id, WindowAction::Close).await.unwrap_err();
            assert_eq!(e.code, remoteanything_protocol::message::ErrorCode::NotFound, "{id:?}");
        }
    }
}
