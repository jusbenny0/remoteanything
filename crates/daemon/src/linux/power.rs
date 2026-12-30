//! Locks the session or asks logind to change the power state.

use std::time::Duration;

use remoteanything_protocol::message::{PowerAction, PowerReport};
use zbus::zvariant::OwnedObjectPath;

use super::brightness;
use crate::error::Failure;
use crate::process;
use crate::remotes::on_path;

async fn system_bus() -> Result<zbus::Connection, Failure> {
    let bus = zbus::connection::Builder::system().map_err(Failure::unavailable)?;
    let bus = bus.method_timeout(Duration::from_secs(5)).build().await;
    bus.map_err(|e| Failure::unavailable(format!("no system bus: {e}")))
}

pub async fn run(action: PowerAction, dry_run: bool) -> Result<PowerReport, Failure> {
    if matches!(action, PowerAction::LogOut | PowerAction::ScreenOff) {
        plasma(action, dry_run).await?;
        return Ok(PowerReport { action, performed: !dry_run, allowed: "yes".into() });
    }
    let bus = system_bus().await?;
    let manager = zbus::Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .map_err(Failure::unavailable)?;
    let method = match action {
        PowerAction::Lock => {
            let session = session(&manager).await?;
            if !dry_run {
                bus.call_method(
                    Some("org.freedesktop.login1"),
                    session.as_str(),
                    Some("org.freedesktop.login1.Session"),
                    "Lock",
                    &(),
                )
                .await
                .map_err(Failure::failed)?;
            }
            return Ok(PowerReport { action, performed: !dry_run, allowed: "yes".into() });
        }
        PowerAction::Suspend => "Suspend",
        PowerAction::Hibernate => "Hibernate",
        PowerAction::Reboot => "Reboot",
        PowerAction::PowerOff => "PowerOff",
        PowerAction::LogOut | PowerAction::ScreenOff => unreachable!("handled above"),
    };
    let allowed: String = manager.call(format!("Can{method}"), &()).await.map_err(Failure::unavailable)?;
    if !dry_run {
        if allowed != "yes" {
            return Err(Failure::unavailable(format!("the system does not allow {method}: {allowed}")));
        }
        // `false`: never wait for a password dialog nobody may see.
        let _: () = manager.call(method, &(false,)).await.map_err(Failure::failed)?;
    }
    Ok(PowerReport { action, performed: !dry_run, allowed })
}

/// What only the desktop can do. Written for KDE Plasma so far.
async fn plasma(action: PowerAction, dry_run: bool) -> Result<(), Failure> {
    let bus = brightness::session_bus().await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.map_err(Failure::unavailable)?;
    let runs = async |name: &'static str| {
        let name = zbus::names::BusName::from_static_str(name).expect("a valid name");
        dbus.name_has_owner(name).await.unwrap_or(false)
    };
    if action == PowerAction::LogOut {
        // Started on demand, so the session manager tells whether it works.
        if !runs("org.kde.ksmserver").await {
            return Err(Failure::unavailable("logging out needs KDE Plasma"));
        }
        if !dry_run {
            let name = Some("org.kde.Shutdown");
            bus.call_method(name, "/Shutdown", name, "logout", &()).await.map_err(Failure::failed)?;
        }
        return Ok(());
    }
    if !runs("org.kde.KWin").await {
        return Err(Failure::unavailable("turning the screen off needs KDE Plasma"));
    }
    screen_off("kscreen-doctor", dry_run).await
}

/// A dry run only looks for the program: it knows no harmless option that every
/// version accepts.
async fn screen_off(program: &str, dry_run: bool) -> Result<(), Failure> {
    if !on_path(program) {
        return Err(Failure::unavailable(format!("turning the screen off needs {program}")));
    }
    if !dry_run {
        process::run(&[program, "--dpms", "off"], Duration::from_secs(5)).await?;
    }
    Ok(())
}

pub async fn set_panel(name: &str, value: u32) -> Result<(), Failure> {
    let bus = system_bus().await?;
    let service = Some("org.freedesktop.login1");
    let path = "/org/freedesktop/login1/session/auto";
    let args = ("backlight", name, value);
    let interface = Some("org.freedesktop.login1.Session");
    bus.call_method(service, path, interface, "SetBrightness", &args).await.map_err(Failure::failed)?;
    Ok(())
}

/// The graphical session of this user. The daemon itself runs outside of it.
async fn session(manager: &zbus::Proxy<'_>) -> Result<OwnedObjectPath, Failure> {
    manager
        .call("GetSession", &("auto",))
        .await
        .map_err(|e| Failure::unavailable(format!("no graphical session: {e}")))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use remoteanything_protocol::message::ErrorCode;

    use super::*;

    #[tokio::test]
    async fn looking_for_the_screen_switch_does_not_start_it() {
        let dir = tempfile::tempdir().unwrap();
        let (tool, log) = (dir.path().join("tool"), dir.path().join("log"));
        let text = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\n[ \"$1\" != --version ] || {{ echo 'Unknown option' >&2; exit 1; }}\n",
            log.display()
        );
        std::fs::write(&tool, text).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tool = tool.to_str().unwrap();
        screen_off(tool, true).await.unwrap();
        assert!(!log.exists());
        screen_off(tool, false).await.unwrap();
        assert_eq!(std::fs::read_to_string(log).unwrap(), "--dpms off\n");
        let missing = screen_off("remoteanything-no-such-tool", true).await;
        assert_eq!(missing.unwrap_err().code, ErrorCode::Unavailable);
    }
}
