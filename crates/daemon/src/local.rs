//! The two Unix sockets for programs of the same user on this computer.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use remoteanything_protocol::handshake::{self, PairingUri};
use remoteanything_protocol::local::{AgentRequest, HostRequest, LocalReply};
use remoteanything_protocol::message::PairMethod;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::app::{App, Caller};
use crate::error::Failure;
use crate::files::Dirs;
use crate::lights::NewLight;
use crate::pairing::{self, Decision};

const MAX_LINE: u64 = 1024 * 1024;

#[derive(Clone, Copy)]
enum Role {
    /// The person at the computer.
    Host,
    /// An assistant, through the MCP server.
    Agent,
}

/// Binds both sockets. Fails if another daemon is running.
pub async fn start(app: Arc<App>, dirs: &Dirs) -> Result<()> {
    for (path, role) in [(dirs.host_socket(), Role::Host), (dirs.agent_socket(), Role::Agent)] {
        let listener = bind(&path).await?;
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    continue;
                };
                let me = rustix::process::getuid().as_raw();
                if stream.peer_cred().map(|c| c.uid()).ok() != Some(me) {
                    continue;
                }
                let app = app.clone();
                tokio::spawn(async move {
                    if let Err(e) = serve(app, stream, role).await {
                        tracing::debug!("local connection: {e}");
                    }
                });
            }
        });
    }
    Ok(())
}

