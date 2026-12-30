//! Media players, as Windows shows them next to the volume.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{Stream, StreamExt};
use remoteanything_protocol::computer::Repeat;
use remoteanything_protocol::message::{MediaCommand, Player, PlayerChange, VolumeChange};
use tokio::sync::mpsc;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as About,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamWithContentType as Picture};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::{HSTRING, Result as Answer};

use super::{audio, on_shell_thread, with_com};
use crate::error::Failure;
use crate::media::{MAX_PICTURE, Target, cut, kind_of, select};

pub const OFFERED: bool = true;

const MAX_PLAYERS: usize = 50;
/// For an answer of a player.
const TIME: Duration = Duration::from_secs(3);
/// Windows counts in units of 100 ns.
const MS: i64 = 10_000;
/// A position that differs this much from the expected one has jumped.
const JUMP: i64 = 1500 * MS;
/// From 1601, where Windows begins to count, to 1970.
const EPOCH: i64 = 11_644_473_600_000 * MS;

#[derive(Default)]
pub struct Media {
    manager: tokio::sync::Mutex<Option<Manager>>,
    /// What apps are called, by their ID.
    names: Mutex<HashMap<String, String>>,
}

/// Waits for an answer, but not forever: the player may hang.
fn wait<T, A>(asked: Answer<A>) -> impl Future<Output = Result<T, Failure>>
where
    A: IntoFuture<Output = Answer<T>>,
{
    // Before the first pause: what was asked may not move to another thread, its
    // future may.
    let asked = asked.map(A::into_future);
    async {
        let answer = tokio::time::timeout(TIME, asked.map_err(failed)?).await;
        answer.map_err(|_| Failure::failed("the player does not answer"))?.map_err(failed)
    }
}

fn failed(e: windows::core::Error) -> Failure {
    Failure::failed(format!("the player failed: {e}"))
}

fn accepted(done: bool, name: &str) -> Result<(), Failure> {
    if done { Ok(()) } else { Err(Failure::failed(format!("{name} did not accept it"))) }
}

fn lacks(name: &str, what: &str) -> Failure {
    Failure::unavailable(format!("{name} does not offer {what}"))
}

impl Media {
    async fn manager(&self) -> Result<Manager, Failure> {
        let mut slot = self.manager.lock().await;
        if let Some(manager) = &*slot {
            return Ok(manager.clone());
        }
        with_com();
        let made = wait(Manager::RequestAsync()).await;
        let made =
            made.map_err(|e| Failure::unavailable(format!("Windows does not tell its players: {e}")))?;
        Ok(slot.insert(made).clone())
    }

    /// With their IDs.
    async fn sessions(&self) -> Result<Vec<(String, Session)>, Failure> {
        let sessions = sessions(&self.manager().await?);
        if sessions.is_err() {
            // Connect again next time.
            *self.manager.lock().await = None;
        }
        let sessions = sessions.map_err(failed)?;
        let apps = sessions.iter().map(|s| s.SourceAppUserModelId().unwrap_or_default().to_string());
        Ok(ids(apps).into_iter().zip(sessions).collect())
    }

