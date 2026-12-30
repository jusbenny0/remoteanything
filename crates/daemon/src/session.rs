//! The desktop session of the user, as `logind` knows it.

use crate::error::Failure;

const LOGIND: &str = "org.freedesktop.login1";

/// Whether the screen is locked. If that cannot be found out, it is an error,
/// because what depends on it shows something private.
pub async fn is_locked() -> Result<bool, Failure> {
    let unknown = |e: zbus::Error| Failure::unavailable(format!("the session is unknown: {e}"));
    let bus = zbus::Connection::system().await.map_err(unknown)?;
    let proxy = async |path: &str, interface: &str| {
        zbus::Proxy::new(&bus, LOGIND, path.to_string(), format!("{LOGIND}.{interface}")).await
    };
    let user = proxy("/org/freedesktop/login1/user/self", "User").await.map_err(unknown)?;
    let (id, path): (String, zbus::zvariant::OwnedObjectPath) =
        user.get_property("Display").await.map_err(unknown)?;
    if id.is_empty() {
        return Err(Failure::unavailable("nobody is logged in at the screen"));
    }
    let session = proxy(path.as_str(), "Session").await.map_err(unknown)?;
    session.get_property("LockedHint").await.map_err(unknown)
}
