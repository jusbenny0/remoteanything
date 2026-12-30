//! What starts together ends together: a job of the system.

use std::path::PathBuf;

use tokio::process::{Child, Command};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenIntegrityLevel,
};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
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

/// Kills everything the program started when dropped.
pub struct Group(Option<Owned>);

impl Group {
    /// What the program started before this call is not in it. There is hardly
    /// time for that: the system still loads it.
    pub fn of(child: &Child) -> Group {
        let Some(process) = child.raw_handle() else { return Group(None) };
        let job = unsafe { CreateJobObjectW(None, None) }.map(Owned);
        let job = job.and_then(|job| {
            unsafe { AssignProcessToJobObject(job.0, HANDLE(process)) }?;
            Ok(job)
        });
        Group(job.inspect_err(|e| tracing::warn!("a program is not in a job: {e}")).ok())
    }

    /// Lets everything live.
    pub fn leave(mut self) {
        self.0 = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(job) = &self.0 {
            let _ = unsafe { TerminateJobObject(job.0, 1) };
        }
    }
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