    async fn describe(&self, id: &str, session: &Session) -> Result<Player, Failure> {
        let app = session.SourceAppUserModelId().map_err(failed)?.to_string();
        let info = session.GetPlaybackInfo().map_err(failed)?;
        let controls = info.Controls().map_err(failed)?;
        let offers = |offered: Answer<bool>| offered.unwrap_or(false);
        // Absent while nothing is loaded.
        let about = wait(session.TryGetMediaPropertiesAsync()).await.ok();
        let text = |text: Option<Answer<HSTRING>>| {
            let text = text.and_then(Result::ok).map(|t| t.to_string()).filter(|t| !t.trim().is_empty());
            text.map(cut)
        };
        let title = text(about.as_ref().map(|a| a.Title()));
        let artist = text(about.as_ref().map(|a| a.Artist()));
        let album = text(about.as_ref().map(|a| a.AlbumTitle()));
        let picture = match about.as_ref().and_then(open) {
            Some(stream) => stream.await.ok().and_then(|s| size(&s)),
            None => None,
        };
        let time = Timeline::of(session);
        Ok(Player {
            id: id.into(),
            name: cut(self.name(&app).await),
            status: status(info.PlaybackStatus().unwrap_or(Status::Closed)).into(),
            title,
            artists: artist.into_iter().collect(),
            length_ms: time.map(|t| (t.end - t.start) / MS),
            album,
            position_ms: time.map(|t| (t.position - t.start) / MS),
            // For the agent itself, which needs to know when it is another one.
            art_url: picture.map(|size| format!("thumbnail:{size}")),
            shuffle: info
                .IsShuffleActive()
                .and_then(|on| on.Value())
                .ok()
                .filter(|_| offers(controls.IsShuffleEnabled())),
            repeat: info
                .AutoRepeatMode()
                .and_then(|mode| mode.Value())
                .ok()
                .filter(|_| offers(controls.IsRepeatEnabled()))
                .and_then(|mode| match mode {
                    Mode::None => Some(Repeat::Off),
                    Mode::Track => Some(Repeat::Track),
                    Mode::List => Some(Repeat::All),
                    _ => None,
                }),
            volume: audio::player(&app, None).await.ok().flatten(),
            can_seek: time.is_some() && offers(controls.IsPlaybackPositionEnabled()),
        })
    }

    /// What people call the app.
    async fn name(&self, app: &str) -> String {
        let known = || self.names.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(name) = known().get(app) {
            return name.clone();
        }
        let wanted = app.to_string();
        let found = tokio::task::spawn_blocking(move || on_shell_thread(move || shown(&wanted)));
        let found = found.await.ok().flatten().flatten().filter(|n| !n.trim().is_empty());
        let name = found.unwrap_or_else(|| short(app).to_string());
        let mut known = known();
        if known.len() >= MAX_PLAYERS {
            known.clear();
        }
        known.insert(app.into(), name.clone());
        name
    }

    pub async fn players(&self) -> Result<Vec<Player>, Failure> {
        let sessions = self.sessions().await?;
        let all = sessions.iter().map(|(id, session)| async move {
            // A player may quit or hang meanwhile; the others still count.
            let player = self.describe(id, session).await;
            player.inspect_err(|e| tracing::debug!("player {id}: {e}")).ok()
        });
        let mut players: Vec<Player> =
            futures_util::future::join_all(all).await.into_iter().flatten().collect();
        players.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(players)
    }

    async fn choose(&self, wanted: Option<Target<'_>>) -> Result<(Player, Session), Failure> {
        let players = self.players().await?;
        let id = select(players.clone(), wanted)?;
        let session = self.sessions().await?.into_iter().find(|(other, _)| *other == id);
        let player = players.into_iter().find(|p| p.id == id);
        player.zip(session.map(|s| s.1)).ok_or_else(|| Failure::not_found("the player has ended"))
    }

    pub async fn control(&self, player: Option<Target<'_>>, command: MediaCommand) -> Result<(), Failure> {
        let (player, session) = self.choose(player).await?;
        let can = session.GetPlaybackInfo().and_then(|i| i.Controls()).map_err(failed)?;
        let offers = |offered: Answer<bool>| offered.unwrap_or(false);
        // Not everybody who can do both offers to switch.
        let command = match command {
            MediaCommand::PlayPause if !offers(can.IsPlayPauseToggleEnabled()) => {
                if player.status == "playing" { MediaCommand::Pause } else { MediaCommand::Play }
            }
            other => other,
        };
        let (offered, what) = match command {
            MediaCommand::Play => (can.IsPlayEnabled(), "to play"),
            MediaCommand::Pause => (can.IsPauseEnabled(), "to pause"),
            MediaCommand::PlayPause => (Ok(true), ""),
            MediaCommand::Stop => (can.IsStopEnabled(), "to stop"),
            MediaCommand::Next => (can.IsNextEnabled(), "a next title"),
            MediaCommand::Previous => (can.IsPreviousEnabled(), "a previous title"),
        };
        if !offers(offered) {
            return Err(lacks(&player.name, what));
        }
        let asked = match command {
            MediaCommand::Play => session.TryPlayAsync(),
            MediaCommand::Pause => session.TryPauseAsync(),
            MediaCommand::PlayPause => session.TryTogglePlayPauseAsync(),
            MediaCommand::Stop => session.TryStopAsync(),
            MediaCommand::Next => session.TrySkipNextAsync(),
            MediaCommand::Previous => session.TrySkipPreviousAsync(),
        };
        accepted(wait(asked).await?, &player.name)
    }

