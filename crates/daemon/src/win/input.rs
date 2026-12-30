//! Mouse and keyboard.

use crate::input::InputHandle;

const MISSING: &str = "mouse and keyboard are not supported on Windows yet";

pub fn desktop(_layouts: Vec<String>) -> InputHandle {
    InputHandle::start(Box::new(|| Err(MISSING.into())))
}

/// Why it will not work.
pub fn problem() -> Option<String> {
    Some(MISSING.into())
}
