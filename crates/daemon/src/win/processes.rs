//! Running programs, and ending them. Only names are passed on: a command line
//! may contain a password.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::time::Duration;

use remoteanything_protocol::computer::{Process, Processes};
use remoteanything_protocol::message::ErrorCode;
use windows::Win32::Foundation::{FILETIME, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, PSID, TOKEN_ACCESS_MASK, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, GetSystemTimes, IsProcessCritical, OpenProcess, OpenProcessToken,
    PROCESS_ACCESS_RIGHTS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows::core::{BOOL, Owned};

use crate::error::Failure;

pub const OFFERED: bool = true;

const MAX: usize = 200;
/// Between the two looks that the load is computed from.
const MEASURE: Duration = Duration::from_millis(300);
/// Without these the session ends, and with it everything that is not saved.
const SESSION: &[&str] = &[
    "applicationframehost.exe",
    "csrss.exe",
    "ctfmon.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "logonui.exe",
    "lsass.exe",
    "rdpclip.exe",
    "services.exe",
    "sihost.exe",
    "smss.exe",
    "svchost.exe",
    "taskhostw.exe",
    "userinit.exe",
    "wininit.exe",
    "winlogon.exe",
];

struct Found {
    pid: u32,
    parent: u32,
    name: String,
    /// `None` if the system does not let this user look at it.
    seen: Option<Seen>,
}

/// Times are in units of 100 ns.
struct Seen {
    /// Since 1601.
    start: u64,
    ticks: u64,
    memory: u64,
}

impl Found {
    fn start(&self) -> Option<u64> {
        self.seen.as_ref().map(|s| s.start)
    }

    fn id(&self) -> String {
        format!("{}-{}", self.pid, self.start().unwrap_or(0))
    }
}

fn number(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn open(pid: u32, rights: PROCESS_ACCESS_RIGHTS) -> Option<Owned<HANDLE>> {
    // The handle belongs to nobody else, so it is closed with its owner.
    unsafe { OpenProcess(rights, false, pid).ok().map(|h| Owned::new(h)) }
}

fn look(process: HANDLE) -> Option<Seen> {
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    unsafe { GetProcessTimes(process, start, end, kernel, user) }.ok()?;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let into = (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>();
    // Only what is not shared with others, or every program would seem huge.
    let memory =
        unsafe { GetProcessMemoryInfo(process, into, size) }.map_or(0, |()| memory.PrivateUsage as u64);
    Some(Seen { start: number(times[0]), ticks: number(times[2]) + number(times[3]), memory })
}

/// All but the idle one and the kernel.
fn all() -> windows::core::Result<Vec<Found>> {
    let list = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?) };
    let mut entry =
        PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..PROCESSENTRY32W::default() };
    let mut found = Vec::new();
    let mut next = unsafe { Process32FirstW(*list, &mut entry) };
    while next.is_ok() {
        let pid = entry.th32ProcessID;
        if pid != 0 && pid != 4 {
            let name = entry.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
            let name = String::from_utf16_lossy(name).chars().filter(|c| !c.is_control()).take(100).collect();
            let seen = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).and_then(|p| look(*p));
            found.push(Found { pid, parent: entry.th32ParentProcessID, name, seen });
        }
        next = unsafe { Process32NextW(*list, &mut entry) };
    }
    Ok(found)
}

/// Time of all processors, busy and in total.
fn processors() -> (u64, u64) {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
        return (0, 0);
    }
    // Being idle is part of the kernel's time.
    let total = number(kernel) + number(user);
    (total.saturating_sub(number(idle)), total)
}

/// Used and in total.
fn memory() -> (u64, u64) {
    let mut now =
        MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..MEMORYSTATUSEX::default() };
    match unsafe { GlobalMemoryStatusEx(&mut now) } {
        Ok(()) => (now.ullTotalPhys.saturating_sub(now.ullAvailPhys), now.ullTotalPhys),
        Err(_) => (0, 0),
    }
}

/// The agent and what it runs in.
fn above(all: &[Found]) -> HashSet<u32> {
    let known: HashMap<u32, &Found> = all.iter().map(|p| (p.pid, p)).collect();
    let mut found = HashSet::from([std::process::id()]);
    let mut last = known.get(&std::process::id());
    while let Some(child) = last {
        // The number of a parent that has ended may belong to a later process.
        last = known.get(&child.parent).filter(|p| p.start().is_none_or(|s| Some(s) <= child.start()));
        if !last.is_some_and(|p| found.insert(p.pid)) {
            break;
        }
    }
    found
}

/// Who a process belongs to: a `TOKEN_USER`, aligned as it has to be.
struct User(Vec<u64>);

