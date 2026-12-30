//! What starts together ends together: a job of the system.

use std::io;
use std::path::PathBuf;

use tokio::process::{Child, Command};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenIntegrityLevel,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, GetCurrentProcess, OpenProcess, OpenProcessToken, OpenThread,
    PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread, THREAD_SUSPEND_RESUME,
};

use super::programs::{home, is_path, program};

/// Closes itself.
pub struct Owned(pub HANDLE);

// A handle belongs to the process, not to a thread.
unsafe impl Send for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Kills everything the program started when dropped. The system does the same
/// if the agent itself ends without that.
pub struct Group(Option<Owned>);

impl Group {
    /// The program runs only once it is in the job, so nothing that it starts
    /// can be outside.
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Group)> {
        let job = Owned(unsafe { CreateJobObjectW(None, None) }?);
        limit(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        command.creation_flags((CREATE_NO_WINDOW | CREATE_SUSPENDED).0);
        let mut child = command.spawn()?;
        let ready = || -> io::Result<()> {
            let (Some(process), Some(pid)) = (child.raw_handle(), child.id()) else {
                return Err(io::Error::other("the program is gone"));
            };
            unsafe { AssignProcessToJobObject(job.0, HANDLE(process)) }?;
            resume(pid)
        };
        if let Err(e) = ready() {
            // It never ran, and nobody else would end it.
            let _ = child.start_kill();
            return Err(e);
        }
        Ok((child, Group(Some(job))))
    }

    /// Lets everything live.
    pub fn leave(mut self) {
        if let Some(job) = self.0.take()
            && let Err(e) = limit(&job, JOB_OBJECT_LIMIT(0))
        {
            tracing::warn!("what a program left in the background ends with the agent: {e}");
            std::mem::forget(job);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(job) = &self.0 {
            let _ = unsafe { TerminateJobObject(job.0, 1) };
        }
    }
}

fn limit(job: &Owned, flags: JOB_OBJECT_LIMIT) -> io::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = flags;
    let size = size_of_val(&limits) as u32;
    let kind = JobObjectExtendedLimitInformation;
    unsafe { SetInformationJobObject(job.0, kind, (&raw const limits).cast(), size) }?;
    Ok(())
}

/// Lets a program go that was started suspended. It has one thread so far.
fn resume(pid: u32) -> io::Result<()> {
    let list = Owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }?);
    let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..THREADENTRY32::default() };
    let mut next = unsafe { Thread32First(list.0, &mut entry) };
    while next.is_ok() {
        if entry.th32OwnerProcessID == pid {
            let thread = Owned(unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID) }?);
            let failed = unsafe { ResumeThread(thread.0) } == u32::MAX;
            return if failed { Err(io::Error::last_os_error()) } else { Ok(()) };
        }
        next = unsafe { Thread32Next(list.0, &mut entry) };
    }
    Err(io::Error::other("the program has no thread"))
}

/// Exactly the file that an approval was given for: Windows itself would look
/// in other folders first.
pub fn started(name: &str) -> Command {
    let found = if is_path(name) {
        Some(home().join(name))
    } else {
        program(name, &std::env::var_os("PATH").unwrap_or_default())
    };
    // There is no such file there, or it would have been found.
    Command::new(found.unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\not-installed").join(name)))
}

/// Without a black window for programs that have one.
pub fn separate(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0);
}

/// Output of a program: UTF-8, or what the command line of this country uses.
pub fn text(bytes: &[u8]) -> String {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        // Cut in the middle of a character.
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(),
        Err(_) => {
            // One unit for each byte is always enough.
            let mut wide = vec![0; bytes.len()];
            let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
            let count = unsafe { MultiByteToWideChar(CP_OEMCP, flags, bytes, Some(&mut wide)) };
            String::from_utf16_lossy(&wide[..count.max(0) as usize])
        }
    };
    text.replace("\r\n", "\n")
}

/// How much the system trusts a process: 0x2000 for usual ones, 0x3000 for
/// those that run as administrator.
fn trust(process: HANDLE) -> windows::core::Result<u32> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        let token = Owned(token);
        let mut buffer = [0u64; 16];
        let (size, mut used) = (size_of_val(&buffer) as u32, 0);
        let place = buffer.as_mut_ptr();
        GetTokenInformation(token.0, TokenIntegrityLevel, Some(place.cast()), size, &mut used)?;
        let sid = (*place.cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        Ok(*GetSidSubAuthority(sid, u32::from(*GetSidSubAuthorityCount(sid)) - 1))
    }
}

/// Whether Windows keeps us from controlling this process, because it runs as
/// administrator and we do not.
pub fn is_above_us(pid: u32) -> bool {
    let Ok(own) = trust(unsafe { GetCurrentProcess() }) else { return false };
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    // Those above do not show it to everybody.
    trust(Owned(process).0).map_or(own < 0x3000, |other| other > own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_output() {
        assert_eq!(text("příliš\r\nkůň".as_bytes()), "příliš\nkůň");
        assert_eq!(text(&[b'a', 0xc5]), "a");
        assert_eq!(text(&[b'a', 0xff, b'b']).chars().count(), 3);
        assert!(!is_above_us(std::process::id()));
    }
}
