//! Media players over MPRIS (D-Bus).

use std::collections::HashMap;
use std::time::Duration;

use remoteanything_protocol::message::{MediaCommand, Player};
use tokio::sync::Mutex;
use zbus::zvariant::OwnedValue;

use crate::error::Failure;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
/// Forwards to other players, which would then be listed twice.
const PROXY: &str = "playerctld";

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
        for name in names? {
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
    let mut text =
        |key: &str| meta.remove(key).and_then(|v| String::try_from(v).ok()).filter(|s| !s.is_empty());
    let title = text("xesam:title");
    let artists =
        meta.remove("xesam:artist").and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default();
    // Specified as a signed number, but some players send an unsigned one.
    let length = meta.remove("mpris:length").and_then(|v| {
        i64::try_from(&v).ok().or_else(|| u64::try_from(&v).ok().and_then(|n| i64::try_from(n).ok()))
    });
    Ok(Player {
        id: id.to_string(),
        name: name.unwrap_or_else(|| id.to_string()),
        status: status.to_lowercase(),
        title,
        artists: artists.into_iter().filter(|a| !a.is_empty()).collect(),
        length_ms: length.map(|us| us / 1000),
        ..Default::default()
    })
}

/// Wire requests refer to a particular instance. Remotes may name an app.
#[derive(Clone, Copy)]
pub enum Target<'a> {
    Exact(&'a str),
    App(&'a str),
}

fn select(mut players: Vec<Player>, wanted: Option<Target<'_>>) -> Result<String, Failure> {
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