    pub async fn seek(&self, player: Option<Target<'_>>, offset_ms: i64) -> Result<(), Failure> {
        let (player, session) = self.choose(player).await?;
        let time = Timeline::of(&session).filter(|_| player.can_seek);
        let time = time.ok_or_else(|| lacks(&player.name, "a position"))?;
        let to = time.within(time.position.saturating_add(offset_ms.saturating_mul(MS)));
        accepted(wait(session.TryChangePlaybackPositionAsync(to)).await?, &player.name)
    }

    /// Makes the player itself louder or quieter.
    pub async fn volume(&self, player: Target<'_>, set: &VolumeChange) -> Result<(), Failure> {
        let (player, session) = self.choose(Some(player)).await?;
        louder(&player.name, &session, set.clone()).await
    }

    /// Changes what the player offers. All of it is checked before the first change.
    pub async fn set(&self, player: Option<Target<'_>>, change: &PlayerChange) -> Result<(), Failure> {
        change.validate().map_err(Failure::bad_request)?;
        let (now, session) = self.choose(player).await?;
        let offers = |wanted: bool, there: bool, what: &str| {
            if wanted && !there { Err(lacks(&now.name, what)) } else { Ok(()) }
        };
        offers(change.position_ms.is_some(), now.can_seek, "a position")?;
        offers(change.shuffle.is_some(), now.shuffle.is_some(), "shuffle")?;
        offers(change.repeat.is_some(), now.repeat.is_some(), "repeat")?;
        offers(change.volume.is_some(), now.volume.is_some(), "a volume")?;
        if let Some(position) = change.position_ms {
            let time = Timeline::of(&session).ok_or_else(|| lacks(&now.name, "a position"))?;
            let to = time.within(time.start.saturating_add(position.saturating_mul(MS)));
            accepted(wait(session.TryChangePlaybackPositionAsync(to)).await?, &now.name)?;
        }
        if let Some(on) = change.shuffle {
            accepted(wait(session.TryChangeShuffleActiveAsync(on)).await?, &now.name)?;
        }
        if let Some(repeat) = change.repeat {
            let mode = match repeat {
                Repeat::Off => Mode::None,
                Repeat::Track => Mode::Track,
                Repeat::All => Mode::List,
            };
            accepted(wait(session.TryChangeAutoRepeatModeAsync(mode)).await?, &now.name)?;
        }
        if let Some(level) = change.volume {
            louder(&now.name, &session, VolumeChange { level: Some(level), ..Default::default() }).await?;
        }
        Ok(())
    }

    /// Yields when a player may have changed: `true` if its position jumped.
    pub async fn changes(&self) -> Result<impl Stream<Item = bool> + Send + Unpin + use<>, Failure> {
        let watch = Watch::new(self.manager().await?).map_err(failed)?;
        let next = async |mut watch: Watch| {
            let event = watch.receiver.recv().await?;
            Some((watch.take(event), watch))
        };
        Ok(futures_util::stream::unfold(watch, next).boxed())
    }

    /// The picture that a player shows, with its type.
    pub async fn picture(&self, id: &str) -> Option<(&'static str, Vec<u8>)> {
        let session = self.sessions().await.ok()?.into_iter().find(|(other, _)| other == id)?.1;
        let about = wait(session.TryGetMediaPropertiesAsync()).await.ok()?;
        read(&about).await
    }
}

