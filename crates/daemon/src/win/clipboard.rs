//! Text of the clipboard.

use remoteanything_protocol::computer::Clipboard;

use super::missing;
use crate::error::Failure;

pub const OFFERED: bool = false;

pub async fn get() -> Result<Clipboard, Failure> {
    missing("the clipboard is")
}

pub async fn set(_text: &str) -> Result<(), Failure> {
    missing("the clipboard is")
}
