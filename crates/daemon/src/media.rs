//! Media players over MPRIS (D-Bus).

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use remoteanything_protocol::computer::Repeat;
use remoteanything_protocol::message::{MediaCommand, Player, PlayerChange, VolumeChange};
use tokio::sync::Mutex;
use zbus::zvariant::{ObjectPath, OwnedValue};

use crate::error::Failure;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
/// Forwards to other players, which would then be listed twice.
const PROXY: &str = "playerctld";
const MAX_PLAYERS: usize = 50;
/// Longest title and so on, in characters.
const MAX_TEXT: usize = 300;
const MAX_PICTURE: u64 = 8 * 1024 * 1024;

#[derive(Default)]
pub struct Media {
    connection: Mutex<Option<zbus::Connection>>,
}

impl Media {
    async fn bus(&self) -> Result<zbus::Connection, Failure> {
        let mut slot = self.connection.lock().await;
        if let Some(c) = &*slot {
            return Ok(c.clone());
        }
        let made = zbus::connection::Builder::session()
            .map_err(Failure::unavailable)?
            .method_timeout(Duration::from_secs(3))
            .build()
            .await
            .map_err(|e| Failure::unavailable(format!("no session bus: {e}")))?;
        Ok(slot.insert(made).clone())
    }

    pub async fn players(&self) -> Result<Vec<Player>, Failure> {
        let bus = self.bus().await?;
        let names = match zbus::fdo::DBusProxy::new(&bus).await {
            Ok(dbus) => dbus.list_names().await.map_err(Failure::failed),
            Err(e) => Err(Failure::failed(e)),
        };
        if names.is_err() {
            // Connect again next time.
            *self.connection.lock().await = None;
        }
        let mut players = Vec::new();
        for name in names?.into_iter().filter(|n| n.starts_with(PREFIX)).take(MAX_PLAYERS) {
            let Some(id) = name.as_str().strip_prefix(PREFIX).filter(|id| *id != PROXY) else { continue };
            // A player may quit or hang meanwhile; the others still count.
            match describe(&bus, id).await {
                Ok(p) => players.push(p),
                Err(e) => tracing::debug!("player {id}: {e}"),
            }
        }
        players.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(players)
    }

    pub async fn control(&self, player: Option<Target<'_>>, command: MediaCommand) -> Result<(), Failure> {
        let id = self.choose(player).await?;
        let method = match command {
            MediaCommand::Play => "Play",
            MediaCommand::Pause => "Pause",
            MediaCommand::PlayPause => "PlayPause",
            MediaCommand::Stop => "Stop",
            MediaCommand::Next => "Next",
            MediaCommand::Previous => "Previous",
        };
        self.call(&id, method, &()).await
    }

    pub async fn seek(&self, player: Option<Target<'_>>, offset_ms: i64) -> Result<(), Failure> {
        let id = self.choose(player).await?;
        self.call(&id, "Seek", &(offset_ms.saturating_mul(1000))).await
    }

    /// Makes the player itself louder or quieter.
    pub async fn volume(&self, player: Target<'_>, set: &VolumeChange) -> Result<(), Failure> {
        let id = self.choose(Some(player)).await?;
        let bus = self.bus().await?;
        let player = proxy(&bus, &id, "Player").await?;
        let volume: zbus::Result<f64> = player.get_property("Volume").await;
        let volume = volume.ok().and_then(known);
        let volume = volume.ok_or_else(|| Failure::unavailable(format!("{id} does not offer a volume")))?;
        player.set_property("Volume", changed(volume, set)).await.map_err(Failure::failed)
    }

