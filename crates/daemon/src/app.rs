//! Shared state and the one place that decides what a request may do.

use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use hyper::{Method, StatusCode};
use remoteanything_protocol::local::{Device, LogEntry, Status};
use remoteanything_protocol::message::{
    ErrorCode, Permission, PowerAction, PowerReport, Reply, Request, RunReport, Saved,
};
use remoteanything_protocol::remote::{Action, Value};
use remoteanything_protocol::{computer, handshake};
use tokio_util::sync::CancellationToken;

use crate::admission::Admission;
use crate::config::Config;
use crate::controls::{Controls, Usable};
use crate::devices::Devices;
use crate::error::Failure;
use crate::events::Known;
use crate::files::{self, Dirs};
use crate::folders::Folders;
use crate::identity::Identity;
use crate::input::{self, Input, InputHandle};
use crate::lights::Lights;
use crate::limiter::Limiter;
use crate::links::Links;
use crate::media::{Media, Target};
use crate::pairing::Pairing;
use crate::remotes::Remotes;
use crate::runlog::RunLog;
use crate::screen::Screens;
use crate::tailscale::Tailscale;
use crate::transfer::{Activity, Transfers};
use crate::update::Updates;
use crate::windows::Desk;
use crate::{apps, audio, brightness, clipboard, http, net, power, process, processes, sys, wake, web};

/// Connections one device may have, for example an app and its widgets.
pub const PER_DEVICE: usize = 8;
/// Groups of requests that always work, as named in `docs/PROTOCOL.md`.
const FEATURES: &[&str] = &[
    "apps",
    "audio",
    "clipboard",
    "controls",
    "edit",
    "files",
    "links",
    "player",
    "point",
    "power",
    "processes",
    "screen",
    "wake",
    "watch",
    "windows",
];
const MAX_OUTPUT: usize = 16 * 1024;

pub struct App {
    pub config: Config,
    pub identity: Identity,
    pub devices: Arc<Devices>,
    pub pairing: Arc<Pairing>,
    pub limiter: Limiter,
    pub input: InputHandle,
    pub media: Media,
    pub sounds: audio::Sounds,
    pub remotes: Remotes,
    pub log: RunLog,
    pub admission: Admission,
    pub web: web::Client,
    pub desk: Desk,
    pub known: Known,
    pub folders: Folders,
    pub transfers: Transfers,
    pub screens: Screens,
    pub machines: wake::Machines,
    pub links: Links,
    pub lights: Lights,
    pub later: power::Later,
    pub controls: Controls,
    /// Authenticated connections by owner.
    connections: Mutex<HashMap<u64, Caller>>,
    pub listening: Mutex<Vec<IpAddr>>,
    /// Where it should listen as well, but cannot.
    pub closed: Mutex<Vec<IpAddr>>,
    pub tailscale: Mutex<Option<Tailscale>>,
    /// Told after every look at the networks, when `tailscale` is right.
    pub looked: tokio::sync::Notify,
    /// Told when the person at the computer ends the agent.
    pub quit: tokio::sync::Notify,
    pub discovery_problem: Mutex<Option<String>>,
    /// Why nobody in the local network can connect.
    pub local_problem: Mutex<Option<String>>,
    /// Why browsers warn at the Tailscale name although they should not.
    pub certificate_problem: Mutex<Option<String>>,
    /// Settings that are read again while running.
    pub config_dir: PathBuf,
    pub updates: Arc<Updates>,
    next_owner: AtomicU64,
}

/// Who asks: used for permissions, the log and releasing held keys.
#[derive(Clone)]
pub struct Caller {
    /// Identifies the connection to the input thread.
    pub owner: u64,
    /// For the log.
    pub name: String,
    /// ID of the device, empty for an assistant.
    pub device: String,
    pub permissions: BTreeSet<Permission>,
    /// Cancelled when the connection ends or the device is removed. Everything
    /// done for this caller has to stop then.
    pub gone: CancellationToken,
    /// Beginning of the addresses below `/t/` that belong to this connection.
    pub secret: [u8; 32],
}

/// A caller while its connection lasts. Dropping it stops its requests and
/// releases the keys it holds.
pub struct Connection {
    app: Arc<App>,
    pub caller: Caller,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.caller.gone.cancel();
        self.app.connections.lock().unwrap().remove(&self.caller.owner);
        self.app.transfers.forget(self.caller.owner);
        // After `gone`, so that nothing new can start.
        self.app.screens.stop(self.caller.owner);
        self.app.input.release(self.caller.owner);
    }
}

/// What a request needs before it is even looked at.
#[derive(Debug, PartialEq, Eq)]
enum Need {
    /// Part of the handshake, never valid afterwards.
    Handshake,
    Paired,
    Permission(Permission),
}

