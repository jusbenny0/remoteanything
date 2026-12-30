//! Locks the session or changes the power state.

use remoteanything_protocol::message::{PowerAction, PowerReport};

use super::missing;
use crate::error::Failure;

pub const OFFERED: bool = false;

/// With `dry_run` it only tells whether it would be allowed.
pub async fn run(_action: PowerAction, _dry_run: bool) -> Result<PowerReport, Failure> {
    missing("the power state is")
}
