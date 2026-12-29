//! Shared state and the one place that decides what a request may do.

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use remoteanything_protocol::local::{Device, LogEntry, Status};
use remoteanything_protocol::message::{ErrorCode, Permission, Reply, Request, RunReport};
use remoteanything_protocol::remote::Action;
use tokio::sync::broadcast;

use crate::config::Config;
use crate::devices::Devices;
use crate::error::Failure;
use crate::files::{self, Dirs};
use crate::identity::Identity;
use crate::input::{self, Input, InputHandle};
use crate::limiter::Limiter;
use crate::media::Media;
use crate::pairing::Pairing;
use crate::remotes::Remotes;
use crate::runlog::RunLog;
use crate::{audio, power, process};

const MAX_OUTPUT: usize = 16 * 1024;

pub struct App {
    pub config: Config,
    pub identity: Identity,
    pub devices: Devices,
    pub pairing: Arc<Pairing>,
    pub limiter: Limiter,
    pub input: InputHandle,
    pub media: Media,
    pub remotes: Remotes,
    pub log: RunLog,
    /// IDs of devices whose connections must end.
    pub revoked: broadcast::Sender<String>,
    pub listening: Mutex<Vec<IpAddr>>,
    pub discovery_problem: Mutex<Option<String>>,
    pub connected: AtomicUsize,
    next_owner: AtomicU64,
}

/// Who asks: used for permissions, the log and releasing held keys.
#[derive(Clone)]
pub struct Caller {
    /// Identifies the connection to the input thread.
    pub owner: u64,
    pub name: String,
    pub permissions: BTreeSet<Permission>,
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
        Request::PointerMove { .. }
        | Request::PointerButton { .. }
        | Request::PointerScroll { .. }
        | Request::KeyCombo { .. }
        | Request::KeyEvent { .. }
        | Request::TextType { .. } => Need::Permission(Permission::Input),
        Request::MediaPlayers | Request::MediaControl { .. } | Request::MediaSeek { .. } => {
            Need::Permission(Permission::Media)
        }
        Request::VolumeGet | Request::VolumeSet(_) => Need::Permission(Permission::Audio),
        Request::Power { .. } => Need::Permission(Permission::Power),
    }
}

impl App {
    pub fn new(dirs: &Dirs, config: Config, input: InputHandle) -> Result<App> {
        dirs.create()?;
        Ok(App {
            identity: Identity::load_or_create(&dirs.state)?,
            devices: Devices::load(&dirs.state)?,
            remotes: Remotes::load(dirs.remotes(), &dirs.state)?,
            log: RunLog::new(&dirs.state),
            config,
            pairing: Arc::default(),
            limiter: Limiter::default(),
            input,
            media: Media::default(),
            revoked: broadcast::channel(16).0,
            listening: Mutex::default(),
            discovery_problem: Mutex::default(),
            connected: AtomicUsize::new(0),
            next_owner: AtomicU64::new(1),
        })
    }

    pub fn caller(&self, name: String, permissions: impl IntoIterator<Item = Permission>) -> Caller {
        let owner = self.next_owner.fetch_add(1, Ordering::Relaxed);
        Caller { owner, name, permissions: permissions.into_iter().collect() }
    }

    pub fn device_caller(&self, d: &Device) -> Caller {
        self.caller(format!("device:{} {}", d.id, d.name), d.permissions.iter().copied())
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

    pub fn status(&self) -> Status {
        let listening = self.listening.lock().unwrap();
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            server_name: self.config.name.clone(),
            server_id: self.identity.server_id(),
            fingerprint: remoteanything_protocol::handshake::encode(&self.identity.fingerprint),
            listening: listening
                .iter()
                .map(|ip| std::net::SocketAddr::new(*ip, self.config.port).to_string())
                .collect(),
            connected_devices: self.connected.load(Ordering::Relaxed),
            input_problem: input::problem(),
            discovery_problem: self.discovery_problem.lock().unwrap().clone(),
        }
    }