/// No catch-all here: a new request does not compile until it is classified.
fn need(request: &Request) -> Need {
    match request {
        Request::PairRequest { .. } | Request::PairReveal { .. } | Request::Auth { .. } => Need::Handshake,
        // Running a remote additionally needs what the remote declares.
        Request::Ping | Request::RemotesList | Request::RemotesGet { .. } | Request::RemotesRun { .. } => {
            Need::Paired
        }
        Request::UpdateGet => Need::Paired,
        Request::UpdateInstall => Need::Permission(Permission::Update),
        // Every topic has its own permission, checked when it is handled.
        Request::Watch { .. } => Need::Paired,
        Request::RemotesAim { .. } => Need::Permission(Permission::Input),
        Request::RemotesDraft { .. }
        | Request::RemotesSave { .. }
        | Request::RemotesRemove { .. }
        | Request::CatalogueList
        | Request::CatalogueEnable { .. }
        | Request::CatalogueDisable { .. } => Need::Permission(Permission::Edit),
        Request::AppsList | Request::AppsStart { .. } => Need::Permission(Permission::Launch),
        Request::WindowsList
        | Request::WindowsActive
        | Request::WindowsControl { .. }
        | Request::DesktopsSwitch { .. } => Need::Permission(Permission::Windows),
        Request::FilesList { .. }
        | Request::FilesOpen { .. }
        | Request::FilesDownload { .. }
        | Request::FilesUpload { .. } => Need::Permission(Permission::Files),
        Request::ProcessesList { .. } | Request::ProcessesEnd { .. } => {
            Need::Permission(Permission::Processes)
        }
        Request::ClipboardGet | Request::ClipboardSet { .. } => Need::Permission(Permission::Clipboard),
        Request::ScreenMonitors | Request::ScreenStart { .. } | Request::ScreenStop => {
            Need::Permission(Permission::Screen)
        }
        Request::WakeList
        | Request::WakeAdd { .. }
        | Request::WakeRemove { .. }
        | Request::WakeSend { .. } => Need::Permission(Permission::Wake),
        Request::LinksList | Request::LinksCreate { .. } | Request::LinksRemove { .. } => {
            Need::Permission(Permission::Links)
        }
        Request::LightsList | Request::LightsSet { .. } => Need::Permission(Permission::Lights),
        Request::PointerMoveTo { .. }
        | Request::PointerMove { .. }
        | Request::PointerButton { .. }
        | Request::PointerScroll { .. }
        | Request::KeyCombo { .. }
        | Request::KeyEvent { .. }
        | Request::TextType { .. } => Need::Permission(Permission::Input),
        Request::MediaPlayers
        | Request::MediaControl { .. }
        | Request::MediaSeek { .. }
        | Request::MediaSet { .. } => Need::Permission(Permission::Media),
        Request::VolumeGet
        | Request::VolumeSet(_)
        | Request::AudioList
        | Request::AudioSet { .. }
        | Request::AudioOutput { .. } => Need::Permission(Permission::Audio),
        Request::Power { .. }
        | Request::PowerSchedule { .. }
        | Request::PowerGet
        | Request::PowerCancel
        | Request::BrightnessSet { .. } => Need::Permission(Permission::Power),
    }
}

/// Mouse and keyboard requests, which are performed in the order they came.
pub fn is_input(request: &Request) -> bool {
    need(request) == Need::Permission(Permission::Input)
}

impl App {
    pub fn new(dirs: &Dirs, config: Config, input: InputHandle) -> Result<App> {
        let folders = Folders::new(config.folders.as_deref());
        dirs.create()?;
        let updates = Updates::new(dirs, config.updates)?.with_root(config.root.clone());
        let devices = Arc::new(Devices::load(&dirs.state)?);
        Ok(App {
            identity: Identity::load_or_create(&dirs.state)?,
            remotes: Remotes::load(dirs.remotes(), &dirs.state, devices.clone())?,
            devices,
            log: RunLog::new(&dirs.state),
            web: config.web.clone().map_or(web::Client::Embedded, web::Client::Directory),
            config,
            pairing: Arc::default(),
            limiter: Limiter::default(),
            input,
            media: Media::default(),
            sounds: audio::Sounds::default(),
            admission: Admission::default(),
            desk: Desk::new(&dirs.runtime),
            known: Known::default(),
            folders,
            transfers: Transfers::default(),
            screens: Screens::new(&dirs.state),
            machines: wake::Machines::load(&dirs.state)?,
            links: Links::load(&dirs.state)?,
            lights: Lights::load(&dirs.state),
            later: power::Later::default(),
            controls: Controls::default(),
            connections: Mutex::default(),
            listening: Mutex::default(),
            closed: Mutex::default(),
            tailscale: Mutex::default(),
            looked: tokio::sync::Notify::new(),
            quit: tokio::sync::Notify::new(),
            discovery_problem: Mutex::default(),
            local_problem: Mutex::default(),
            certificate_problem: Mutex::default(),
            config_dir: dirs.config.clone(),
            updates: Arc::new(updates),
            next_owner: AtomicU64::new(1),
        })
    }

