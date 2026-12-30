//! Running programs, read from `/proc`. Only names are passed on: a command
//! line may contain a password.

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::time::Duration;

use remoteanything_protocol::computer::{Process, Processes};
use remoteanything_protocol::message::ErrorCode;
use rustix::process::{Pid, PidfdFlags, Signal, getuid, pidfd_open, pidfd_send_signal};

use crate::error::Failure;

const MAX: usize = 200;
/// Between the two looks that the load is computed from.
const MEASURE: Duration = Duration::from_millis(300);
/// Without these the session ends, and with it everything that is not saved.
const SESSION: &[&str] = &[
    "systemd",
    "(sd-pam)",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-launch",
    "kwin_wayland",
    "kwin_wayland_wrapper",
    "kwin_x11",
    "startplasma-wayland",
    "startplasma-x11",
    "ksmserver",
    "plasma_session",
    "gnome-shell",
    "gnome-session-binary",
    "gnome-session-service",
    "gdm-wayland-session",
    "gdm-x-session",
    "sddm-helper",
    "Xorg",
    "Xwayland",
    "sway",
    "Hyprland",
    "niri",
    "labwc",
    "cosmic-comp",
    "cosmic-session",
];

struct Found {
    pid: u32,
    parent: u32,
    /// Since the computer started, in ticks.
    start: u64,
    ticks: u64,
    name: String,
    memory: u64,
    own: bool,
}

impl Found {
    fn id(&self) -> String {
        format!("{}-{}", self.pid, self.start)
    }
}

/// The part of `/proc/PID/stat` that is needed: name, parent, ticks, start.
fn parse(stat: &str) -> Option<(&str, u32, u64, u64)> {
    // The name may contain anything, also brackets and spaces.
    let (head, tail) = stat.rsplit_once(')')?;
    let name = head.split_once('(')?.1;
    let fields: Vec<&str> = tail.split_ascii_whitespace().collect();
    let number = |i: usize| fields.get(i)?.parse::<u64>().ok();
    Some((name, u32::try_from(number(1)?).ok()?, number(11)? + number(12)?, number(19)?))
}

fn read(pid: u32) -> Option<Found> {
    let dir = format!("/proc/{pid}");
    let text = |file: &str| {
        std::fs::read(format!("{dir}/{file}")).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let own = std::fs::metadata(&dir).ok()?.uid() == getuid().as_raw();
    let stat = text("stat")?;
    let (short, parent, ticks, start) = parse(&stat)?;
    // The kernel cuts names after 15 bytes, the first argument has all of it.
    let line = text("cmdline").unwrap_or_default();
    let first = line.split('\0').next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let whole = short.len() >= 15 && first.starts_with(short) && !first.contains(' ');
    let name = if whole { first } else { short };
    let name = name.chars().filter(|c| !c.is_control()).take(100).collect();
    // Without what is shared with others, or every program would seem huge.
    let pages: Vec<u64> =
        text("statm").unwrap_or_default().split(' ').map_while(|n| n.trim().parse().ok()).collect();
    let pages = pages.get(1).unwrap_or(&0).saturating_sub(*pages.get(2).unwrap_or(&0));
    let memory = pages * rustix::param::page_size() as u64;
    Some(Found { pid, parent, start, ticks, name, memory, own })
}

/// All but the threads of the kernel.
fn all() -> Vec<Found> {
    let entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = entries.filter_map(|e| e.file_name().to_str()?.parse().ok());
    pids.filter_map(read).filter(|p| p.pid != 2 && p.parent != 2).collect()
}

/// Ticks of all processors, busy and in total.
fn processors() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let line = text.lines().next().unwrap_or_default();
    // What guests use is already part of the first two.
    let ticks: Vec<u64> = line.split_ascii_whitespace().skip(1).take(8).flat_map(str::parse).collect();
    let total = ticks.iter().sum();
    let idle: u64 = ticks.iter().skip(3).take(2).sum();
    (total - idle, total)
}

/// Used and in total.
fn memory() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let value = |name: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
        line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) * 1024
    };
    let total = value("MemTotal");
    (total.saturating_sub(value("MemAvailable")), total)
}

/// The agent and what it runs in.
fn above() -> HashSet<u32> {
    let mut found = HashSet::new();
    let mut pid = std::process::id();
    while pid > 0 && found.insert(pid) {
        pid = read(pid).map_or(0, |p| p.parent);
    }
    found
}

fn can_end(p: &Found, above: &HashSet<u32>) -> bool {
    p.own && !above.contains(&p.pid) && !SESSION.contains(&p.name.as_str())
}