    /// Checks and starts a request. Input is queued before this returns, which
    /// keeps it in order; everything else happens in the returned future.
    pub fn handle(
        self: &Arc<Self>,
        caller: &Caller,
        request: Request,
    ) -> BoxFuture<'static, Result<Reply, Failure>> {
        match need(&request) {
            Need::Handshake => {
                return failed(Failure::bad_request("this connection is already authenticated"));
            }
            Need::Permission(p) if !caller.permissions.contains(&p) => return failed(missing(p)),
            Need::Permission(_) | Need::Paired => {}
        }
        let input = match request {
            Request::PointerMove { dx, dy } => Input::Move { dx, dy },
            Request::PointerButton { button, action } => Input::Button(button, action),
            Request::PointerScroll { dx, dy } => Input::Scroll { dx, dy },
            Request::KeyCombo { keys } => Input::Combo(keys),
            Request::KeyEvent { key, action } => Input::Key(key, action),
            Request::TextType { text } => {
                if text.chars().count() > remoteanything_protocol::MAX_TEXT_CHARS {
                    return failed(Failure::bad_request("text is too long"));
                }
                Input::Text(text)
            }
            other => return self.clone().slow(caller.clone(), other).boxed(),
        };
        let done = self.input.perform(caller.owner, input);
        async move { done.await.map(|()| Reply::Empty) }.boxed()
    }

    async fn slow(self: Arc<Self>, caller: Caller, request: Request) -> Result<Reply, Failure> {
        Ok(match request {
            Request::Ping => Reply::Empty,
            Request::MediaPlayers => Reply::Players(self.media.players().await?),
            Request::MediaControl { command, player } => {
                self.media.control(player.as_deref(), command).await?;
                Reply::Empty
            }
            Request::MediaSeek { offset_ms, player } => {
                self.media.seek(player.as_deref(), offset_ms).await?;
                Reply::Empty
            }
            Request::VolumeGet => Reply::Volume(audio::get().await?),
            Request::VolumeSet(change) => Reply::Volume(audio::change(&change).await?),
            Request::Power { action, dry_run } => {
                let started = Instant::now();
                let result = power::run(action, dry_run || self.config.power_dry_run).await;
                let outcome = match &result {
                    Ok(r) if r.performed => Ok(String::new()),
                    Ok(_) => Ok("dry run".to_string()),
                    Err(e) => Err(e.clone()),
                };
                let name = serde_json::to_value(action).ok();
                let name = name.as_ref().and_then(|v| v.as_str()).unwrap_or_default();
                self.record(&caller, format!("power/{name}"), started, &outcome);
                Reply::Power(result?)
            }
            Request::RemotesList => Reply::Remotes(self.remotes.list()),
            Request::RemotesGet { remote } => Reply::Remote(Box::new(self.remotes.get(&remote)?.remote)),
            Request::RemotesRun { remote, control } => {
                Reply::Run(self.run(&caller, &remote, &control).await?)
            }
            Request::PairRequest { .. }
            | Request::PairReveal { .. }
            | Request::Auth { .. }
            | Request::PointerMove { .. }
            | Request::PointerButton { .. }
            | Request::PointerScroll { .. }
            | Request::KeyCombo { .. }
            | Request::KeyEvent { .. }
            | Request::TextType { .. } => unreachable!("handled before"),
        })
    }

    /// Runs one button of an approved remote and records it either way.
    pub async fn run(&self, caller: &Caller, remote: &str, control: &str) -> Result<RunReport, Failure> {
        let started = Instant::now();
        let result = self.run_actions(caller, remote, control).await;
        let outcome = result.as_ref().map(|_| String::new()).map_err(Clone::clone);
        let target: String = format!("{remote}/{control}").chars().take(140).collect();
        self.record(caller, target, started, &outcome);
        result
    }

    async fn run_actions(&self, caller: &Caller, remote: &str, control: &str) -> Result<RunReport, Failure> {
        let loaded = self.remotes.get(remote)?;
        if !loaded.approved {
            return Err(Failure::new(
                ErrorCode::NotApproved,
                format!("remote {remote:?} is waiting for approval on the computer"),
            ));
        }
        if let Some(p) = loaded.remote.permissions.difference(&caller.permissions).next() {
            return Err(missing(*p));
        }
        let actions = loaded
            .remote
            .actions_of(control)
            .ok_or_else(|| Failure::not_found(format!("remote {remote:?} has no button {control:?}")))?;
        let mut report = RunReport::default();
        for action in actions {
            let output = self
                .act(caller, action)
                .await
                .map_err(|e| Failure::new(e.code, format!("step {}: {e}", report.steps + 1)))?;
            report.steps += 1;
            let room = MAX_OUTPUT - report.output.len();
            report.output.push_str(&output[..output.floor_char_boundary(room)]);
        }
        Ok(report)
    }

    async fn act(&self, caller: &Caller, action: &Action) -> Result<String, Failure> {
        let nothing = |()| String::new();
        match action {
            Action::Keys { keys } => {
                self.input.perform(caller.owner, Input::Combo(keys.clone())).await.map(nothing)
            }
            Action::Text { text } => {
                self.input.perform(caller.owner, Input::Text(text.clone())).await.map(nothing)
            }
            Action::Media { command } => self.media.control(None, *command).await.map(nothing),
            Action::Volume { set } => audio::change(set).await.map(|_| String::new()),
            Action::Power { action } => {
                power::run(*action, self.config.power_dry_run).await.map(|_| String::new())
            }
            Action::Launch { app } => launch(app).await.map(nothing),
            Action::Command { argv, timeout_s } => {
                let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                process::run(&argv, Duration::from_secs((*timeout_s).into())).await
            }
            Action::Script { interpreter, source, timeout_s } => {
                let argv = [interpreter.program(), "-c", source];
                process::run(&argv, Duration::from_secs((*timeout_s).into())).await
            }
            Action::Http { method, url, headers, body } => {
                let mut request = ureq::http::Request::builder().method(method.name()).uri(url);
                for (k, v) in headers {
                    request = request.header(k, v);
                }
                let request = request
                    .body(body.clone().unwrap_or_default())
                    .map_err(|e| Failure::bad_request(e.to_string()))?;
                tokio::task::spawn_blocking(move || http(request)).await.map_err(Failure::failed)?
            }
            Action::Wait { ms } => {
                tokio::time::sleep(Duration::from_millis(*ms)).await;
                Ok(String::new())
            }
        }
    }

    fn record(&self, caller: &Caller, target: String, started: Instant, outcome: &Result<String, Failure>) {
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

    /// Forgets a device and ends its connections.
    pub fn revoke(&self, id: &str) -> Result<bool> {
        let existed = self.devices.remove(id)?;
        let _ = self.revoked.send(id.to_string());
        Ok(existed)
    }
}

fn failed(e: Failure) -> BoxFuture<'static, Result<Reply, Failure>> {
    std::future::ready(Err(e)).boxed()
}

fn missing(p: Permission) -> Failure {
    Failure::new(ErrorCode::Forbidden, format!("the permission {:?} is missing", p.name()))
}

/// Both helpers hand the application over to the desktop and return at once.
async fn launch(app: &str) -> Result<(), Failure> {
    let app = app.strip_suffix(".desktop").unwrap_or(app);
    let wait = Duration::from_secs(10);
    match process::run(&["kstart", "--application", app], wait).await {
        Err(e) if e.code == ErrorCode::Unavailable => process::run(&["gtk-launch", app], wait).await,
        other => other,
    }
    .map(|_| ())
}

/// Redirects are not followed: they could lead to a host that was not declared.
fn http(request: ureq::http::Request<String>) -> Result<String, Failure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent.run(request).map_err(Failure::failed)?;
    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        return Err(Failure::failed(format!("the server answered {status}")));
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(response.body_mut().as_reader(), MAX_OUTPUT as u64),
        &mut bytes,
    )?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
