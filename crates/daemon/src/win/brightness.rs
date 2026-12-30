//! Brightness of the screen.

use futures_util::Stream;

use super::missing;
use crate::error::Failure;

pub async fn get() -> Result<f64, Failure> {
    missing("the brightness is")
}

pub async fn set(_level: Option<f64>, _delta: Option<f64>) -> Result<(), Failure> {
    missing("the brightness is")
}

/// Yields when somebody has changed it.
pub async fn changes() -> Option<impl Stream<Item = ()> + Send + Unpin> {
    None::<futures_util::stream::Empty<()>>
}