pub async fn list(search: &str) -> Result<Processes, Failure> {
    let look = || (processors(), all());
    let blocking = |e| Failure::failed(format!("processes cannot be read: {e}"));
    let (before, old) = tokio::task::spawn_blocking(look).await.map_err(blocking)?;
    tokio::time::sleep(MEASURE).await;
    let search = search.to_lowercase();
    let work = move || {
        let (after, now) = look();
        let old: HashMap<(u32, u64), u64> = old.iter().map(|p| ((p.pid, p.start), p.ticks)).collect();
        let passed = after.1.saturating_sub(before.1).max(1) as f64;
        let share = |ticks: u64| (ticks as f64 / passed).clamp(0.0, 1.0);
        let above = above();
        let fits = now.into_iter().filter(|p| p.name.to_lowercase().contains(&search));
        let mut processes: Vec<Process> = fits
            .map(|p| Process {
                id: p.id(),
                cpu: share(p.ticks.saturating_sub(*old.get(&(p.pid, p.start)).unwrap_or(&p.ticks))),
                can_end: can_end(&p, &above),
                pid: p.pid,
                memory: p.memory,
                name: p.name,
            })
            .collect();
        processes.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        let found = processes.len() as u32;
        processes.truncate(MAX);
        let (memory_used, memory_total) = memory();
        let cpu = share(after.0.saturating_sub(before.0));
        Processes { cpu, memory_used, memory_total, processes, found }
    };
    tokio::task::spawn_blocking(work).await.map_err(blocking)
}

/// Asks a program to end, or ends it. Returns its name.
pub fn end(id: &str, force: bool) -> Result<String, Failure> {
    let missing = || Failure::not_found("this process does not run any more");
    let pid = id.split_once('-').and_then(|(pid, _)| pid.parse::<u32>().ok()).ok_or_else(missing)?;
    let raw = i32::try_from(pid).ok().and_then(Pid::from_raw).ok_or_else(missing)?;
    // Held before the check, so the signal cannot reach a later process.
    let handle = pidfd_open(raw, PidfdFlags::empty()).map_err(|_| missing())?;
    let found = read(pid).filter(|p| p.id() == id).ok_or_else(missing)?;
    if !can_end(&found, &above()) {
        return Err(Failure::new(
            ErrorCode::Forbidden,
            format!("{} belongs to the system or the session", found.name),
        ));
    }
    let signal = if force { Signal::KILL } else { Signal::TERM };
    pidfd_send_signal(&handle, signal).map_err(Failure::failed)?;
    Ok(found.name)
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn strange_names_do_not_move_the_fields() {
        let rest = "S 7 1 1 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 1 0 5555 1 1";
        for name in ["a", "a) S 1 (b", "(sd-pam)", ""] {
            assert_eq!(parse(&format!("42 ({name}) {rest}")), Some((name, 7, 42, 5555)), "{name:?}");
        }
        assert_eq!(parse("42 (a) S 7"), None);
        assert_eq!(parse(""), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finds_measures_and_ends_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("remoteanything-try-this");
        std::os::unix::fs::symlink("/bin/sh", &program).unwrap();
        let start = |script: &str| std::process::Command::new(&program).args(["-c", script]).spawn().unwrap();
        // One works, the other ignores a polite request.
        let mut busy = start("while :; do :; done");
        let mut deaf = start("trap '' TERM; while :; do sleep 0.1; done");
        tokio::time::sleep(Duration::from_millis(200)).await;
        let all = list("EANYTHING-TRY-T").await.unwrap();
        assert_eq!((all.found, all.processes.len()), (2, 2));
        let first = &all.processes[0];
        assert_eq!((first.pid, first.name.as_str()), (busy.id(), "remoteanything-try-this"));
        assert!(first.cpu > 0.0 && first.cpu <= all.cpu + 0.05 && first.can_end);
        assert!(all.memory_used > 0 && all.memory_used < all.memory_total);

        assert_eq!(end(&format!("{}-1", busy.id()), true).unwrap_err().code, ErrorCode::NotFound);
        end(&first.id, false).unwrap();
        assert_eq!(busy.wait().unwrap().signal(), Some(15));
        assert!(end(&first.id, false).is_err());
        let second = &all.processes[1].id;
        end(second, false).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(deaf.try_wait().unwrap().is_none());
        end(second, true).unwrap();
        assert_eq!(deaf.wait().unwrap().signal(), Some(9));
    }

    #[test]
    fn keeps_what_it_runs_in() {
        for pid in [1, std::process::id(), std::os::unix::process::parent_id()] {
            assert!(!can_end(&read(pid).unwrap(), &above()), "{pid}");
        }
        for wrong in ["", "-", "0-0", "-1-5", "4294967295-1", "x-1"] {
            assert!(end(wrong, true).is_err(), "{wrong}");
        }
    }
}
