//! WebSocket connections: TLS, pairing, authentication, then requests.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{SinkExt, StreamExt};
use remoteanything_protocol::handshake::{self, Nonce, Transcript, decode, encode};
use remoteanything_protocol::local::{Device, PairingAsk};
use remoteanything_protocol::message::{Envelope, ErrorCode, PairMethod, Permission, Request, ServerMessage};
use remoteanything_protocol::{MAX_MESSAGE_BYTES, PROTOCOL_VERSION};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request as Upgrade, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::{Message, WebSocketConfig};

use crate::app::{App, Caller};
use crate::discovery::Discovery;
use crate::error::Failure;
use crate::pairing::Refusal;
use crate::{files, net};

type Socket = WebSocketStream<TlsStream<TcpStream>>;

const HANDSHAKE: Duration = Duration::from_secs(10);
const PING_EVERY: Duration = Duration::from_secs(15);
const SILENCE: Duration = Duration::from_secs(45);
const RESCAN: Duration = Duration::from_secs(5);
const MAX_CONNECTIONS: usize = 64;
/// Requests of one connection that may be in progress at a time.
const MAX_RUNNING: usize = 32;

/// Keeps one listener per usable address and follows network changes.
pub async fn listen(app: Arc<App>) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut listeners: HashMap<IpAddr, JoinHandle<()>> = HashMap::new();
    let mut discovery = None;
    loop {
        let wanted = net::listen_addresses(&app.config.interfaces).unwrap_or_else(|e| {
            tracing::error!("cannot list network interfaces: {e}");
            Vec::new()
        });
        listeners.retain(|ip, task| {
            let keep = wanted.contains(ip) && !task.is_finished();
            if !keep {
                task.abort();
                tracing::info!("no longer listening on {ip}");
            }
            keep
        });
        for ip in &wanted {
            if listeners.contains_key(ip) {
                continue;
            }
            let address = SocketAddr::new(*ip, app.config.port);
            match TcpListener::bind(address).await {
                Ok(listener) => {
                    tracing::info!("listening on {address}");
                    listeners.insert(*ip, tokio::spawn(accept(app.clone(), listener, slots.clone())));
                }
                Err(e) => tracing::warn!("cannot listen on {address}: {e}"),
            }
        }
        let active: Vec<IpAddr> = wanted.into_iter().filter(|ip| listeners.contains_key(ip)).collect();
        if app.config.discovery {
            let problem = announce(&mut discovery, &app, &active).err();
            *app.discovery_problem.lock().unwrap() = problem;
        }
        *app.listening.lock().unwrap() = active;
        tokio::time::sleep(RESCAN).await;
    }
}

fn announce(slot: &mut Option<Discovery>, app: &App, active: &[IpAddr]) -> Result<(), String> {
    let discovery = match slot {
        Some(d) => d,
        None => slot.insert(Discovery::new()?),
    };
    discovery.announce(&app.config.name, &app.identity, active, app.config.port)
}

async fn accept(app: Arc<App>, listener: TcpListener, slots: Arc<Semaphore>) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                // A port forwarded by a router still shows the public sender.
                if !net::is_private(peer.ip()) {
                    tracing::warn!("refused {peer}: not a private address");
                    continue;
                }
                let Ok(slot) = slots.clone().try_acquire_owned() else {
                    tracing::warn!("refused {peer}: too many connections");
                    continue;
                };
                let app = app.clone();
                tokio::spawn(async move {
                    if let Err(e) = serve(app, stream, peer.ip()).await {
                        tracing::debug!("{peer}: {e}");
                    }
                    drop(slot);
                });
            }
            Err(e) => {
                tracing::warn!("accept: {e}");
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}