    /// Groups of requests that work now.
    pub fn features(&self) -> Vec<String> {
        let ready = (self.remotes.ready_allowed() == Some(true)).then_some("catalogue");
        // Without a light there is nothing to show.
        let lights = self.lights.any().then_some("lights");
        let update = self.updates.is_on().then_some("update");
        let works = FEATURES.iter().copied().filter(|f| sys::offers(f));
        works.chain(ready).chain(lights).chain(update).map(str::to_string).collect()
    }

    /// Turns a remote that comes with the agent on or off for a device.
    fn turn(&self, caller: &Caller, remote: String, on: bool) -> Result<Reply, Failure> {
        let result = self.remotes.turn(&remote, on);
        let name = if on { "catalogue/enable" } else { "catalogue/disable" };
        self.record(caller, name.into(), Instant::now(), &result.clone().map(|()| remote));
        self.check_links();
        result.map(|()| Reply::Empty)
    }

    fn connection(
        self: &Arc<Self>,
        name: String,
        device: String,
        permissions: impl IntoIterator<Item = Permission>,
    ) -> Connection {
        let owner = self.next_owner.fetch_add(1, Ordering::Relaxed);
        let permissions = permissions.into_iter().collect();
        let secret = files::random();
        let caller = Caller { owner, name, device, permissions, gone: CancellationToken::new(), secret };
        Connection { app: self.clone(), caller }
    }

    /// An assistant on this computer.
    pub fn connect_assistant(self: &Arc<Self>) -> Connection {
        self.connection("mcp".into(), String::new(), Permission::ALL)
    }

    /// A device that proved its identity.
    pub fn connect_device(self: &Arc<Self>, d: &Device) -> Result<Connection, Failure> {
        let c = self.connection(
            format!("device:{} {}", d.id, d.name),
            d.id.clone(),
            d.permissions.iter().copied(),
        );
        {
            // Held while looking, as in `revoke`: either this sees the removal,
            // or the removal sees this connection.
            let mut all = self.connections.lock().unwrap();
            let changed = match self.devices.get(&d.id) {
                None => Some((ErrorCode::Unauthorized, "this device was removed on the computer")),
                Some(now) if now.permissions != d.permissions => {
                    Some((ErrorCode::Failed, "the permissions have just changed, connect again"))
                }
                Some(_) => None,
            };
            if let Some((code, message)) = changed {
                drop(all);
                return Err(Failure::new(code, message));
            }
            if all.values().filter(|c| c.device == d.id).count() >= PER_DEVICE {
                drop(all);
                return Err(Failure::new(ErrorCode::RateLimited, "this device has too many connections"));
            }
            all.insert(c.caller.owner, c.caller.clone());
        }
        Ok(c)
    }

    /// `host:port` of everything reachable from another device.
    pub fn addresses(&self) -> Vec<String> {
        let port = self.config.port;
        let listening = self.listening.lock().unwrap();
        listening
            .iter()
            .filter(|ip| !ip.is_loopback())
            .map(|ip| std::net::SocketAddr::new(*ip, port).to_string())
            .collect()
    }

    /// Whether the agent is in a network where it may be reached, and not in a
    /// foreign one, where somebody else can have the address of a light.
    pub fn is_home(&self) -> bool {
        let listening = self.listening.lock().unwrap();
        listening.iter().any(|ip| !ip.is_loopback() && !net::is_tailscale(*ip))
    }

    /// Whether browsers accept this `host:port` without a warning.
    pub fn is_trusted(&self, address: &str) -> bool {
        let name = self.tailscale_name().filter(|name| self.identity.trusted_name().as_ref() == Some(name));
        name.is_some_and(|name| address == format!("{name}:{}", self.config.port))
    }

    /// The address in the QR code: one the person chose, else the name that
    /// browsers trust, else the first address.
    pub fn pairing_address(&self, chosen: Option<&str>) -> Result<String, Failure> {
        let addresses = self.addresses();
        let Some(chosen) = chosen else {
            let name = self.tailscale_name().map(|name| format!("{name}:{}", self.config.port));
            if let Some(name) = name.filter(|name| self.is_trusted(name)) {
                return Ok(name);
            }
            return addresses.into_iter().next().ok_or_else(|| {
                let why = self.local_problem.lock().unwrap().clone();
                let why = why.unwrap_or_else(|| "there is no network".into());
                Failure::unavailable(format!("no phone can connect: {why}, see `ractl doctor`"))
            });
        };
        let port = self.config.port;
        let name = self.tailscale_name();
        let full = match chosen.parse::<IpAddr>() {
            Ok(ip) => std::net::SocketAddr::new(ip, port).to_string(),
            Err(_) if chosen.contains(':') => chosen.to_lowercase(),
            Err(_) => format!("{}:{port}", chosen.to_lowercase()),
        };
        if addresses.contains(&full) || name.is_some_and(|name| full == format!("{name}:{port}")) {
            return Ok(full);
        }
        Err(Failure::bad_request(format!("the agent does not listen on {chosen:?}")))
    }

