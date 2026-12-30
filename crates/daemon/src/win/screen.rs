//! Pictures of a monitor.

use std::path::Path;

use hyper::body::Bytes;
use remoteanything_protocol::computer::Monitor;

use super::missing;
use crate::error::Failure;

pub const OFFERED: bool = false;

/// Pictures as long as nobody ends it.
pub struct Feed;

impl Feed {
    /// Why there may be none.
    pub const MISSING: &str = "no picture comes";

    /// `token` is a file for the answer of the person, `who` is the device that asks.
    pub async fn open(
        _token: &Path,
        _wanted: &Monitor,
        _monitors: usize,
        _size: (u32, u32),
        _quality: u8,
        _who: &str,
    ) -> Result<Feed, Failure> {
        missing("pictures of the screen are")
    }

    /// `None` at the end, also when the person or the desktop ends it.
    pub async fn next(&mut self) -> Option<Bytes> {
        None
    }
}