/// Handles one connection from start to end.
pub async fn serve(app: Arc<App>, stream: TcpStream, peer: IpAddr) -> anyhow::Result<()> {
    stream.set_nodelay(true)?;
    let deadline = Instant::now() + HANDSHAKE;
    let tls = timeout_at(deadline, TlsAcceptor::from(app.identity.tls.clone()).accept(stream)).await??;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let upgrade = tokio_tungstenite::accept_hdr_async_with_config(tls, refuse_browsers, Some(config));
    let mut socket = timeout_at(deadline, upgrade).await??;

    let nonce: Nonce = files::random();
    let hello = ServerMessage::Hello {
        protocol: PROTOCOL_VERSION,
        server_id: app.identity.server_id(),
        server_name: app.config.name.clone(),
        nonce: encode(&nonce),
    };
    send(&mut socket, &hello).await?;

    // Subscribed before the device is looked up, so no revocation is missed.
    let mut revoked = app.revoked.subscribe();
    let device = match authenticate(&app, &mut socket, &nonce, peer).await {
        Ok(device) => device,
        Err(Rejected::Gone) => return Ok(()),
        Err(Rejected::Failure { failure, guess }) => {
            if guess {
                app.limiter.failure(peer);
            }
            tracing::info!("{peer}: {failure}");
            let error = ServerMessage::Error { id: None, code: failure.code, message: failure.message };
            send(&mut socket, &error).await?;
            timeout(HANDSHAKE, socket.close(None)).await??;
            return Ok(());
        }
    };
    let caller = app.device_caller(&device);
    let ok = ServerMessage::AuthOk {
        device_id: device.id.clone(),
        permissions: device.permissions.clone(),
        addresses: app.addresses(),
    };
    send(&mut socket, &ok).await?;
    tracing::info!("{} connected from {peer}", caller.name);

    app.connected.fetch_add(1, Ordering::Relaxed);
    let result = session(&app, &caller, &device.id, &mut socket, &mut revoked).await;
    app.input.release(caller.owner).await;
    app.connected.fetch_sub(1, Ordering::Relaxed);
    tracing::info!("{} disconnected", caller.name);
    result
}

/// Browsers always send `Origin`, and no web page may use one as a bridge.
/// React Native sends the address of the server itself, which is fine.
#[allow(clippy::result_large_err)] // The signature is given by tungstenite.
fn refuse_browsers(request: &Upgrade, response: Response) -> Result<Response, ErrorResponse> {
    let header = |name| request.headers().get(name).map(|v| v.to_str().unwrap_or("?"));
    match header("origin") {
        Some(origin) if origin.strip_prefix("https://") != header("host") => {
            let mut refusal = ErrorResponse::new(Some("web pages may not connect".into()));
            *refusal.status_mut() = StatusCode::FORBIDDEN;
            Err(refusal)
        }
        _ => Ok(response),
    }
}

enum Rejected {
    Gone,
    Failure {
        failure: Failure,
        /// Whether this could be someone guessing and counts against the limit.
        guess: bool,
    },
}

fn guess(code: ErrorCode, message: &str) -> Rejected {
    Rejected::Failure { failure: Failure::new(code, message), guess: true }
}

fn reject(code: ErrorCode, message: &str) -> Rejected {
    Rejected::Failure { failure: Failure::new(code, message), guess: false }
}

impl From<String> for Rejected {
    fn from(message: String) -> Self {
        guess(ErrorCode::BadRequest, &message)
    }
}

/// Lets through nothing but pairing and authentication.
async fn authenticate(
    app: &App,
    socket: &mut Socket,
    nonce: &Nonce,
    peer: IpAddr,
) -> Result<Device, Rejected> {
    if app.limiter.blocked(peer) {
        return Err(reject(ErrorCode::RateLimited, "too many failed attempts, wait a minute"));
    }
    let mut may_pair = true;
    loop {
        let deadline = Instant::now() + HANDSHAKE;
        match next_request(socket, deadline).await? {
            request @ Request::PairRequest { .. } if may_pair => {
                may_pair = false;
                pair(app, socket, request, peer).await?;
            }
            Request::Auth { protocol, device_id, signature } => {
                check_version(protocol)?;
                let unknown = || guess(ErrorCode::Unauthorized, "unknown device or wrong signature");
                let device = app.devices.get(&device_id).ok_or_else(unknown)?;
                let message = handshake::auth_message(&app.identity.fingerprint, nonce, &device_id);
                verify(&decode(&device.key)?, &message, &signature).map_err(|_| unknown())?;
                return Ok(device);
            }
            _ => return Err(guess(ErrorCode::Unauthorized, "pair or authenticate first")),
        }
    }
}