/// The player's own entry in the mixer of Windows.
async fn louder(name: &str, session: &Session, change: VolumeChange) -> Result<(), Failure> {
    let app = session.SourceAppUserModelId().map_err(failed)?.to_string();
    audio::player(&app, Some(change)).await?.map(|_| ()).ok_or_else(|| lacks(name, "a volume"))
}

fn sessions(manager: &Manager) -> Answer<Vec<Session>> {
    let list = manager.GetSessions()?;
    // One may go meanwhile.
    Ok((0..list.Size()?.min(MAX_PLAYERS as u32)).filter_map(|i| list.GetAt(i).ok()).collect())
}

/// The part of an app's ID that tells people something: `Spotify` of
/// `SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify`, `vlc` of `C:\VLC\vlc.exe`.
fn short(app: &str) -> &str {
    let file = app.rsplit(['\\', '/']).next().unwrap_or_default();
    match file.rsplit_once('!') {
        Some((package, name)) if name.is_empty() || name.eq_ignore_ascii_case("app") => {
            package.split('_').next().unwrap_or_default()
        }
        Some((_, name)) => name,
        None => match file.len().checked_sub(4).and_then(|n| file.split_at_checked(n)) {
            Some((name, end)) if end.eq_ignore_ascii_case(".exe") => name,
            _ => file,
        },
    }
}

/// IDs as on Linux, so that the same remotes fit: `spotify`, and `spotify.2` if
/// there is another one. They become a part of an address.
fn ids(apps: impl Iterator<Item = String>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for app in apps {
        let safe = |c: char| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' };
        let mut id: String = short(&app).to_lowercase().chars().map(safe).take(100).collect();
        if id.trim_matches('.').is_empty() {
            id = "player".into();
        }
        let first = id.clone();
        let mut n = 2;
        while ids.contains(&id) {
            id = format!("{first}.{n}");
            n += 1;
        }
        ids.push(id);
    }
    ids
}

/// The name in the start menu.
fn shown(app: &str) -> Option<String> {
    let path = HSTRING::from(format!("shell:AppsFolder\\{app}"));
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None) }.ok()?;
    unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().map(audio::take)
}

fn status(status: Status) -> &'static str {
    match status {
        // Between two titles.
        Status::Playing | Status::Changing => "playing",
        Status::Paused => "paused",
        _ => "stopped",
    }
}

fn open(about: &About) -> Option<impl Future<Output = Result<Picture, Failure>> + use<>> {
    Some(wait(about.Thumbnail().ok()?.OpenReadAsync()))
}

fn size(picture: &Picture) -> Option<u64> {
    picture.Size().ok().filter(|size| (1..=MAX_PICTURE).contains(size))
}

/// Only real pictures, because the player could name anything.
async fn read(about: &About) -> Option<(&'static str, Vec<u8>)> {
    let (reader, loaded) = {
        let picture = open(about)?.await.ok()?;
        let size = size(&picture)?;
        let reader = DataReader::CreateDataReader(&picture).ok()?;
        let loaded = wait(reader.LoadAsync(size as u32));
        (reader, loaded)
    };
    let mut bytes = vec![0; loaded.await.ok()? as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some((kind_of(&bytes)?, bytes))
}

/// Where a player is, at the time of the question.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Timeline {
    start: i64,
    end: i64,
    /// Where it can go.
    from: i64,
    to: i64,
    position: i64,
    runs: bool,
}

impl Timeline {
    /// `None` if it has no length, such as a radio station.
    fn of(session: &Session) -> Option<Timeline> {
        let time = session.GetTimelineProperties().ok()?;
        let info = session.GetPlaybackInfo().ok()?;
        let ticks = |time: Answer<TimeSpan>| time.map_or(0, |t| t.Duration);
        let (start, end) = (ticks(time.StartTime()), ticks(time.EndTime()));
        let runs = info.PlaybackStatus().is_ok_and(|s| s == Status::Playing);
        let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
        let told = time.LastUpdatedTime().map_or(0, |t| t.UniversalTime);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let now = i64::try_from(now.as_nanos() / 100).unwrap_or(0) + EPOCH;
        // Not known if it was never told.
        let passed = if runs && told > 0 { now.saturating_sub(told).max(0) } else { 0 };
        let position = after(ticks(time.Position()), passed, rate);
        (end > start).then(|| Timeline {
            start,
            end,
            from: ticks(time.MinSeekTime()),
            to: ticks(time.MaxSeekTime()),
            position: position.clamp(start, end),
            runs,
        })
    }

