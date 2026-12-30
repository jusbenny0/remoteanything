//! Volume of outputs and programs.

use remoteanything_protocol::computer::Audio;
use remoteanything_protocol::message::{Volume, VolumeChange};
use tokio::sync::watch;

use super::missing;
use crate::audio::State;
use crate::error::Failure;

pub const OFFERED: bool = false;

/// Of the output in use.
pub async fn get() -> Result<Volume, Failure> {
    missing("the volume is")
}

pub async fn change(_change: &VolumeChange) -> Result<Volume, Failure> {
    missing("the volume is")
}

pub async fn list() -> Result<Audio, Failure> {
    missing("the volume is")
}

pub async fn change_sound(_id: &str, _change: &VolumeChange) -> Result<Audio, Failure> {
    missing("the volume is")
}

pub async fn use_output(_id: &str) -> Result<Audio, Failure> {
    missing("the volume is")
}

/// Reports changes until the sound system ends.
pub async fn follow(_sender: &watch::Sender<Option<State>>) {}