impl User {
    fn of(process: HANDLE) -> Option<User> {
        let rights: TOKEN_ACCESS_MASK = TOKEN_QUERY;
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(process, rights, &mut token) }.ok()?;
        let token = unsafe { Owned::new(token) };
        let mut size = 0;
        // Fails, but tells the size.
        let _ = unsafe { GetTokenInformation(*token, TokenUser, None, 0, &mut size) };
        if (size as usize) < size_of::<TOKEN_USER>() {
            return None;
        }
        let mut data = vec![0u64; (size as usize).div_ceil(8)];
        let into = data.as_mut_ptr().cast::<c_void>();
        unsafe { GetTokenInformation(*token, TokenUser, Some(into), size, &mut size) }.ok()?;
        Some(User(data))
    }

    fn sid(&self) -> PSID {
        // Checked above to be large enough. It points into the same memory.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }

    fn is(&self, other: &User) -> bool {
        unsafe { EqualSid(self.sid(), other.sid()) }.is_ok()
    }
}

/// What it takes to end a process, or why this user may not.
fn hold(p: &Found, above: &HashSet<u32>) -> Result<Owned<HANDLE>, Failure> {
    let no = |why: &str| Failure::new(ErrorCode::Forbidden, format!("{} {why}", p.name));
    let session = || no("belongs to the system or the session");
    if above.contains(&p.pid) || SESSION.contains(&p.name.to_lowercase().as_str()) {
        return Err(session());
    }
    let process = open(p.pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE)
        .ok_or_else(|| no("belongs to another user or runs as administrator"))?;
    // From here on the number cannot go to another process.
    if look(*process).is_none_or(|now| Some(now.start) != p.start()) {
        return Err(gone());
    }
    let me = User::of(unsafe { GetCurrentProcess() });
    if !User::of(*process).zip(me).is_some_and(|(user, me)| user.is(&me)) {
        return Err(no("belongs to another user"));
    }
    let mut critical = BOOL(1);
    // Windows itself stops when one of these ends.
    let known = unsafe { IsProcessCritical(*process, &mut critical) }.is_ok();
    if known && !critical.as_bool() { Ok(process) } else { Err(session()) }
}

fn gone() -> Failure {
    Failure::not_found("this process does not run any more")
}

pub async fn list(search: &str) -> Result<Processes, Failure> {
    let look = || all().map(|all| (processors(), all));
    let blocking = |e| Failure::failed(format!("processes cannot be read: {e}"));
    let unreadable = |e: windows::core::Error| Failure::failed(format!("processes cannot be read: {e}"));
    let (before, old) = tokio::task::spawn_blocking(look).await.map_err(blocking)?.map_err(unreadable)?;
    tokio::time::sleep(MEASURE).await;
    let search = search.to_lowercase();
    let work = move || {
        let (after, now) = look()?;
        let old: HashMap<(u32, u64), u64> =
            old.iter().filter_map(|p| p.seen.as_ref().map(|s| ((p.pid, s.start), s.ticks))).collect();
        let passed = after.1.saturating_sub(before.1).max(1) as f64;
        let share = |ticks: u64| (ticks as f64 / passed).clamp(0.0, 1.0);
        let above = above(&now);
        let fits = now.into_iter().filter(|p| p.name.to_lowercase().contains(&search));
        let mut processes: Vec<Process> = fits
            .map(|p| {
                let (cpu, memory) = p.seen.as_ref().map_or((0.0, 0), |s| {
                    let old = *old.get(&(p.pid, s.start)).unwrap_or(&s.ticks);
                    (share(s.ticks.saturating_sub(old)), s.memory)
                });
                let can_end = hold(&p, &above).is_ok();
                Process { id: p.id(), cpu, can_end, pid: p.pid, memory, name: p.name }
            })
            .collect();
        processes.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        let found = processes.len() as u32;
        processes.truncate(MAX);
        let (memory_used, memory_total) = memory();
        let cpu = share(after.0.saturating_sub(before.0));
        Ok(Processes { cpu, memory_used, memory_total, processes, found })
    };
    tokio::task::spawn_blocking(work).await.map_err(blocking)?.map_err(unreadable)
}

/// Asks a program to end, or ends it. Returns its name.
pub fn end(id: &str, force: bool) -> Result<String, Failure> {
    let all = all().map_err(|e| Failure::failed(format!("processes cannot be read: {e}")))?;
    let found = all.iter().find(|p| p.id() == id).ok_or_else(gone)?;
    let process = hold(found, &above(&all))?;
    if force {
        unsafe { TerminateProcess(*process, 1) }.map_err(Failure::failed)?;
    } else if !close(found.pid) {
        // Windows has no other way to ask.
        let text = format!("{} has no window to close, so it can only be forced to end", found.name);
        return Err(Failure::unavailable(text));
    }
    Ok(found.name.clone())
}

