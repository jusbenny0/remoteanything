//! Installed applications.

use super::missing;
use crate::apps::Applications;
use crate::error::Failure;

pub const OFFERED: bool = false;

pub fn installed() -> Applications {
    Applications::new()
}

pub async fn launch(_id: &str) -> Result<(), Failure> {
    missing("starting applications is")
}

/// The picture of an application, with its type.
pub fn picture(_icon: &str) -> Option<(&'static str, Vec<u8>)> {
    None
}