async fn bind(path: &Path) -> Result<UnixListener> {
    if UnixStream::connect(path).await.is_ok() {
        anyhow::bail!("another remoteanythingd is already running ({})", path.display());
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).with_context(|| format!("cannot open {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Closes a pairing window when the program that shows it goes away.
struct Opened(Arc<App>, bool);

impl Drop for Opened {
    fn drop(&mut self) {
        if self.1 {
            self.0.pairing.close();
        }
    }
}

async fn serve(app: Arc<App>, stream: UnixStream, role: Role) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader);
    let mut opened = Opened(app.clone(), false);
    // Dropped at the end, which stops what is still in progress.
    let connection = app.connect_assistant();
    loop {
        let mut line = String::new();
        (&mut reader).take(MAX_LINE).read_line(&mut line).await?;
        if !line.ends_with('\n') {
            break;
        }
        let work = async {
            match role {
                Role::Host => match serde_json::from_str(&line) {
                    Ok(request) => host(&app, request, &mut opened).await,
                    Err(e) => Err(Failure::bad_request(e.to_string())),
                },
                Role::Agent => match serde_json::from_str(&line) {
                    Ok(request) => agent(&app, &connection.caller, request).await,
                    Err(e) => Err(Failure::bad_request(e.to_string())),
                },
            }
        };
        // Nobody sends a second request before the answer, so readable means closed.
        let reply = tokio::select! {
            reply = work => reply.unwrap_or_else(|e| LocalReply::Error(e.message)),
            _ = reader.fill_buf() => break,
        };
        let mut bytes = serde_json::to_vec(&reply)?;
        bytes.push(b'\n');
        writer.write_all(&bytes).await?;
    }
    Ok(())
}

async fn host(app: &Arc<App>, request: HostRequest, opened: &mut Opened) -> Result<LocalReply, Failure> {
    Ok(match request {
        HostRequest::Status => LocalReply::Status(app.status()),
        HostRequest::PairOpen { method, address } => {
            let address = app.pairing_address(address.as_deref())?;
            let secret = app.pairing.open(method);
            opened.1 = true;
            let name = app.tailscale_name().map(|name| format!("{name}:{}", app.config.port));
            let others = app.addresses().into_iter().chain(name).filter(|a| *a != address).collect();
            let fingerprint = handshake::encode(&app.identity.fingerprint);
            let uri = (method == PairMethod::Qr).then(|| {
                let address = address.clone();
                PairingUri { fingerprint: app.identity.fingerprint, secret, address }.to_string()
            });
            LocalReply::PairingOpen {
                uri,
                trusted: app.is_trusted(&address),
                address,
                others,
                fingerprint,
                seconds: pairing::WINDOW.as_secs(),
            }
        }
        HostRequest::PairWait => match app.pairing.wait_for_ask().await {
            Some(ask) => LocalReply::PairingAsk(ask),
            None => LocalReply::PairingClosed,
        },
        HostRequest::PairCheck { device_id, code } => decided(app.pairing.check(&device_id, &code))?,
        HostRequest::PairDecide { device_id, accept, code, sensitive } => {
            decided(app.pairing.decide_with(&device_id, accept, &code, sensitive))?
        }
        HostRequest::PairClose => {
            app.pairing.close();
            LocalReply::Done
        }
        HostRequest::Devices => LocalReply::Devices(app.devices.list()),
        HostRequest::Revoke { device_id } => {
            if !app.revoke(&device_id).map_err(Failure::failed)? {
                return Err(Failure::not_found(format!("no device {device_id:?}")));
            }
            LocalReply::Done
        }
        HostRequest::Permit { device_id, permissions, allowed } => {
            if !app.permit(&device_id, &permissions, allowed).map_err(Failure::failed)? {
                return Err(Failure::not_found(format!("no device {device_id:?}")));
            }
            LocalReply::Devices(app.devices.list())
        }
        HostRequest::Remotes => LocalReply::Remotes(app.remotes.list("")),
        HostRequest::RemoteAuthors => LocalReply::RemoteAuthors(app.remotes.authors()),
        HostRequest::RemoteShow { remote } => show(app.remotes.get(&remote)?),
        HostRequest::RemoteImport { toml } => {
            let loaded = app.remotes.import(&toml);
            app.check_links();
            show(loaded?)
        }
        HostRequest::RemoteApprove { remote, hash } => {
            app.remotes.approve(&remote, &hash)?;
            app.check_links();
            LocalReply::Done
        }
        HostRequest::RemoteDisable { remote } => {
            app.remotes.disable(&remote)?;
            app.check_links();
            LocalReply::Done
        }
        HostRequest::Catalogue => catalogue(app),
        HostRequest::CatalogueAllow { allowed } => {
            app.remotes.allow_ready(allowed)?;
            app.check_links();
            catalogue(app)
        }
        HostRequest::Lights => {
            app.lights.check()?;
            LocalReply::Lights(app.lights.own(app.is_home()).await)
        }
        HostRequest::LightsFind => LocalReply::LightsFound(app.lights.find().await?),
        HostRequest::LightAdd { name, device, key, address, version } => {
            let new = NewLight { name, device, key, address, version };
            app.lights.add(new, app.is_home()).await?;
            LocalReply::Lights(app.lights.own(app.is_home()).await)
        }
        HostRequest::LightRemove { light } => {
            app.lights.remove(&light)?;
            LocalReply::Lights(app.lights.own(app.is_home()).await)
        }
        HostRequest::HomeAssistantSet { address, token } => {
            app.lights.use_home_assistant(&address, &token, app.is_home()).await?;
            LocalReply::Lights(app.lights.own(app.is_home()).await)
        }
        HostRequest::HomeAssistantRemove => {
            app.lights.forget_home_assistant()?;
            LocalReply::Lights(app.lights.own(app.is_home()).await)
        }
        HostRequest::Log { limit } => LocalReply::Log(app.log.tail(limit)),
    })
}

fn catalogue(app: &App) -> LocalReply {
    let remotes = &app.remotes;
    LocalReply::Catalogue {
        allowed: remotes.ready_allowed(),
        remotes: remotes.catalogue(),
        replaced: remotes.replaced(),
    }
}

fn decided(decision: Decision) -> Result<LocalReply, Failure> {
    match decision {
        Decision::Accepted | Decision::Refused => Ok(LocalReply::Done),
        Decision::WrongCode => Err(Failure::bad_request("the code is different, the device was refused")),
        Decision::Gone => Err(Failure::not_found("this device is not waiting any more")),
    }
}

async fn agent(app: &Arc<App>, caller: &Caller, request: AgentRequest) -> Result<LocalReply, Failure> {
    Ok(match request {
        AgentRequest::Remotes => {
            let mut all = app.remotes.list("");
            // Only the approval of a person counts for assistants.
            all.iter_mut().for_each(|r| r.approved &= !std::mem::take(&mut r.unreviewed));
            LocalReply::Remotes(all)
        }
        AgentRequest::RemoteShow { remote } => show(app.remotes.get(&remote)?),
        AgentRequest::RemoteRun { remote, control, value } => {
            LocalReply::Run(app.run(caller, &remote, &control, value.as_ref()).await?)
        }
        AgentRequest::RemoteCreate { remote } => {
            let loaded = app.remotes.create(&remote, "")?;
            app.check_links();
            tracing::info!("an assistant created remote {:?}, waiting for approval", remote.id);
            show(loaded)
        }
        AgentRequest::Log { limit } => LocalReply::Log(app.log.tail(limit)),
    })
}

fn show(loaded: crate::remotes::Loaded) -> LocalReply {
    LocalReply::Remote {
        toml: loaded.toml,
        hash: loaded.hash,
        // A person can still approve it, for assistants and links.
        approved: loaded.approved && !loaded.unreviewed,
        unreviewed: loaded.unreviewed,
        watched: loaded.watched,
    }
}