    /// Some players do not tell where they can go. Then it is everywhere.
    fn within(&self, position: i64) -> i64 {
        let (from, to) = if self.to > self.from { (self.from, self.to) } else { (self.start, self.end) };
        position.clamp(from, to)
    }
}

/// Players tell their position only now and then.
fn after(position: i64, passed: i64, rate: f64) -> i64 {
    let rate = if rate.is_finite() && rate > 0.0 { rate } else { 1.0 };
    position.saturating_add((passed as f64 * rate) as i64)
}

/// Where a player was, to notice when it jumps.
#[derive(Clone, Copy)]
struct Seen {
    at: std::time::Instant,
    time: Option<Timeline>,
}

impl Seen {
    fn now(session: &Session) -> Seen {
        Seen { at: std::time::Instant::now(), time: Timeline::of(session) }
    }

    /// Whether the way to the new position is not just the time that has passed.
    /// A player at another speed jumps now and then, which corrects the clients.
    fn jumped(&self, new: &Seen) -> bool {
        match (self.time, new.time) {
            (Some(old), Some(now)) => {
                let passed = if old.runs { new.at.duration_since(self.at).as_nanos() / 100 } else { 0 };
                let expected = old.position.saturating_add(passed as i64).min(old.end);
                (now.position - expected).abs() > JUMP
            }
            (old, now) => old.is_some() != now.is_some(),
        }
    }
}

enum Event {
    /// Players came or went.
    Players,
    /// Something about this one.
    One(usize),
}

/// One player whose changes are reported. Dropping it ends that.
struct Watched {
    session: Session,
    seen: Seen,
    /// For its title, its state and its position.
    tokens: [Answer<i64>; 3],
}

impl Watched {
    fn new(session: Session, number: usize, sender: &mpsc::UnboundedSender<Event>) -> Watched {
        // These run on a thread of Windows, so they only pass it on.
        macro_rules! report {
            () => {{
                let sender = sender.clone();
                TypedEventHandler::new(move |_, _| {
                    let _ = sender.send(Event::One(number));
                    Ok(())
                })
            }};
        }
        let tokens = [
            session.MediaPropertiesChanged(&report!()),
            session.PlaybackInfoChanged(&report!()),
            session.TimelinePropertiesChanged(&report!()),
        ];
        Watched { seen: Seen::now(&session), session, tokens }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // The player may have ended, then there is nothing left to end.
        let [title, state, position] = &self.tokens;
        if let Ok(token) = title {
            let _ = self.session.RemoveMediaPropertiesChanged(*token);
        }
        if let Ok(token) = state {
            let _ = self.session.RemovePlaybackInfoChanged(*token);
        }
        if let Ok(token) = position {
            let _ = self.session.RemoveTimelinePropertiesChanged(*token);
        }
    }
}

struct Watch {
    manager: Manager,
    token: i64,
    players: Vec<Watched>,
    sender: mpsc::UnboundedSender<Event>,
    receiver: mpsc::UnboundedReceiver<Event>,
}

