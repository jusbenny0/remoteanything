//! Volume of outputs and programs.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use remoteanything_protocol::computer::Audio;
use remoteanything_protocol::message::Volume;
use tokio::sync::watch;

use crate::sys::audio::follow;
pub use crate::sys::audio::{change, change_sound, get, list, use_output};

/// Before asking again when the sound system has ended.
const AGAIN: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// Of the output in use.
    pub volume: Option<Volume>,
    pub audio: Audio,
}

/// Reports changes, with one observer for everybody who listens.
#[derive(Default)]
pub struct Sounds(Arc<Mutex<Option<watch::Sender<Option<State>>>>>);

impl Sounds {
    /// `None` until the first answer.
    pub fn watch(&self) -> watch::Receiver<Option<State>> {
        let mut slot = self.0.lock().unwrap();
        if let Some(sender) = &*slot {
            return sender.subscribe();
        }
        let (sender, receiver) = watch::channel(None);
        *slot = Some(sender.clone());
        let slot = self.0.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = sender.closed() => {
                        // Somebody may have come between that and the lock.
                        let mut slot = slot.lock().unwrap();
                        if sender.receiver_count() == 0 {
                            *slot = None;
                            return;
                        }
                    }
                    () = follow(&sender) => tokio::time::sleep(AGAIN).await,
                }
            }
        });
        receiver
    }
}