    /// Name in Tailscale, if the agent can be reached there.
    pub fn tailscale_name(&self) -> Option<String> {
        let tailscale = self.tailscale.lock().unwrap().clone()?;
        let listening = self.listening.lock().unwrap();
        tailscale.addresses.iter().any(|ip| listening.contains(ip)).then_some(tailscale.name)
    }

    /// What a connection that arrived here may call this computer.
    pub fn own(&self, address: std::net::SocketAddr) -> web::Own {
        let tailscale = self.tailscale.lock().unwrap();
        let there = tailscale.as_ref().filter(|t| t.addresses.contains(&address.ip().to_canonical()));
        web::Own { address, name: there.map(|t| t.name.clone()), id: self.identity.server_id() }
    }

    pub fn status(&self) -> Status {
        let listening = self.listening.lock().unwrap();
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            server_name: self.config.name.clone(),
            server_id: self.identity.server_id(),
            fingerprint: remoteanything_protocol::handshake::encode(&self.identity.fingerprint),
            closed: self.closed.lock().unwrap().clone(),
            listening: listening
                .iter()
                .map(|ip| std::net::SocketAddr::new(*ip, self.config.port).to_string())
                .collect(),
            connected_devices: self.connections.lock().unwrap().len(),
            input_problem: input::problem(),
            discovery_problem: self.discovery_problem.lock().unwrap().clone(),
            certificate_problem: self.certificate_problem.lock().unwrap().clone(),
            local_problem: self.local_problem.lock().unwrap().clone(),
        }
    }

    /// Checks and starts a request. Input is queued before this returns, which
    /// keeps it in order; everything else happens in the returned future.
    /// Without an `id` nobody learns about success.
    pub fn handle(
        self: &Arc<Self>,
        caller: &Caller,
        id: Option<u64>,
        request: Request,
    ) -> BoxFuture<'static, Result<Reply, Failure>> {
        match need(&request) {
            Need::Handshake => {
                return failed(Failure::bad_request("this connection is already authenticated"));
            }
            Need::Permission(p) if !caller.permissions.contains(&p) => return failed(missing(p)),
            Need::Permission(_) | Need::Paired => {}
        }
        if let Err(e) = request.check() {
            return failed(Failure::bad_request(e));
        }
        let input = match request {
            Request::PointerMove { dx, dy } => Input::Move { dx, dy },
            Request::PointerButton { button, action } => Input::Button(button, action),
            Request::PointerScroll { dx, dy } => Input::Scroll { dx, dy },
            Request::KeyCombo { keys } => Input::Combo(keys),
            Request::KeyEvent { key, action } => Input::Key(key, action),
            Request::TextType { text } => Input::Text(text),
            Request::PointerMoveTo { monitor, x, y } => match self.place(&monitor, x, y) {
                Ok((x, y)) => Input::Place { x, y },
                Err(e) => return failed(e),
            },
            other => {
                let (gone, work) = (caller.gone.clone(), self.clone().slow(caller.clone(), other));
                return async move {
                    // Dropping the work also ends the programs it started.
                    tokio::select! {
                        biased;
                        () = gone.cancelled() => Err(Failure::disconnected()),
                        result = work => result,
                    }
                }
                .boxed();
            }
        };
        let done = self.input.perform_as(caller.owner, input, &caller.gone, id.is_none());
        async move { done.await.map(|()| Reply::Empty) }.boxed()
    }

    async fn slow(self: Arc<Self>, caller: Caller, request: Request) -> Result<Reply, Failure> {
        Ok(match request {
            Request::Ping => Reply::Empty,
            Request::MediaPlayers => Reply::Players(self.players(&caller).await?),
            Request::MediaControl { command, player } => {
                self.media.control(player.as_deref().map(Target::Exact), command).await?;
                Reply::Empty
            }
            Request::MediaSeek { offset_ms, player } => {
                self.media.seek(player.as_deref().map(Target::Exact), offset_ms).await?;
                Reply::Empty
            }
            Request::MediaSet { player, change } => {
                self.media.set(player.as_deref().map(Target::Exact), &change).await?;
                Reply::Empty
            }
            Request::AppsList => {
                let apps = tokio::task::spawn_blocking(apps::installed).await.map_err(Failure::failed)?;
                let secret = handshake::encode(&caller.secret);
                let mut apps: Vec<computer::App> = apps
                    .into_iter()
                    .filter(|(_, app)| app.listed)
                    .map(|(id, app)| computer::App {
                        icon_url: (!app.icon.is_empty()).then(|| format!("/t/{secret}/app/{id}")),
                        name: app.name,
                        description: app.description,
                        id,
                    })
                    .collect();
                apps.sort_by_cached_key(|a| a.name.to_lowercase());
                Reply::Apps(apps)
            }
            Request::AppsStart { app } => {
                let known = tokio::task::spawn_blocking(apps::installed).await.map_err(Failure::failed)?;
                if !known.get(&app).is_some_and(|a| a.listed) {
                    return Err(Failure::not_found(format!("no application {app:?}")));
                }
                let started = Instant::now();
                let result = apps::launch(&app).await;
                let outcome = result.as_ref().map(|()| String::new()).map_err(Clone::clone);
                self.record(&caller, format!("apps/{app}"), started, &outcome);
                result?;
                Reply::Empty
            }
            Request::FilesList { path, hidden, after } => {
                let work = move || self.folders.list(&path, hidden, after.as_deref());
                Reply::Folder(tokio::task::spawn_blocking(work).await.map_err(Failure::failed)??)
            }
            Request::FilesOpen { path } => {
                let started = Instant::now();
                let result = self.open_file(&path).await;
                let outcome = result.as_ref().map(|()| path).map_err(Clone::clone);
                self.record(&caller, "files/open".into(), started, &outcome);
                result?;
                Reply::Empty
            }
            Request::FilesDownload { path, version } => {
                let result = self.download(&caller, &path, version.as_deref());
                let outcome = result.as_ref().map(|_| path).map_err(Clone::clone);
                self.record(&caller, "files/download".into(), Instant::now(), &outcome);
                Reply::Transfer(result?)
            }
            Request::FilesUpload { folder, name, size } => {
                let result = self.upload(&caller, &folder, &name, size);
                let outcome = result.as_ref().map(|_| format!("{folder}/{name}")).map_err(Clone::clone);
                self.record(&caller, "files/upload".into(), Instant::now(), &outcome);
                Reply::Transfer(result?)
            }
            Request::RemotesDraft { remote } => {
                Reply::Draft(Box::new(self.remotes.draft(&remote, &caller.device)?))
            }
            Request::RemotesSave { remote } => {
                let result = self.remotes.create(&remote, &caller.device);
                let outcome = result.as_ref().map(|_| remote.id.clone()).map_err(Clone::clone);
                self.record(&caller, "remotes/save".into(), Instant::now(), &outcome);
                self.check_links();
                let loaded = result?;
                Reply::Saved(Saved { approved: loaded.approved, waits_for: self.remotes.waits_for(&loaded) })
            }
            Request::RemotesRemove { remote } => {
                let result = self.remotes.remove(&remote, &caller.device);
                let outcome = result.as_ref().map(|()| remote).map_err(Clone::clone);
                self.record(&caller, "remotes/remove".into(), Instant::now(), &outcome);
                self.check_links();
                result?;
                Reply::Empty
            }
            Request::LinksList => Reply::Links(self.links_of(&caller)),
            Request::CatalogueList => {
                self.remotes.need_ready()?;
                Reply::Catalogue(self.remotes.catalogue())
            }
            Request::CatalogueEnable { remote } => self.turn(&caller, remote, true)?,
            Request::CatalogueDisable { remote } => self.turn(&caller, remote, false)?,
            Request::LinksCreate { name, remote, control, value, valid_s } => {
                let what = (remote, control, value);
                let target = format!("links/create {}/{}", what.0, what.1).chars().take(140).collect();
                let started = Instant::now();
                let result = self.create_link(&caller, &name, what, valid_s).await;
                let outcome = result.as_ref().map(|l| l.name.clone()).map_err(Clone::clone);
                self.record(&caller, target, started, &outcome);
                Reply::Link(result?)
            }
            Request::LinksRemove { link } => {
                self.remove_link(&caller, &link)?;
                Reply::Empty
            }
            Request::UpdateGet => Reply::Update(self.updates.get().await?),
            Request::UpdateInstall => {
                let started = Instant::now();
                let result = self.updates.install().await;
                let outcome = result.as_ref().map(|_| String::new()).map_err(Clone::clone);
                self.record(&caller, "update/install".into(), started, &outcome);
                Reply::Update(result?)
            }
            Request::WakeList => Reply::Wake(self.machines.list()),
            Request::WakeAdd { name, mac } => {
                self.machines.add(&name, &mac)?;
                Reply::Wake(self.machines.list())
            }
            Request::WakeRemove { machine } => {
                self.machines.remove(&machine)?;
                Reply::Wake(self.machines.list())
            }
            Request::WakeSend { machine } => {
                let (started, machine) = (Instant::now(), self.machines.find(&machine)?);
                let listening = self.listening.lock().unwrap().clone();
                let result = wake::send(&machine.mac, &listening).await;
                let outcome = result.as_ref().map(|()| machine.name).map_err(Clone::clone);
                self.record(&caller, "wake/send".into(), started, &outcome);
                result?;
                Reply::Empty
            }
            Request::LightsList => Reply::Lights(self.lights.list(self.is_home()).await),
            Request::LightsSet { light, change } => {
                let started = Instant::now();
                let light = self.lights.set(&light, &change, self.is_home()).await?;
                // A slider would fill the log.
                if change.on.is_some() {
                    let outcome = match light.available {
                        true => Ok(light.name.clone()),
                        false => Err(Failure::unavailable(format!("{} is not available", light.name))),
                    };
                    self.record(&caller, "lights/set".into(), started, &outcome);
                }
                Reply::Light(light)
            }
            Request::ScreenMonitors => Reply::Monitors(self.monitors().await?),
            Request::ScreenStart { monitor, max_width, quality } => {
                let started = Instant::now();
                let result = self.start_screen(&caller, &monitor, max_width, quality).await;
                let outcome = result.as_ref().map(|_| monitor).map_err(Clone::clone);
                self.record(&caller, "screen/start".into(), started, &outcome);
                Reply::Screen(result?)
            }
            Request::ScreenStop => {
                self.screens.stop(caller.owner);
                Reply::Empty
            }
            Request::ProcessesList { search } => Reply::Processes(processes::list(&search).await?),
            Request::ProcessesEnd { process, force } => {
                let started = Instant::now();
                let result = processes::end(&process, force);
                self.record(&caller, "processes/end".into(), started, &result);
                result?;
                Reply::Empty
            }
            // The log says that it happened, not what it was.
            Request::ClipboardGet => {
                let started = Instant::now();
                let result = clipboard::get().await;
                let outcome = result.as_ref().map(|_| String::new()).map_err(Clone::clone);
                self.record(&caller, "clipboard/get".into(), started, &outcome);
                Reply::Clipboard(result?)
            }
            Request::ClipboardSet { text } => {
                let started = Instant::now();
                let result = clipboard::set(&text).await;
                let outcome = result.as_ref().map(|()| String::new()).map_err(Clone::clone);
                self.record(&caller, "clipboard/set".into(), started, &outcome);
                result?;
                Reply::Empty
            }
            Request::WindowsList => {
                let now = self.desk.now().await?;
                Reply::Windows(self.windows(&caller, &now).await)
            }
            Request::WindowsActive => {
                let now = self.desk.now().await?;
                Reply::Active(self.active(&caller, &now).await)
            }
            Request::WindowsControl { window, action } => {
                self.desk.control(&window, action).await?;
                Reply::Empty
            }
            Request::DesktopsSwitch { desktop } => {
                self.desk.switch(&desktop).await?;
                Reply::Empty
            }
            Request::VolumeGet => Reply::Volume(audio::get().await?),
            Request::VolumeSet(change) => Reply::Volume(audio::change(&change).await?),
            Request::AudioList => Reply::Audio(audio::list().await?),
            Request::AudioSet { sound, change } => Reply::Audio(audio::change_sound(&sound, &change).await?),
            Request::AudioOutput { sound } => Reply::Audio(audio::use_output(&sound).await?),
            Request::Power { action, dry_run } => {
                let started = Instant::now();
                let result = power::run(action, dry_run || self.config.power_dry_run).await;
                self.record_power(&caller, action, started, &result);
                Reply::Power(result?)
            }
            Request::PowerGet => Reply::PowerState(self.power_state().await),
            Request::PowerSchedule { action, after_s } => {
                let result = self.schedule(&caller, action, after_s).await;
                let outcome =
                    result.as_ref().map(|()| format!("{action:?} in {after_s} s")).map_err(Clone::clone);
                self.record(&caller, "power/schedule".into(), Instant::now(), &outcome);
                result?;
                Reply::PowerState(self.power_state().await)
            }
            Request::PowerCancel => {
                self.later.cancel();
                self.record(&caller, "power/cancel".into(), Instant::now(), &Ok(String::new()));
                Reply::Empty
            }
            Request::BrightnessSet { level, delta } => {
                brightness::set(level, delta).await?;
                Reply::PowerState(self.power_state().await)
            }
            Request::RemotesList => Reply::Remotes(self.remotes.list(&caller.device)),
            Request::RemotesGet { remote } => {
                let loaded = self.remotes.get(&remote)?;
                if !loaded.approved {
                    return Err(not_approved(&remote));
                }
                Reply::Remote(Box::new(loaded.remote.view()))
            }
            Request::RemotesAim { remote } => {
                self.aim_remote(&caller, &remote).await?;
                Reply::Empty
            }
            Request::RemotesRun { remote, control, value } => {
                Reply::Run(self.run(&caller, &remote, &control, value.as_ref()).await?)
            }
            Request::PairRequest { .. }
            | Request::PairReveal { .. }
            | Request::Auth { .. }
            | Request::PointerMove { .. }
            | Request::PointerButton { .. }
            | Request::PointerScroll { .. }
            | Request::KeyCombo { .. }
            | Request::KeyEvent { .. }
            | Request::PointerMoveTo { .. }
            | Request::TextType { .. } => unreachable!("handled before"),
            // Belongs to a connection that can receive events.
            Request::Watch { .. } => return Err(Failure::unavailable("nothing can be watched here")),
        })
    }

    /// Runs one button of an approved remote and records it either way.
    pub async fn run(
        &self,
        caller: &Caller,
        remote: &str,
        control: &str,
        value: Option<&Value>,
    ) -> Result<RunReport, Failure> {
        let target: String = format!("{remote}/{control}").chars().take(140).collect();
        let mut entry = Unfinished { app: self, caller, target, started: Instant::now(), done: false };
        let result = self.run_actions(caller, remote, control, value).await;
        self.controls.ran(remote);
        entry.done = true;
        let outcome = result.as_ref().map(|_| String::new()).map_err(Clone::clone);
        self.record(caller, std::mem::take(&mut entry.target), entry.started, &outcome);
        result
    }

    async fn run_actions(
        &self,
        caller: &Caller,
        remote: &str,
        control: &str,
        value: Option<&Value>,
    ) -> Result<RunReport, Failure> {
        let Usable { control, apps, unreviewed } = self.control(caller, remote, control, value).await?;
        let (actions, value) = control.actions_with(value).map_err(Failure::bad_request)?;
        let mut report = RunReport::default();
        for action in &actions {
            let step = async {
                // The device that saved it may have lost a permission meanwhile.
                if let Some(hash) = &unreviewed
                    && !self.remotes.get(remote).is_ok_and(|now| now.approved && now.hash == *hash)
                {
                    return Err(not_approved(remote));
                }
                if let (Some(apps), Action::Keys { .. } | Action::Text { .. }) = (&apps, action) {
                    self.aim(apps).await?;
                }
                self.act(caller, action, value.as_deref(), unreviewed.is_none()).await
            };
            let output =
                step.await.map_err(|e| Failure::new(e.code, format!("step {}: {e}", report.steps + 1)))?;
            report.steps += 1;
            let room = MAX_OUTPUT - report.output.len();
            report.output.push_str(&output[..output.floor_char_boundary(room)]);
        }
        Ok(report)
    }

    async fn act(
        &self,
        caller: &Caller,
        action: &Action,
        value: Option<&str>,
        reviewed: bool,
    ) -> Result<String, Failure> {
        let nothing = |()| String::new();
        match action {
            Action::Keys { keys } => {
                self.input.perform(caller.owner, Input::Combo(keys.clone()), &caller.gone).await.map(nothing)
            }
            Action::Text { text } => {
                self.input.perform(caller.owner, Input::Text(text.clone()), &caller.gone).await.map(nothing)
            }
            Action::Focus { app } => self.focus(caller, app, reviewed).await.map(nothing),
            Action::Media { command, player } => {
                self.media.control(player.as_deref().map(Target::App), *command).await.map(nothing)
            }
            Action::MediaSeek { offset_ms, player } => {
                self.media.seek(player.as_deref().map(Target::App), *offset_ms).await.map(nothing)
            }
            Action::Volume { set, player: Some(player) } => {
                self.media.volume(Target::App(player), set).await.map(nothing)
            }
            Action::Volume { set, player: None } => audio::change(set).await.map(|_| String::new()),
            Action::Power { action } => {
                power::run(*action, self.config.power_dry_run).await.map(|_| String::new())
            }
            Action::Launch { app } => apps::launch(app).await.map(nothing),
            Action::Command { argv, timeout_s } => {
                let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                process::run(&argv, Duration::from_secs((*timeout_s).into())).await
            }
            Action::Script { interpreter, source, timeout_s } => {
                let (argv, time) =
                    ([interpreter.program(), "-c", source], Duration::from_secs((*timeout_s).into()));
                process::run_with(&argv, time, value).await
            }
            Action::Http { method, url, headers, body } => {
                let request = http::request(method.name(), url, headers, body.clone().unwrap_or_default())?;
                http::send(request, Duration::from_secs(15), MAX_OUTPUT).await
            }
            Action::Wait { ms } => {
                tokio::time::sleep(Duration::from_millis(*ms)).await;
                Ok(String::new())
            }
        }
    }

    pub(crate) fn record_power(
        &self,
        caller: &Caller,
        action: PowerAction,
        started: Instant,
        result: &Result<PowerReport, Failure>,
    ) {
        let outcome = match result {
            Ok(r) if r.performed => Ok(String::new()),
            Ok(_) => Ok("dry run".to_string()),
            Err(e) => Err(e.clone()),
        };
        let name = serde_json::to_value(action).ok();
        let name = name.as_ref().and_then(|v| v.as_str()).unwrap_or_default();
        self.record(caller, format!("power/{name}"), started, &outcome);
    }

    pub(crate) fn record(
        &self,
        caller: &Caller,
        target: String,
        started: Instant,
        outcome: &Result<String, Failure>,
    ) {
        let detail = match outcome {
            Ok(d) => d.clone(),
            Err(e) => e.message.chars().take(300).collect(),
        };
        self.log.add(&LogEntry {
            time: files::unix_time(),
            actor: caller.name.clone(),
            target,
            ok: outcome.is_ok(),
            duration_ms: started.elapsed().as_millis() as u64,
            detail,
        });
    }

    /// Forgets a device and stops everything it is doing.
    pub fn revoke(&self, id: &str) -> Result<bool> {
        let connections = self.connections.lock().unwrap();
        let existed = self.devices.remove(id)?;
        end(&connections, id);
        self.transfers.stop(id);
        self.later.stop(id);
        self.check_links();
        Ok(existed)
    }

    /// Changes what a device may do. Its connections end, so that everything
    /// started with the old permissions stops.
    pub fn permit(&self, id: &str, permissions: &[Permission], allowed: bool) -> Result<bool> {
        let connections = self.connections.lock().unwrap();
        let exists = self.devices.permit(id, permissions, allowed)?;
        end(&connections, id);
        self.transfers.stop(id);
        self.later.stop(id);
        self.check_links();
        Ok(exists)
    }

    /// Answers `/t/<secret>` and `/t/<secret>/…`, which only the connection with
    /// this secret knows.
    pub async fn private(&self, request: web::Request, activity: &Activity) -> web::Response {
        let nothing = || web::plain(StatusCode::NOT_FOUND, "there is nothing here");
        let path = request.uri().path().strip_prefix("/t/").unwrap_or_default().to_string();
        let Some((secret, what)) = path.split_once('/') else {
            return self.transfer(&path, request, activity).await;
        };
        let Ok(secret) = handshake::decode(secret) else { return nothing() };
        let find = |c: &&Caller| handshake::same(&c.secret, &secret);
        let caller = self.connections.lock().unwrap().values().find(find).cloned();
        let Some(caller) = caller else { return nothing() };
        let allowed = |p| caller.permissions.contains(&p);
        if what == "screen" && request.method() == Method::GET && allowed(Permission::Screen) {
            activity.go_on();
            let key = request.headers().get("x-key").and_then(|k| handshake::decode(k.to_str().ok()?).ok());
            let Some(key) = key else { return nothing() };
            let query = request.uri().query().unwrap_or_default();
            let after = query.split('&').find_map(|q| q.strip_prefix("after=")?.parse().ok());
            return self.picture(caller.owner, key, after.unwrap_or(0)).await;
        }
        match what.split_once('/') {
            Some(("app", id))
                if request.method() == Method::GET
                    && (allowed(Permission::Launch) || allowed(Permission::Windows)) =>
            {
                let id = id.to_string();
                let picture =
                    tokio::task::spawn_blocking(move || apps::picture(&apps::installed().get(&id)?.icon));
                picture.await.ok().flatten().map_or_else(nothing, |(kind, bytes)| web::picture(kind, bytes))
            }
            Some(("art", id)) if request.method() == Method::GET && allowed(Permission::Media) => {
                let picture = self.media.picture(id).await;
                picture.map_or_else(nothing, |(kind, bytes)| web::picture(kind, bytes))
            }
            _ => nothing(),
        }
    }
}

/// Connections of a device stop at once.
fn end(connections: &HashMap<u64, Caller>, device: &str) {
    connections.values().filter(|c| c.device == device).for_each(|c| c.gone.cancel());
}

/// Records a run that was cut off, because nothing after it is executed then.
struct Unfinished<'a> {
    app: &'a App,
    caller: &'a Caller,
    target: String,
    started: Instant,
    done: bool,
}

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        if !self.done {
            let target = std::mem::take(&mut self.target);
            self.app.record(self.caller, target, self.started, &Err(Failure::disconnected()));
        }
    }
}

fn failed(e: Failure) -> BoxFuture<'static, Result<Reply, Failure>> {
    std::future::ready(Err(e)).boxed()
}

pub fn not_approved(remote: &str) -> Failure {
    let message = format!("remote {remote:?} is waiting for approval on the computer");
    Failure::new(ErrorCode::NotApproved, message)
}

/// A name that a person gave to something.
pub fn label(name: &str) -> Result<String, Failure> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(Failure::bad_request("the name must have 1 to 80 characters"));
    }
    Ok(name.into())
}

pub fn missing(p: Permission) -> Failure {
    Failure::new(ErrorCode::Forbidden, format!("the permission {:?} is missing", p.name()))
}
