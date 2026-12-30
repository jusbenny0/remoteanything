//! The session of the user at the screen.

use super::missing;
use crate::error::Failure;

/// If it is unknown, that is an error, because what depends on it shows
/// something private.
pub async fn is_locked() -> Result<bool, Failure> {
    missing("the lock of the screen is")
}

/// Returns when the screen is locked, or when nobody can tell any more.
pub async fn locked() {}
