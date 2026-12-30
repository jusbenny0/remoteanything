//! Running programs, and ending them.

use remoteanything_protocol::computer::Processes;

use super::missing;
use crate::error::Failure;

pub const OFFERED: bool = false;

pub async fn list(_search: &str) -> Result<Processes, Failure> {
    missing("the list of processes is")
}

/// Asks a program to end, or ends it. Returns its name.
pub fn end(_id: &str, _force: bool) -> Result<String, Failure> {
    missing("ending processes is")
}
