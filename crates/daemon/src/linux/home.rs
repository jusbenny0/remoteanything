//! Which networks are home. The person chooses them in `remoteanything-setup`,
//! NetworkManager tells whether the computer is in one of them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;

use crate::files;

const MANAGER: &str = "org.freedesktop.NetworkManager";
/// `NM_ACTIVE_CONNECTION_STATE_ACTIVATED`
const ACTIVATED: u32 = 2;

/// Why the local network is not used although nothing is wrong.
pub const NONE_CHOSEN: &str = "no home network is chosen";
pub const ANOTHER: &str = "this network is not chosen as home";

const NO_TAILSCALE: &str = "# no tailscale";

pub struct HomeNetworks {
    path: PathBuf,
    bus: Option<zbus::Connection>,
}

impl HomeNetworks {
    pub fn new(config: &Path) -> HomeNetworks {
        HomeNetworks { path: config.join("home-networks"), bus: None }
    }

    /// `remoteanything-setup --no-tailscale` leaves a line in the same file.
    pub fn refuses_tailscale(&self) -> bool {
        let file = files::read_optional(&self.path).ok().flatten().unwrap_or_default();
        String::from_utf8_lossy(&file).lines().any(|line| line == NO_TAILSCALE)
    }

    /// Interfaces that are in a home network right now, or why there is none.
    pub async fn interfaces(&mut self) -> Result<BTreeSet<String>, String> {
        let file = files::read_optional(&self.path).map_err(|e| e.to_string())?.unwrap_or_default();
        let chosen = chosen(&String::from_utf8_lossy(&file));
        if chosen.is_empty() {
            return Err(NONE_CHOSEN.into());
        }
        let found = self.ask(&chosen).await;
        if found.is_err() {
            self.bus = None;
        }
        match found {
            Ok(home) if home.is_empty() => Err(ANOTHER.into()),
            Ok(home) => Ok(home),
            Err(e) => Err(format!("NetworkManager does not tell which network this is ({e})")),
        }
    }

    async fn ask(&mut self, chosen: &BTreeSet<String>) -> zbus::Result<BTreeSet<String>> {
        let bus = match &self.bus {
            Some(b) => b,
            None => {
                let builder = zbus::connection::Builder::system()?.method_timeout(Duration::from_secs(3));
                self.bus.insert(builder.build().await?)
            }
        };
        let manager = proxy(bus, "/org/freedesktop/NetworkManager", MANAGER).await?;
        let mut home = BTreeSet::new();
        for active in manager.get_property::<Vec<OwnedObjectPath>>("ActiveConnections").await? {
            // One that ends right now has no properties any more.
            let _ = add(bus, active.as_str(), chosen, &mut home).await;
        }
        Ok(home)
    }
}

async fn add(
    bus: &zbus::Connection,
    active: &str,
    chosen: &BTreeSet<String>,
    home: &mut BTreeSet<String>,
) -> zbus::Result<()> {
    let active = proxy(bus, active, "org.freedesktop.NetworkManager.Connection.Active").await?;
    if !chosen.contains(&active.get_property::<String>("Uuid").await?)
        || active.get_property::<u32>("State").await? != ACTIVATED
    {
        return Ok(());
    }
    for device in active.get_property::<Vec<OwnedObjectPath>>("Devices").await? {
        let device = proxy(bus, device.as_str(), "org.freedesktop.NetworkManager.Device").await?;
        home.insert(device.get_property("Interface").await?);
    }
    Ok(())
}

async fn proxy<'a>(
    bus: &zbus::Connection,
    path: &str,
    interface: &'static str,
) -> zbus::Result<zbus::Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(MANAGER)?
        .path(path.to_string())?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

/// One UUID per line; what follows is its name, for people.
fn chosen(file: &str) -> BTreeSet<String> {
    let lines = file.lines().filter(|line| !line.trim_start().starts_with('#'));
    lines.filter_map(|line| line.split_whitespace().next()).map(str::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_chosen_networks() {
        let file = "# comment\n\n11111111-AAAA Home 5 GHz\n  22222222-bbbb\n#33333333-cccc\n";
        assert_eq!(chosen(file), BTreeSet::from(["11111111-aaaa".into(), "22222222-bbbb".into()]));
    }

    #[test]
    fn tailscale_can_be_turned_off_there() {
        let dir = tempfile::tempdir().unwrap();
        let home = HomeNetworks::new(dir.path());
        assert!(!home.refuses_tailscale());
        std::fs::write(dir.path().join("home-networks"), "11111111-aaaa Home\n# no tailscale\n").unwrap();
        assert!(home.refuses_tailscale());
    }

    #[tokio::test]
    async fn nothing_is_home_until_somebody_says_so() {
        let dir = tempfile::tempdir().unwrap();
        assert!(HomeNetworks::new(dir.path()).interfaces().await.is_err());
    }
}