    /// Changes what the player offers. All of it is checked before the first change.
    pub async fn set(&self, player: Option<Target<'_>>, change: &PlayerChange) -> Result<(), Failure> {
        change.validate().map_err(Failure::bad_request)?;
        let id = self.choose(player).await?;
        let bus = self.bus().await?;
        let player = proxy(&bus, &id, "Player").await?;
        let now = describe(&bus, &id).await?;
        let offers = |wanted: bool, there: bool, what: &str| {
            let missing = || Failure::unavailable(format!("{} does not offer {what}", now.name));
            if wanted && !there { Err(missing()) } else { Ok(()) }
        };
        offers(change.position_ms.is_some(), now.can_seek, "a position")?;
        offers(change.shuffle.is_some(), now.shuffle.is_some(), "shuffle")?;
        offers(change.repeat.is_some(), now.repeat.is_some(), "repeat")?;
        offers(change.volume.is_some(), now.volume.is_some(), "a volume")?;
        if let Some(position) = change.position_ms {
            let meta: HashMap<String, OwnedValue> =
                player.get_property("Metadata").await.map_err(Failure::failed)?;
            // The player ignores it if another title plays by now.
            let track = meta.get("mpris:trackid").and_then(path_of);
            let track = track.ok_or_else(|| Failure::unavailable("nothing is playing"))?;
            let args = (track, position.saturating_mul(1000));
            player.call_method("SetPosition", &args).await.map_err(Failure::failed)?;
        }
        if let Some(on) = change.shuffle {
            player.set_property("Shuffle", on).await.map_err(Failure::failed)?;
        }
        if let Some(repeat) = change.repeat {
            let value = match repeat {
                Repeat::Off => "None",
                Repeat::Track => "Track",
                Repeat::All => "Playlist",
            };
            player.set_property("LoopStatus", value).await.map_err(Failure::failed)?;
        }
        if let Some(volume) = change.volume {
            player.set_property("Volume", volume).await.map_err(Failure::failed)?;
        }
        Ok(())
    }

    /// Yields when a player may have changed: `true` if its position jumped.
    pub async fn changes(&self) -> Result<impl Stream<Item = bool> + Send + Unpin + use<>, Failure> {
        let bus = self.bus().await?;
        let rule = |interface: &'static str, member: &'static str| {
            let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
            rule.interface(interface).and_then(|r| r.member(member))
        };
        let rules = [
            rule("org.freedesktop.DBus.Properties", "PropertiesChanged").and_then(|r| r.path(PATH)),
            rule("org.mpris.MediaPlayer2.Player", "Seeked").and_then(|r| r.path(PATH)),
            rule("org.freedesktop.DBus", "NameOwnerChanged")
                .and_then(|r| r.sender("org.freedesktop.DBus"))
                .and_then(|r| r.arg0ns(PREFIX.trim_end_matches('.'))),
        ];
        let mut streams = Vec::new();
        for rule in rules {
            let rule = rule.map_err(Failure::failed)?.build();
            // Only that something happened counts, so a few may get lost.
            let messages = zbus::MessageStream::for_match_rule(rule, &bus, Some(16));
            streams.push(messages.await.map_err(Failure::unavailable)?);
        }
        let jumped = |m: zbus::Result<zbus::Message>| {
            m.is_ok_and(|m| m.header().member().is_some_and(|m| m.as_str() == "Seeked"))
        };
        Ok(futures_util::stream::select_all(streams).map(jumped))
    }

    /// The picture that a player shows, if it is one in a file.
    pub async fn picture(&self, id: &str) -> Option<(&'static str, Vec<u8>)> {
        let player = self.players().await.ok()?.into_iter().find(|p| p.id == id)?;
        let path = file_of(&player.art_url?)?;
        tokio::task::spawn_blocking(move || read_picture(&path)).await.ok()?
    }

    async fn choose(&self, wanted: Option<Target<'_>>) -> Result<String, Failure> {
        select(self.players().await?, wanted)
    }

    async fn call<A>(&self, id: &str, method: &str, args: &A) -> Result<(), Failure>
    where
        A: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let bus = self.bus().await?;
        proxy(&bus, id, "Player").await?.call_method(method, args).await.map(|_| ()).map_err(Failure::failed)
    }
}

/// `file:///a%20b.jpg` as a path. Pictures from the internet are left out: the
/// computer would have to load whatever address a web page tells a player.
fn file_of(url: &str) -> Option<PathBuf> {
    let text = url.strip_prefix("file://")?.as_bytes();
    let mut path = Vec::new();
    let mut i = 0;
    while let Some(&b) = text.get(i) {
        if b == b'%' {
            let digits = std::str::from_utf8(text.get(i + 1..i + 3)?).ok()?;
            path.push(u8::from_str_radix(digits, 16).ok()?);
            i += 3;
        } else {
            path.push(b);
            i += 1;
        }
    }
    let path = PathBuf::from(std::ffi::OsString::from_vec(path));
    path.is_absolute().then_some(path)
}

/// Only real pictures, because the player could name any file.
fn read_picture(path: &Path) -> Option<(&'static str, Vec<u8>)> {
    let flags = rustix::fs::OFlags::NONBLOCK.bits() as i32;
    let file = std::fs::OpenOptions::new().read(true).custom_flags(flags).open(path).ok()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || about.len() > MAX_PICTURE {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_PICTURE).read_to_end(&mut bytes).ok()?;
    Some((kind_of(&bytes)?, bytes))
}

fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        _ => None,
    }
}

/// The ID of a title. Some players send a plain text.
fn path_of(value: &OwnedValue) -> Option<ObjectPath<'static>> {
    let path = ObjectPath::try_from(value.try_clone().ok()?);
    path.ok().or_else(|| ObjectPath::try_from(String::try_from(value.try_clone().ok()?).ok()?).ok())
}

async fn proxy<'a>(bus: &zbus::Connection, id: &str, interface: &str) -> Result<zbus::Proxy<'a>, Failure> {
    let interface = match interface {
        "" => PREFIX.trim_end_matches('.').to_string(),
        i => format!("{PREFIX}{i}"),
    };
    zbus::proxy::Builder::new(bus)
        .destination(format!("{PREFIX}{id}"))
        .and_then(|b| b.path(PATH))
        .and_then(|b| b.interface(interface))
        .map_err(Failure::failed)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
        .map_err(Failure::failed)
}

async fn describe(bus: &zbus::Connection, id: &str) -> Result<Player, Failure> {
    let player = proxy(bus, id, "Player").await?;
    let status: String = player.get_property("PlaybackStatus").await.map_err(Failure::failed)?;
    let name: Option<String> = proxy(bus, id, "").await?.get_property("Identity").await.ok();
    let mut meta: HashMap<String, OwnedValue> = player.get_property("Metadata").await.unwrap_or_default();
    let has_track = meta.get("mpris:trackid").and_then(path_of).is_some();
    let mut text =
        |key: &str| meta.remove(key).and_then(|v| String::try_from(v).ok()).filter(|s| !s.is_empty());
    let (title, album) = (text("xesam:title").map(cut), text("xesam:album").map(cut));
    let art_url = text("mpris:artUrl").filter(|url| url.starts_with("file://"));
    let position: Option<i64> = player.get_property("Position").await.ok();
    let repeat: Option<String> = player.get_property("LoopStatus").await.ok();
    let volume: Option<f64> = player.get_property("Volume").await.ok();
    let artists =
        meta.remove("xesam:artist").and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default();
    // Specified as a signed number, but some players send an unsigned one.
    let length = meta.remove("mpris:length").and_then(|v| {
        i64::try_from(&v).ok().or_else(|| u64::try_from(&v).ok().and_then(|n| i64::try_from(n).ok()))
    });
    Ok(Player {
        id: id.to_string(),
        name: cut(name.unwrap_or_else(|| id.to_string())),
        status: status.to_lowercase(),
        title,
        artists: artists.into_iter().filter(|a| !a.is_empty()).take(10).map(cut).collect(),
        length_ms: length.map(|us| us / 1000),
        album,
        position_ms: position.map(|us| (us / 1000).max(0)),
        // For the agent itself. `App::players` makes it something for a client.
        art_url,
        shuffle: player.get_property("Shuffle").await.ok(),
        repeat: repeat.and_then(|r| match r.as_str() {
            "None" => Some(Repeat::Off),
            "Track" => Some(Repeat::Track),
            "Playlist" => Some(Repeat::All),
            _ => None,
        }),
        volume: volume.and_then(known).map(|v| v.min(1.0)),
        can_seek: has_track && player.get_property("CanSeek").await.unwrap_or(false),
    })
}

/// Some players say -1 while they have no volume.
fn known(volume: f64) -> Option<f64> {
    Some(volume).filter(|v| v.is_finite() && *v >= 0.0)
}

/// A player may already be louder than 100 %. It gets no louder from here, but
/// it does not fall to 100 % either.
fn changed(volume: f64, set: &VolumeChange) -> f64 {
    (set.level.unwrap_or(volume) + set.delta.unwrap_or(0.0)).clamp(0.0, volume.max(1.0))
}

fn cut(text: String) -> String {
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
    fn only_pictures_in_files() {
        assert_eq!(file_of("file:///a%20b%C5%BE.jpg").unwrap(), Path::new("/a bž.jpg"));
        for bad in ["https://example.org/a.jpg", "file://host/a", "/a", "file:///a%2", "file:///a%zz", ""] {
            assert!(file_of(bad).is_none(), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let read = |content: &[u8]| {
            std::fs::write(dir.path().join("a"), content).unwrap();
            read_picture(&dir.path().join("a")).map(|p| p.0)
        };
        assert_eq!(read(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!((read(b"-----BEGIN KEY"), read(b"<svg/>"), read(b"")), (None, None, None));
        assert!(read_picture(dir.path()).is_none() && read_picture(Path::new("/dev/zero")).is_none());
    }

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
