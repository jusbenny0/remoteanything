//! Paired devices.

use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result};
use remoteanything_protocol::local::Device;
use remoteanything_protocol::message::Permission;

use crate::files;

pub struct Devices {
    path: PathBuf,
    list: Mutex<Vec<Device>>,
}

impl Devices {
    pub fn load(state: &std::path::Path) -> Result<Devices> {
        let path = state.join("devices.json");
        let list = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => Vec::new(),
        };
        Ok(Devices { path, list: Mutex::new(list) })
    }

    pub fn list(&self) -> Vec<Device> {
        self.list.lock().unwrap().clone()
    }

    pub fn get(&self, id: &str) -> Option<Device> {
        self.list.lock().unwrap().iter().find(|d| d.id == id).cloned()
    }

    /// Adds a device, replacing an earlier pairing with the same key.
    pub fn add(&self, device: Device) -> Result<()> {
        self.change(|list| {
            list.retain(|d| d.id != device.id);
            list.push(device);
            true
        })
        .map(|_| ())
    }

    /// Returns whether the device exists.
    pub fn permit(&self, id: &str, permissions: &[Permission], allowed: bool) -> Result<bool> {
        self.change(|list| {
            let Some(device) = list.iter_mut().find(|d| d.id == id) else { return false };
            device.permissions.retain(|p| !permissions.contains(p));
            if allowed {
                device.permissions.extend(permissions);
            }
            device.permissions.sort();
            device.permissions.dedup();
            true
        })
    }

    /// Returns whether the device existed.
    pub fn remove(&self, id: &str) -> Result<bool> {
        self.change(|list| {
            let before = list.len();
            list.retain(|d| d.id != id);
            list.len() != before
        })
    }

    /// Memory only changes once the file is written.
    fn change(&self, edit: impl FnOnce(&mut Vec<Device>) -> bool) -> Result<bool> {
        let mut list = self.list.lock().unwrap();
        let mut new = list.clone();
        let changed = edit(&mut new);
        if changed {
            files::write_private(&self.path, &serde_json::to_vec_pretty(&new)?)?;
            *list = new;
        }
        Ok(changed)
    }
}