async fn pair(app: &App, socket: &mut Socket, request: Request, peer: IpAddr) -> Result<(), Rejected> {
    let Request::PairRequest { protocol, method, device_name, device_key, commitment } = request else {
        return Err(reject(ErrorCode::BadRequest, "expected pair.request"));
    };
    check_version(protocol)?;
    let length = device_name.chars().count();
    if !(1..=64).contains(&length) || device_name.chars().any(char::is_control) {
        return Err(guess(ErrorCode::BadRequest, "device_name must have 1 to 64 printable characters"));
    }
    let (key, commitment): ([u8; 32], _) = (decode(&device_key)?, decode(&commitment)?);
    let claim = app.pairing.claim().map_err(|r| match r {
        Refusal::Closed => guess(ErrorCode::PairingClosed, "open the pairing window on the computer first"),
        Refusal::Busy => reject(ErrorCode::RateLimited, "another device is pairing right now"),
    })?;

    let server_nonce: Nonce = files::random();
    reply(socket, &ServerMessage::PairChallenge { nonce: encode(&server_nonce) }).await?;
    let Request::PairReveal { nonce, signature, proof } =
        next_request(socket, Instant::now() + HANDSHAKE).await?
    else {
        return Err(guess(ErrorCode::BadRequest, "expected pair.reveal"));
    };
    let client_nonce: Nonce = decode(&nonce)?;
    if !handshake::same(&handshake::commitment(&client_nonce), &commitment) {
        return Err(guess(ErrorCode::PairingRejected, "the nonce does not match the commitment"));
    }
    let transcript = Transcript {
        fingerprint: &app.identity.fingerprint,
        device_key: &key,
        device_name: &device_name,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
    }
    .hash();
    verify(&key, &transcript, &signature)
        .map_err(|_| guess(ErrorCode::PairingRejected, "the signature is wrong"))?;
    if method == PairMethod::Qr {
        let sent = decode(proof.as_deref().unwrap_or_default())?;
        if !handshake::same(&sent, &handshake::qr_proof(&claim.secret, &transcript)) {
            return Err(guess(ErrorCode::PairingRejected, "the QR code is not valid any more"));
        }
    }
    reply(socket, &ServerMessage::PairPending).await?;

    let id = handshake::device_id(&key);
    let ask = PairingAsk {
        device_id: id.clone(),
        device_name: device_name.clone(),
        method,
        code: handshake::comparison_code(&transcript),
        peer: peer.to_canonical().to_string(),
    };
    let accepted = tokio::select! {
        accepted = claim.ask(ask) => accepted,
        // The device went away, or talks although it has to wait.
        _ = next_request(socket, Instant::now() + crate::pairing::WINDOW * 2) => return Err(Rejected::Gone),
    };
    if !accepted {
        return Err(guess(ErrorCode::PairingRejected, "pairing was not accepted on the computer"));
    }
    let permissions = Permission::ALL.to_vec();
    let device = Device {
        id: id.clone(),
        name: device_name,
        key: device_key,
        permissions: permissions.clone(),
        paired_at: files::unix_time(),
    };
    app.devices.add(device).map_err(|e| reject(ErrorCode::Failed, &e.to_string()))?;
    reply(socket, &ServerMessage::PairDone { device_id: id, permissions }).await
}

fn check_version(protocol: u32) -> Result<(), Rejected> {
    if protocol == PROTOCOL_VERSION {
        return Ok(());
    }
    let message = format!("this computer speaks protocol {PROTOCOL_VERSION}, the device {protocol}");
    Err(reject(ErrorCode::UnsupportedProtocol, &message))
}

fn verify(key: &[u8; 32], message: &[u8], signature: &str) -> Result<(), String> {
    let signature = Signature::from_bytes(&decode(signature)?);
    let key = VerifyingKey::from_bytes(key).map_err(|e| e.to_string())?;
    key.verify_strict(message, &signature).map_err(|e| e.to_string())
}

