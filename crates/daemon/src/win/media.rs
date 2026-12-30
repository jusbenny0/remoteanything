//! Media players.

use futures_util::Stream;
use remoteanything_protocol::message::{MediaCommand, Player, PlayerChange, VolumeChange};

use super::missing;
use crate::error::Failure;
use crate::media::Target;

pub const OFFERED: bool = false;

#[derive(Default)]
pub struct Media {}

impl Media {
    pub async fn players(&self) -> Result<Vec<Player>, Failure> {
        missing("media players are")
    }

    pub async fn control(&self, _player: Option<Target<'_>>, _command: MediaCommand) -> Result<(), Failure> {
        missing("media players are")
    }

    pub async fn seek(&self, _player: Option<Target<'_>>, _offset_ms: i64) -> Result<(), Failure> {
        missing("media players are")
    }

    /// Makes the player itself louder or quieter.
    pub async fn volume(&self, _player: Target<'_>, _set: &VolumeChange) -> Result<(), Failure> {
        missing("the volume of players is")
    }

    /// Changes what the player offers. All of it is checked before the first change.
    pub async fn set(&self, _player: Option<Target<'_>>, _change: &PlayerChange) -> Result<(), Failure> {
        missing("media players are")
    }

    /// Yields when a player may have changed: `true` if its position jumped.
    pub async fn changes(&self) -> Result<impl Stream<Item = bool> + Send + Unpin + use<>, Failure> {
        missing::<futures_util::stream::Empty<bool>>("media players are")
    }

    /// The picture that a player shows, with its type.
    pub async fn picture(&self, _id: &str) -> Option<(&'static str, Vec<u8>)> {
        None
    }
}
