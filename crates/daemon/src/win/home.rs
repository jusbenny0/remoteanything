//! Which networks are home.

use std::collections::BTreeSet;
use std::path::Path;

/// Why the local network is not used although nothing is wrong.
pub const NONE_CHOSEN: &str = "no home network is chosen";
pub const ANOTHER: &str = "this network is not chosen as home";

pub struct HomeNetworks;

impl HomeNetworks {
    pub fn new(_config: &Path) -> HomeNetworks {
        HomeNetworks
    }

    /// There is no such choice here yet.
    pub fn refuses_tailscale(&self) -> bool {
        false
    }

    /// Interfaces that are in a home network right now, or why there is none.
    pub async fn interfaces(&mut self) -> Result<BTreeSet<String>, String> {
        Err(NONE_CHOSEN.into())
    }
}