async fn next_request(socket: &mut Socket, deadline: Instant) -> Result<Request, Rejected> {
    loop {
        match timeout_at(deadline, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                return serde_json::from_str::<Envelope>(&text)
                    .map(|e| e.request)
                    .map_err(|e| guess(ErrorCode::BadRequest, &e.to_string()));
            }
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
            Ok(Some(Ok(Message::Binary(_)))) => {
                return Err(guess(ErrorCode::BadRequest, "messages must be text"));
            }
            _ => return Err(Rejected::Gone),
        }
    }
}

async fn reply(socket: &mut Socket, message: &ServerMessage) -> Result<(), Rejected> {
    send(socket, message).await.map_err(|_| Rejected::Gone)
}

async fn send(socket: &mut Socket, message: &ServerMessage) -> anyhow::Result<()> {
    let text = serde_json::to_string(message)?;
    Ok(timeout(HANDSHAKE, socket.send(Message::text(text))).await??)
}

async fn session(
    app: &Arc<App>,
    caller: &Caller,
    device_id: &str,
    socket: &mut Socket,
    revoked: &mut tokio::sync::broadcast::Receiver<String>,
) -> anyhow::Result<()> {
    let (answers, mut outgoing) = mpsc::channel::<ServerMessage>(MAX_RUNNING * 2);
    let running = Arc::new(Semaphore::new(MAX_RUNNING));
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            message = socket.next() => {
                heard = Instant::now();
                let text = match message {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_))) | None => return Ok(()),
                    Some(Ok(_)) => {
                        send(socket, &error(None, Failure::bad_request("messages must be text"))).await?;
                        continue;
                    }
                    Some(Err(e)) => return Err(e.into()),
                };
                let Envelope { id, request } = match serde_json::from_str(&text) {
                    Ok(envelope) => envelope,
                    Err(e) => {
                        // Even a broken request gets its answer if the ID is readable.
                        let id = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["id"].as_u64());
                        send(socket, &error(id, Failure::bad_request(e.to_string()))).await?;
                        continue;
                    }
                };
                // Waiting here slows down a client that sends faster than we work.
                let slot = running.clone().acquire_owned().await?;
                let work = app.handle(caller, request);
                let answers = answers.clone();
                tokio::spawn(async move {
                    let message = match (work.await, id) {
                        (Ok(data), Some(id)) => Some(ServerMessage::Result { id, data }),
                        (Ok(_), None) => None,
                        (Err(e), id) => Some(error(id, e)),
                    };
                    if let Some(m) = message {
                        let _ = answers.send(m).await;
                    }
                    drop(slot);
                });
            }
            Some(message) = outgoing.recv() => send(socket, &message).await?,
            gone = revoked.recv() => {
                // After missing messages, look the device up instead.
                let gone = gone.map_or_else(|_| app.devices.get(device_id).is_none(), |id| id == device_id);
                if gone {
                    let e = Failure::new(ErrorCode::Unauthorized, "this device was removed on the computer");
                    send(socket, &error(None, e)).await?;
                    timeout(HANDSHAKE, socket.close(None)).await??;
                    return Ok(());
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > SILENCE {
                    anyhow::bail!("the device went silent");
                }
                timeout(HANDSHAKE, socket.send(Message::Ping(Vec::new().into()))).await??;
            }
        }
    }
}

fn error(id: Option<u64>, e: Failure) -> ServerMessage {
    ServerMessage::Error { id, code: e.code, message: e.message }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_pages_are_refused_and_react_native_is_not() {
        let allowed = |origin: Option<&str>| {
            let mut request = Upgrade::builder().header("Host", "192.168.1.5:9797");
            if let Some(o) = origin {
                request = request.header("Origin", o);
            }
            refuse_browsers(&request.body(()).unwrap(), Response::new(())).is_ok()
        };
        assert!(allowed(None) && allowed(Some("https://192.168.1.5:9797")));
        assert!(!allowed(Some("https://example.org")) && !allowed(Some("null")) && !allowed(Some("")));
    }
}
