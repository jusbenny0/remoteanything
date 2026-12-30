//! Media players. How they are found depends on the system.

use remoteanything_protocol::message::{Player, VolumeChange};

use crate::error::Failure;
pub use crate::sys::media::Media;

/// Longest title and so on, in characters.
const MAX_TEXT: usize = 300;
pub const MAX_PICTURE: u64 = 8 * 1024 * 1024;

/// Judged by the content, not by what somebody calls it.
pub fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        _ => None,
    }
}

/// Some players say -1 while they have no volume.
pub fn known(volume: f64) -> Option<f64> {
    Some(volume).filter(|v| v.is_finite() && *v >= 0.0)
}

/// A player may already be louder than 100 %. It gets no louder from here, but
/// it does not fall to 100 % either.
pub fn changed(volume: f64, set: &VolumeChange) -> f64 {
    (set.level.unwrap_or(volume) + set.delta.unwrap_or(0.0)).clamp(0.0, volume.max(1.0))
}

pub fn cut(text: String) -> String {
    if text.chars().count() > MAX_TEXT { text.chars().take(MAX_TEXT).collect() } else { text }
}

/// Wire requests refer to a particular instance. Remotes may name an app.
#[derive(Clone, Copy)]
pub enum Target<'a> {
    Exact(&'a str),
    App(&'a str),
}

pub fn select(mut players: Vec<Player>, wanted: Option<Target<'_>>) -> Result<String, Failure> {
    let name = match wanted {
        None => "any",
        Some(Target::Exact(id)) => {
            players.retain(|p| p.id == id);
            id
        }
        Some(Target::App(id)) => {
            players.retain(|p| p.id == id || p.id.strip_prefix(id).is_some_and(|s| s.starts_with('.')));
            id
        }
    };
    pick(players).map(|p| p.id).ok_or_else(|| Failure::not_found(format!("no such media player: {name}")))
}

/// The player someone most likely means: playing, else paused, else any.
fn pick(players: Vec<Player>) -> Option<Player> {
    players.into_iter().min_by_key(|p| match p.status.as_str() {
        "playing" => 0,
        "paused" => 1,
        _ => 2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_above_100_percent_stays_in_reach() {
        let by = |volume, delta| changed(volume, &VolumeChange { delta: Some(delta), ..Default::default() });
        assert_eq!((by(1.25, 0.25), by(1.25, -0.125), by(1.25, -0.5)), (1.25, 1.125, 0.75));
        assert_eq!((by(0.75, 0.5), by(0.25, -0.5)), (1.0, 0.0));
        let level = VolumeChange { level: Some(0.5), ..Default::default() };
        assert_eq!(changed(1.25, &level), 0.5);
        assert_eq!([-1.0, f64::NAN, 0.0, 1.25].map(known), [None, None, Some(0.0), Some(1.25)]);
    }

    #[test]
    fn app_selection_is_scoped_and_wire_ids_are_exact() {
        let players = || {
            vec![
                Player { id: "vlcx".into(), status: "playing".into(), ..Default::default() },
                Player { id: "vlc".into(), status: "paused".into(), ..Default::default() },
                Player { id: "vlc.instance42".into(), status: "playing".into(), ..Default::default() },
            ]
        };
        assert_eq!(select(players(), Some(Target::App("vlc"))).unwrap(), "vlc.instance42");
        assert_eq!(select(players(), Some(Target::Exact("vlc"))).unwrap(), "vlc");
        assert_eq!(select(players(), None).unwrap(), "vlcx");
        assert!(select(players(), Some(Target::App("vl"))).is_err());
        assert!(select(players(), Some(Target::Exact("vlc.instance"))).is_err());
    }

    #[test]
    fn the_playing_player_wins() {
        let p = |id: &str, status: &str| Player {
            id: id.into(),
            name: id.into(),
            status: status.into(),
            ..Default::default()
        };
        let id = |list| pick(list).map(|p| p.id);
        assert_eq!(id(vec![p("a", "stopped"), p("b", "paused"), p("c", "playing")]).unwrap(), "c");
        assert_eq!(id(vec![p("a", "stopped"), p("b", "paused")]).unwrap(), "b");
        assert_eq!(id(vec![]), None);
    }
}
