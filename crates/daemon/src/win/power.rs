//! Locks the session or changes the power state.

use std::time::Duration;

use remoteanything_protocol::message::{PowerAction, PowerReport};

use crate::error::Failure;

pub const OFFERED: bool = true;

/// Sleeping returns only when the computer is awake again. What goes wrong does
/// so at once.
const SOON: Duration = Duration::from_secs(1);

/// What the computer can do, as far as it matters here.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Abilities {
    sleep: bool,
    /// Sleeps whenever the screen is off, and only so ("modern standby").
    standby: bool,
    hibernate: bool,
    /// Whether this user may shut the computer down.
    permitted: bool,
}

/// `yes`, `no` if it is forbidden or `na` if the computer cannot do it.
fn allowed(action: PowerAction, can: Abilities) -> &'static str {
    let possible = match action {
        PowerAction::Suspend => can.sleep || can.standby,
        PowerAction::Hibernate => can.hibernate,
        // It would sleep instead.
        PowerAction::ScreenOff => !can.standby,
        PowerAction::Lock | PowerAction::LogOut | PowerAction::Reboot | PowerAction::PowerOff => true,
    };
    let needs_right = match action {
        PowerAction::Suspend => can.sleep,
        PowerAction::Hibernate | PowerAction::Reboot | PowerAction::PowerOff => true,
        PowerAction::Lock | PowerAction::LogOut | PowerAction::ScreenOff => false,
    };
    match (possible, needs_right && !can.permitted) {
        (false, _) => "na",
        (true, true) => "no",
        (true, false) => "yes",
    }
}

/// With `dry_run` it only tells whether it would be allowed.
pub async fn run(action: PowerAction, dry_run: bool) -> Result<PowerReport, Failure> {
    let can = system::abilities()?;
    let allowed = allowed(action, can);
    if !dry_run {
        match allowed {
            "yes" => {}
            "no" => return Err(Failure::unavailable("Windows does not let this user do that")),
            _ => return Err(Failure::unavailable("this computer cannot do that")),
        }
        let work = tokio::task::spawn_blocking(move || system::perform(action, can));
        // Without an answer it is on its way.
        if let Ok(done) = tokio::time::timeout(SOON, work).await {
            let done = done.map_err(|_| Failure::failed("the power state was not changed"))?;
            done.map_err(|e| Failure::failed(format!("Windows refused: {e}")))?;
        }
    }
    Ok(PowerReport { action, performed: !dry_run, allowed: allowed.into() })
}

mod system {
    use windows::Win32::Foundation::{ERROR_SUCCESS, GetLastError, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
        SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::Owned;

    use super::Abilities;
    use crate::error::Failure;

    pub fn abilities() -> Result<Abilities, Failure> {
        let mut can = SYSTEM_POWER_CAPABILITIES::default();
        if !unsafe { GetPwrCapabilities(&mut can) } {
            return Err(Failure::unavailable("Windows does not tell what the computer can do"));
        }
        let sleep = can.SystemS1 || can.SystemS2 || can.SystemS3;
        Ok(Abilities {
            sleep,
            standby: can.AoAc && !sleep,
            hibernate: can.SystemS4 && can.HiberFilePresent,
            permitted: permit().unwrap_or(false),
        })
    }

    /// Every program has to switch this right on before it may use it.
    fn permit() -> windows::core::Result<bool> {
        let mut token = HANDLE::default();
        unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
            let token = Owned::new(token);
            let mut right = LUID::default();
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut right)?;
            let wanted = LUID_AND_ATTRIBUTES { Luid: right, Attributes: SE_PRIVILEGE_ENABLED };
            let wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [wanted] };
            AdjustTokenPrivileges(*token, false, Some(&wanted), 0, None, None)?;
            // It also succeeds if the user does not have the right.
            Ok(GetLastError() == ERROR_SUCCESS)
        }
    }

    /// Tests never get to the real one.
    #[cfg(test)]
    pub fn perform(action: super::PowerAction, _can: Abilities) -> windows::core::Result<()> {
        panic!("a test wanted {action:?}")
    }

    #[cfg(not(test))]
    pub fn perform(action: super::PowerAction, can: Abilities) -> windows::core::Result<()> {
        use remoteanything_protocol::message::PowerAction;
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::System::Power::SetSuspendState;
        use windows::Win32::System::Shutdown::{
            EWX_FORCEIFHUNG, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, ExitWindowsEx, LockWorkStation,
            SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
        };

        let screen_off = || {
            let off = (WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
            unsafe { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, off.0, off.1) }
        };
        // Programs may still ask whether to save, only those that hang are ended.
        let exit = |how| {
            let why = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
            unsafe { ExitWindowsEx(how | EWX_FORCEIFHUNG, why) }
        };
        let sleep = |deep| match unsafe { SetSuspendState(deep, false, false) } {
            true => Ok(()),
            false => Err(windows::core::Error::from_thread()),
        };
        match action {
            PowerAction::Lock => unsafe { LockWorkStation() },
            PowerAction::Suspend if can.standby => screen_off(),
            PowerAction::Suspend => sleep(false),
            PowerAction::Hibernate => sleep(true),
            PowerAction::LogOut => exit(EWX_LOGOFF),
            PowerAction::Reboot => exit(EWX_REBOOT),
            PowerAction::PowerOff => exit(EWX_POWEROFF),
            PowerAction::ScreenOff => screen_off(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [PowerAction; 7] = [
        PowerAction::Lock,
        PowerAction::Suspend,
        PowerAction::Hibernate,
        PowerAction::LogOut,
        PowerAction::Reboot,
        PowerAction::PowerOff,
        PowerAction::ScreenOff,
    ];

    #[test]
    fn tells_what_is_allowed() {
        let answers = |can| EVERY.map(|action| allowed(action, can));
        let desktop = Abilities { sleep: true, standby: false, hibernate: true, permitted: true };
        assert_eq!(answers(desktop), ["yes"; 7]);
        let guest = Abilities { permitted: false, ..desktop };
        assert_eq!(answers(guest), ["yes", "no", "no", "yes", "no", "no", "yes"]);
        let tablet = Abilities { sleep: false, standby: true, hibernate: false, permitted: true };
        assert_eq!(answers(tablet), ["yes", "yes", "na", "yes", "yes", "yes", "na"]);
        let server = Abilities { sleep: false, standby: false, hibernate: false, permitted: true };
        assert_eq!(answers(server), ["yes", "na", "na", "yes", "yes", "yes", "yes"]);
    }

    #[tokio::test]
    async fn a_dry_run_only_asks() {
        for action in EVERY {
            let report = run(action, true).await.unwrap();
            assert!(!report.performed && ["yes", "no", "na"].contains(&report.allowed.as_str()));
        }
        assert_eq!(run(PowerAction::Lock, true).await.unwrap().allowed, "yes");
    }
}
