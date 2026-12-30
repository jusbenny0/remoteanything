//! Which networks are home. Windows itself asks people that: a network is
//! private or public. Only private ones count, and those written down in
//! `home-networks`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use windows::Win32::Networking::NetworkListManager::{
    INetwork, INetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PRIVATE,
    NetworkListManager,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

use super::net::name_of;
use crate::files;

/// Why the local network is not used although nothing is wrong.
pub const NONE_CHOSEN: &str = "this computer is in no network";
pub const ANOTHER: &str = "Windows treats this network as public";

pub struct HomeNetworks {
    path: PathBuf,
}

/// A network that the computer is in now.
pub struct Network {
    /// Stays the same as long as Windows remembers the network.
    pub id: String,
    pub name: String,
    pub is_private: bool,
    /// Names of its interfaces.
    pub interfaces: Vec<String>,
}

impl HomeNetworks {
    pub fn new(config: &Path) -> HomeNetworks {
        HomeNetworks { path: config.join("home-networks") }
    }

    /// There is no such choice here yet.
    pub fn refuses_tailscale(&self) -> bool {
        false
    }

    /// Interfaces that are in a home network right now, or why there is none.
    pub async fn interfaces(&mut self) -> Result<BTreeSet<String>, String> {
        let file = files::read_optional(&self.path).map_err(|e| e.to_string())?.unwrap_or_default();
        let chosen = chosen(&String::from_utf8_lossy(&file));
        let all = tokio::task::spawn_blocking(networks).await.map_err(|e| e.to_string())?;
        let all = all.map_err(|e| format!("Windows does not tell which network this is ({e})"))?;
        if all.is_empty() {
            return Err(NONE_CHOSEN.into());
        }
        let home = all.into_iter().filter(|n| n.is_private || chosen.contains(&n.id));
        let home: BTreeSet<String> = home.flat_map(|n| n.interfaces).collect();
        if home.is_empty() { Err(ANOTHER.into()) } else { Ok(home) }
    }
}

/// The networks the computer is in.
pub fn networks() -> windows::core::Result<Vec<Network>> {
    super::with_com();
    let mut found = Vec::new();
    unsafe {
        let manager: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let all = manager.GetNetworks(NLM_ENUM_NETWORK_CONNECTED)?;
        loop {
            let (mut next, mut count) = ([None::<INetwork>], 0);
            all.Next(&mut next, Some(&mut count))?;
            let [Some(network)] = next else { break };
            // One that ends right now has no properties any more.
            found.extend(describe(&network).ok());
        }
    }
    Ok(found)
}

unsafe fn describe(network: &INetwork) -> windows::core::Result<Network> {
    unsafe {
        let mut interfaces = Vec::new();
        let all = network.GetNetworkConnections()?;
        loop {
            let (mut next, mut count) = ([None], 0);
            all.Next(&mut next, Some(&mut count))?;
            let [Some(connection)] = next else { break };
            interfaces.extend(connection.GetAdapterId().ok().and_then(|id| name_of(&id)));
        }
        Ok(Network {
            id: format!("{:?}", network.GetNetworkId()?).to_lowercase(),
            name: network.GetName()?.to_string(),
            is_private: network.GetCategory()? == NLM_NETWORK_CATEGORY_PRIVATE,
            interfaces,
        })
    }
}

/// One ID per line; what follows is its name, for people.
fn chosen(file: &str) -> BTreeSet<String> {
    let lines = file.lines().filter(|line| !line.trim_start().starts_with('#'));
    let ids = lines.filter_map(|line| line.split_whitespace().next());
    ids.map(|id| id.trim_matches(['{', '}']).to_lowercase()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_chosen_networks() {
        let file = "# comment\r\n\r\n{11111111-AAAA} Home 5 GHz\r\n  22222222-bbbb\r\n#33333333-cccc\r\n";
        assert_eq!(chosen(file), BTreeSet::from(["11111111-aaaa".into(), "22222222-bbbb".into()]));
    }

    #[test]
    fn windows_tells_its_networks() {
        for network in networks().unwrap() {
            assert_eq!(network.id.len(), 36, "{}", network.id);
        }
    }
}