impl Watch {
    fn new(manager: Manager) -> Answer<Watch> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let report = sender.clone();
        let token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = report.send(Event::Players);
            Ok(())
        }))?;
        let mut watch = Watch { manager, token, players: Vec::new(), sender, receiver };
        watch.find();
        Ok(watch)
    }

    fn find(&mut self) {
        match sessions(&self.manager) {
            Ok(sessions) => {
                let new = sessions.into_iter().enumerate();
                self.players = new.map(|(i, s)| Watched::new(s, i, &self.sender)).collect();
            }
            Err(e) => tracing::debug!("players: {e}"),
        }
    }

    /// Whether a position jumped.
    fn take(&mut self, event: Event) -> bool {
        let number = match event {
            Event::Players => {
                self.find();
                return false;
            }
            Event::One(number) => number,
        };
        // The number may be from before the last change of players. That does no
        // harm: something is reported in any case.
        let Some(player) = self.players.get_mut(number) else { return false };
        let new = Seen::now(&player.session);
        let jumped = player.seen.jumped(&new);
        // Else the old one stays, so that small steps add up.
        if jumped || player.seen.time.map(|t| t.runs) != new.time.map(|t| t.runs) {
            player.seen = new;
        }
        jumped
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.manager.RemoveSessionsChanged(self.token);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use remoteanything_protocol::message::ErrorCode;

    use super::*;

    #[test]
    fn ids_are_short_and_safe() {
        let apps = [
            "Spotify.exe",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "Chrome",
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!App",
            "{6D809377-6AF0-444B-8957-A3773F02200E}\\Some Player\\Some Player.EXE",
            "Přehrávač/../..",
            "",
            "é.exe",
        ];
        let wanted = [
            "spotify",
            "spotify.2",
            "chrome",
            "microsoft.zunemusic",
            "some_player",
            "player",
            "player.2",
            "_",
        ];
        assert_eq!(ids(apps.map(String::from).into_iter()), wanted);
        assert_eq!((short("a!"), short("éxe"), short(".exe")), ("a", "éxe", ""));
    }

    #[test]
    fn counts_on_and_notices_jumps() {
        assert_eq!((after(5, 10, 1.0), after(5, 10, 2.0), after(5, 10, f64::NAN)), (15, 25, 15));
        let time =
            Timeline { start: 0, end: 600_000 * MS, from: 0, to: 0, position: 10_000 * MS, runs: true };
        let at = Instant::now();
        let seen = |after_ms: u64, position_ms: i64, runs| Seen {
            at: at + Duration::from_millis(after_ms),
            time: Some(Timeline { position: position_ms * MS, runs, ..time }),
        };
        let first = seen(0, 10_000, true);
        assert!(!first.jumped(&seen(5_000, 15_200, true)));
        assert!(first.jumped(&seen(5_000, 40_000, true)) && first.jumped(&seen(5_000, 10_000, true)));
        assert!(!seen(0, 10_000, false).jumped(&seen(5_000, 10_000, true)));
        assert!(first.jumped(&Seen { at, time: None }));
        assert_eq!((time.within(-5), time.within(i64::MAX)), (0, time.end));
        assert_eq!(Timeline { from: 5, to: 9, ..time }.within(100), 9);
    }

    #[test]
    fn asks_the_shell_for_names() {
        let name = |app: &'static str| on_shell_thread(move || shown(app)).unwrap();
        assert_eq!(name("no such app"), None);
        println!("{:?}", name("Microsoft.Windows.Explorer"));
    }

    /// Nothing may play here, but Windows answers.
    #[tokio::test]
    async fn asks_windows_for_players() {
        let media = Media::default();
        match media.players().await {
            Ok(players) => println!("{players:?}"),
            Err(e) => panic!("{e}"),
        }
        let mut changes = media.changes().await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(100), changes.next()).await.is_err());
        let unknown = media.control(Some(Target::Exact("no such")), MediaCommand::Play).await;
        assert!(unknown.is_err() && media.picture("no such").await.is_none());
    }

    /// A program that plays nothing, but tells Windows that it does.
    const PLAYER: &str = r#"
        $ErrorActionPreference = 'Stop'
        $null = [Windows.Media.Playback.MediaPlayer, Windows.Media, ContentType = WindowsRuntime]
        $null = [Windows.Storage.Streams.DataWriter, Windows.Storage.Streams, ContentType = WindowsRuntime]
        $player = [Windows.Media.Playback.MediaPlayer]::new()
        $player.CommandManager.IsEnabled = $false
        $controls = $player.SystemMediaTransportControls
        $controls.IsEnabled = $controls.IsPlayEnabled = $controls.IsPauseEnabled = $true
        $file = [Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
        $writer = [Windows.Storage.Streams.DataWriter]::new($file)
        $writer.WriteBytes([byte[]](0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3))
        $null = $writer.StoreAsync()
        Start-Sleep 1
        Write-Host "DEBUG stream $($file.Size) $($file.GetType())"
        $about = $controls.DisplayUpdater
        $about.Type = 'Music'
        $about.MusicProperties.Title = 'A title'
        $about.MusicProperties.Artist = 'Somebody'
        $about.MusicProperties.AlbumTitle = 'An album'
        $about.Thumbnail = [Windows.Storage.Streams.RandomAccessStreamReference]::CreateFromStream($file)
        Write-Host "DEBUG set $($about.Thumbnail)"
        $about.Update()
        $time = [Windows.Media.SystemMediaTransportControlsTimelineProperties]::new()
        $time.EndTime = $time.MaxSeekTime = [TimeSpan]::FromMinutes(5)
        $time.Position = [TimeSpan]::FromMinutes(1)
        $controls.UpdateTimelineProperties($time)
        $controls.PlaybackStatus = 'Playing'
        Start-Sleep 5
        $time.Position = [TimeSpan]::FromMinutes(3)
        $controls.UpdateTimelineProperties($time)
        Start-Sleep 60
    "#;

    struct Program(std::process::Child);

    impl Drop for Program {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[tokio::test]
    async fn follows_a_real_player() {
        let media = Media::default();
        let mut changes = media.changes().await.unwrap();
        let mut program = std::process::Command::new("powershell.exe");
        let _program = Program(program.args(["-NoProfile", "-Command", PLAYER]).spawn().unwrap());
        let ready = |p: &Player| p.title.is_some() && p.status == "playing" && p.position_ms.is_some();
        let until = Instant::now() + Duration::from_secs(40);
        let player = loop {
            assert!(Instant::now() < until, "{:?}", media.players().await);
            let _ = tokio::time::timeout(Duration::from_millis(200), changes.next()).await;
            if let Some(player) = media.players().await.unwrap().into_iter().find(ready) {
                break player;
            }
        };
        println!("{player:?}");
        for _ in 0..3 {
            for session in sessions(&media.manager().await.unwrap()).unwrap() {
                let about = wait(session.TryGetMediaPropertiesAsync()).await.unwrap();
                println!("DEBUG thumbnail {:?}", about.Thumbnail().map(|_| ()));
                if let Some(stream) = open(&about) {
                    match stream.await {
                        Ok(s) => println!("DEBUG size {:?} type {:?}", s.Size(), s.ContentType()),
                        Err(e) => println!("DEBUG open {e}"),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        assert_eq!((player.title.as_deref(), player.album.as_deref()), (Some("A title"), Some("An album")));
        assert_eq!(
            (player.artists.as_slice(), player.length_ms),
            (&["Somebody".to_string()][..], Some(300_000))
        );
        assert!((60_000..70_000).contains(&player.position_ms.unwrap()));
        let (kind, bytes) = media.picture(&player.id).await.unwrap();
        assert_eq!((kind, bytes.len()), ("image/png", 11));
        // It goes on by itself, then it jumps.
        let jump = async { while changes.next().await == Some(false) {} };
        tokio::time::timeout(Duration::from_secs(20), jump).await.unwrap();
        let id = Some(Target::Exact(&player.id));
        let now = media.players().await.unwrap().into_iter().find(|p| p.id == player.id).unwrap();
        assert!((180_000..190_000).contains(&now.position_ms.unwrap()), "{now:?}");
        println!("pause: {:?}", media.control(id, MediaCommand::Pause).await);
        println!("seek: {:?}", media.seek(id, 5_000).await);
        assert_eq!(media.control(id, MediaCommand::Next).await.unwrap_err().code, ErrorCode::Unavailable);
    }
}
