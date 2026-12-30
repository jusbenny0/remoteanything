//! The desktop session of the user, as `logind` knows it.

use futures_util::StreamExt;

use crate::error::Failure;

const LOGIND: &str = "org.freedesktop.login1";

/// The session at the screen. If it is unknown, that is an error, because what
/// depends on it shows something private.
async fn session() -> Result<zbus::Proxy<'static>, Failure> {
    let unknown = |e: zbus::Error| Failure::unavailable(format!("the session is unknown: {e}"));
    let bus = zbus::Connection::system().await.map_err(unknown)?;
    let proxy = async |path: String, interface: &str| {
        zbus::Proxy::new(&bus, LOGIND, path, format!("{LOGIND}.{interface}")).await
    };
    let user = proxy("/org/freedesktop/login1/user/self".into(), "User").await.map_err(unknown)?;
    let (id, path): (String, zbus::zvariant::OwnedObjectPath) =
        user.get_property("Display").await.map_err(unknown)?;
    if id.is_empty() {
        return Err(Failure::unavailable("nobody is logged in at the screen"));
    }
    proxy(path.to_string(), "Session").await.map_err(unknown)
}

pub async fn is_locked() -> Result<bool, Failure> {
    let locked = session().await?.get_property("LockedHint").await;
    locked.map_err(|e| Failure::unavailable(format!("the session is unknown: {e}")))
}

/// Returns when the screen is locked, or when nobody can tell any more.
pub async fn locked() {
    let Ok(session) = session().await else { return };
    let mut changes = session.receive_property_changed::<bool>("LockedHint").await;
    // The first one is the present value.
    while let Some(change) = changes.next().await {
        if change.get().await.unwrap_or(true) {
            return;
        }
    }
}
