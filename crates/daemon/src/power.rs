//! Locks the session or asks logind to change the power state.

use std::time::Duration;

use remoteanything_protocol::message::{PowerAction, PowerReport};
use zbus::zvariant::OwnedObjectPath;

use crate::error::Failure;

pub async fn run(action: PowerAction, dry_run: bool) -> Result<PowerReport, Failure> {
    let bus = zbus::connection::Builder::system()
        .map_err(Failure::unavailable)?
        .method_timeout(Duration::from_secs(5))
        .build()
        .await
        .map_err(|e| Failure::unavailable(format!("no system bus: {e}")))?;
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
        PowerAction::LogOut | PowerAction::ScreenOff => {
            return Err(Failure::unavailable("this action is not implemented yet"));
        }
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

/// The graphical session of this user. The daemon itself runs outside of it.
async fn session(manager: &zbus::Proxy<'_>) -> Result<OwnedObjectPath, Failure> {
    manager
        .call("GetSession", &("auto",))
        .await
        .map_err(|e| Failure::unavailable(format!("no graphical session: {e}")))
}
