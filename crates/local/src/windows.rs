//! Named pipes. The address is a file in the directory of the user that has the
//! name of the pipe. Everybody on the computer sees the pipes there are, so both
//! sides look who the other one is: the pipe lets in only its user, and a
//! program talks only to a pipe that belongs to its own user.

// Every call into the system is unsafe there.
#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_BUSY, ERROR_SHARING_VIOLATION, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{BOOL, PCWSTR, PWSTR};

pub type Incoming = NamedPipeServer;
pub type Outgoing = NamedPipeClient;

const PREFIX: &str = r"\\.\pipe\remoteanything-";

/// How long to wait for a free place at the pipe.
const BUSY: Duration = Duration::from_secs(5);

/// The user of this process as text, such as `S-1-5-21-…-1001`.
pub fn user() -> io::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        // Aligned for the structure at its beginning.
        let mut buffer = [0u64; 32];
        let mut size = 0;
        let result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        result?;
        text_of((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

unsafe fn text_of(sid: PSID) -> io::Result<String> {
    unsafe {
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text)?;
        let result = text.to_string().map_err(io::Error::other);
        LocalFree(Some(HLOCAL(text.0.cast())));
        result
    }
}

/// A new name at every start. Anybody can make a pipe of any free name, so one
/// that is known before could be taken before the agent starts.
fn name() -> io::Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(format!("{PREFIX}{:032x}", u128::from_ne_bytes(random)))
}

/// A description of who may do what, freed with it.
pub struct Security(PSECURITY_DESCRIPTOR);

// Nothing changes it after it was made.
unsafe impl Send for Security {}
unsafe impl Sync for Security {}

impl Security {
    fn parse(text: &str) -> io::Result<Security> {
        let mut made = PSECURITY_DESCRIPTOR::default();
        let text = wide(OsStr::new(text));
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut made,
                None,
            )?;
        }
        Ok(Security(made))
    }

    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            LocalFree(Some(HLOCAL(self.0.0)));
        }
    }
}

/// Everything for this user, nothing for others.
pub fn private() -> io::Result<Security> {
    let user = user()?;
    Security::parse(&format!("O:{user}D:P(A;;GA;;;{user})"))
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

pub async fn connect(address: &Path) -> io::Result<Outgoing> {
    let name = std::fs::read_to_string(address)?;
    // Never another file, whatever is written there.
    if !name.starts_with(PREFIX) {
        return Err(io::ErrorKind::NotFound.into());
    }
    let until = tokio::time::Instant::now() + BUSY;
    let pipe = loop {
        match ClientOptions::new().open(&name) {
            Err(e) if is(&e, ERROR_PIPE_BUSY.0) && tokio::time::Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            result => break result?,
        }
    };
    if owner(&pipe)? != user()? {
        let text = "the pipe of the agent belongs to another user";
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, text));
    }
    Ok(pipe)
}

fn owner(pipe: &NamedPipeClient) -> io::Result<String> {
    unsafe {
        let (mut sid, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut sid),
            None,
            None,
            None,
            Some(&mut all),
        )
        .ok()?;
        let _free = Security(all);
        text_of(sid)
    }
}

fn is(e: &io::Error, code: u32) -> bool {
    e.raw_os_error() == Some(code as i32)
}

pub struct Listener {
    name: String,
    security: Security,
    /// While it is open, no other agent can write there, only `forget` it.
    _address: File,
    /// Waits for the next program. There is always one, or the name would be free.
    next: NamedPipeServer,
}

impl Listener {
    /// Fails if another agent is running.
    pub async fn bind(address: &Path) -> Result<Listener> {
        let security = private()?;
        let mut options = File::options();
        options.write(true).create(true).truncate(true).share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0);
        let mut file = match options.open(address) {
            Err(e) if is(&e, ERROR_SHARING_VIOLATION.0) => {
                anyhow::bail!("another remoteanythingd is already running ({})", address.display())
            }
            result => result.with_context(|| format!("cannot open {}", address.display()))?,
        };
        let name = name()?;
        let next = serve(&name, &security, true).context("cannot open a pipe")?;
        file.write_all(name.as_bytes())?;
        Ok(Listener { name, security, _address: file, next })
    }

    /// The next program of the same user.
    pub async fn accept(&mut self) -> io::Result<Incoming> {
        let connected = self.next.connect().await;
        let new = serve(&self.name, &self.security, false)?;
        let stream = std::mem::replace(&mut self.next, new);
        connected.map(|()| stream)
    }
}

fn serve(name: &str, security: &Security, first: bool) -> io::Result<NamedPipeServer> {
    let mut attributes = security.attributes();
    let mut options = ServerOptions::new();
    options.first_pipe_instance(first).reject_remote_clients(true);
    // The attributes live until the call returns, and the system copies them.
    unsafe { options.create_with_security_attributes_raw(name, (&raw mut attributes).cast()) }
}

/// The pipe disappears with its last instance, the file with its name does not.
pub fn forget(address: &Path) {
    let _ = std::fs::remove_file(address);
}

/// What is in it later inherits the same.
pub fn create_private(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    make_private(dir)
}

/// For this user and the system itself, whatever the directory above says.
pub fn make_private(dir: &Path) -> io::Result<()> {
    let user = user()?;
    let security = Security::parse(&format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)"))?;
    let name = wide(dir.as_os_str());
    unsafe {
        let (mut present, mut default) = (BOOL::default(), BOOL::default());
        let mut list: *mut ACL = std::ptr::null_mut();
        GetSecurityDescriptorDacl(security.0, &mut present, &mut list, &mut default)?;
        SetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(list),
            None,
        )
        .ok()?;
    }
    Ok(())
}