struct Search {
    pid: u32,
    windows: Vec<HWND>,
}

/// Closes the windows of a program as their button does, so it can still ask
/// whether to save. False if there is none.
fn close(pid: u32) -> bool {
    unsafe extern "system" fn one(window: HWND, search: LPARAM) -> BOOL {
        // Set below, where nothing else uses it meanwhile.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        // One with an owner, such as a dialog, goes with that.
        let main = || unsafe { IsWindowVisible(window).as_bool() && GetWindow(window, GW_OWNER).is_err() };
        if pid == search.pid && main() {
            search.windows.push(window);
        }
        BOOL(1)
    }
    let mut search = Search { pid, windows: Vec::new() };
    let _ = unsafe { EnumWindows(Some(one), LPARAM(&raw mut search as isize)) };
    let ask = |w: &HWND| unsafe { PostMessageW(Some(*w), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok();
    search.windows.iter().filter(|w| ask(w)).count() > 0
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    use super::*;

    fn start(script: &str) -> Child {
        Command::new("powershell.exe").args(["-NoProfile", "-Command", script]).spawn().unwrap()
    }

    async fn find(child: &Child) -> Process {
        let all = list("POWERSHELL").await.unwrap();
        assert!(all.memory_used > 0 && all.memory_used < all.memory_total && all.cpu <= 1.0);
        all.processes.into_iter().find(|p| p.pid == child.id()).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finds_measures_and_ends_its_own() {
        let script = "[Console]::Out.WriteLine('busy'); while ($true) {}";
        let mut busy = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // It may take long to start, and does not use the processor all the time then.
        let mut line = String::new();
        BufReader::new(busy.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "busy");
        let found = find(&busy).await;
        assert!(found.name.eq_ignore_ascii_case("powershell.exe") && found.can_end);
        assert!(found.cpu > 0.0 && found.memory > 0, "{found:?}");
        assert_eq!(end(&format!("{}-1", busy.id()), true).unwrap_err().code, ErrorCode::NotFound);
        end(&found.id, true).unwrap();
        assert_eq!(busy.wait().unwrap().code(), Some(1));
        assert_eq!(end(&found.id, true).unwrap_err().code, ErrorCode::NotFound);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn asks_a_window_to_close() {
        let form = "Add-Type -AssemblyName System.Windows.Forms; \
            [Windows.Forms.Application]::Run((New-Object Windows.Forms.Form)); exit 7";
        let mut child = start(form);
        let id = find(&child).await.id;
        let until = Instant::now() + Duration::from_secs(60);
        // The window needs a moment to appear.
        while let Err(e) = end(&id, false) {
            assert_eq!(e.code, ErrorCode::Unavailable, "{e}");
            assert!(Instant::now() < until && child.try_wait().unwrap().is_none(), "{e}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // It ended by itself, not by force.
        while child.try_wait().unwrap().is_none() && Instant::now() < until {
            let _ = end(&id, false);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let code = child.try_wait().unwrap().and_then(|s| s.code());
        let _ = child.kill();
        assert_eq!(code, Some(7));
    }

    #[test]
    fn keeps_the_system_and_what_it_runs_in() {
        let all = all().unwrap();
        let above = above(&all);
        assert!(above.contains(&std::process::id()) && above.len() > 1);
        for p in &all {
            let kept = above.contains(&p.pid) || SESSION.contains(&p.name.to_lowercase().as_str());
            if kept {
                assert!(hold(p, &above).is_err(), "{}", p.name);
            }
        }
        // Services run as another user, and it says so.
        let others = all.iter().filter_map(|p| hold(p, &above).err());
        assert!(others.into_iter().any(|e| e.message.contains("belongs to another user")));
        assert!(all.iter().any(|p| p.name.eq_ignore_ascii_case("csrss.exe")));
        let me = all.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(end(&me.id(), true).unwrap_err().code, ErrorCode::Forbidden);
        for wrong in ["", "-", "0-0", "4-0", "-1-5", "4294967295-1", "x-1"] {
            assert_eq!(end(wrong, true).unwrap_err().code, ErrorCode::NotFound, "{wrong}");
        }
    }

    #[test]
    fn a_later_process_is_not_a_parent() {
        let process = |pid, parent, start| Found {
            pid,
            parent,
            name: String::new(),
            seen: Some(Seen { start, ticks: 0, memory: 0 }),
        };
        let me = std::process::id();
        let (a, b) = (me.wrapping_add(1), me.wrapping_add(2));
        assert_eq!(above(&[process(me, a, 9), process(a, b, 5), process(b, 0, 7)]), HashSet::from([me, a]));
        // Two that name each other do not go on forever.
        assert_eq!(above(&[process(me, a, 9), process(a, me, 9)]), HashSet::from([me, a]));
    }
}
