//! Installed applications.

use std::collections::BTreeMap;

pub use crate::sys::apps::{installed, launch, picture};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub name: String,
    pub description: String,
    /// What [`picture`] takes, such as a name in the icon theme or a path.
    pub icon: String,
    /// Class of its windows, if it is known.
    pub window_class: String,
    /// Shown in menus. Others may still own windows.
    pub listed: bool,
}

/// By ID, which on Linux is that of the desktop file without the ending.
pub type Applications = BTreeMap<String, Application>;
