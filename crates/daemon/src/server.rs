//! WebSocket connections: TLS, pairing, authentication, then requests.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{SinkExt, StreamExt};
use remoteanything_protocol::handshake::{self, Nonce, Transcript, decode, encode};
use remoteanything_protocol::local::{Device, PairingAsk};
use remoteanything_protocol::message::{
    Envelope, ErrorCode, PairMethod, Permission, Press, Request, ServerMessage,
};
use remoteanything_protocol::{MAX_MESSAGE_BYTES, PROTOCOL_VERSION};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, timeout, timeout_at};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request as Upgrade, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::{Message, WebSocketConfig};

use crate::app::{App, Caller};
use crate::config::Announce;
use crate::discovery::{self, Discovery, HomeNetworks};
use crate::error::Failure;
use crate::pairing::Refusal;
use crate::text::brief;
use crate::{files, input, net};

type Socket = WebSocketStream<TlsStream<TcpStream>>;

const HANDSHAKE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_secs(1);
/// Ticks between pings, and ticks without any sign of life that end a connection.
const PING_EVERY: u32 = 15;
const SILENCE: u32 = 45;
/// The same while the device holds a key or button down, which would otherwise
/// stay pressed long after the signal was lost.
const PING_EVERY_HOLDING: u32 = 1;
const SILENCE_HOLDING: u32 = 5;
const RESCAN: Duration = Duration::from_secs(5);
/// Requests of one connection that may be in progress at a time.
const MAX_RUNNING: usize = 32;
/// Requests of one connection that may wait for that, and their size in bytes.
const MAX_WAITING: usize = 256;
const MAX_WAITING_BYTES: usize = 1024 * 1024;
/// Time to tell a removed device why it is disconnected.
const FAREWELL: Duration = Duration::from_secs(2);

/// Keeps one listener per usable address and follows network changes.
pub async fn listen(app: Arc<App>) {
    let mut listeners: HashMap<IpAddr, JoinHandle<()>> = HashMap::new();
    let mut discovery = None;
    let mut home = HomeNetworks::default();
    loop {
        let interfaces = net::listen_interfaces(&app.config.interfaces).unwrap_or_else(|e| {
            tracing::error!("cannot list network interfaces: {e}");
            Vec::new()
        });
        let wanted = net::sorted(&interfaces);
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
                    listeners.insert(*ip, tokio::spawn(accept(app.clone(), listener)));
                }
                Err(e) => tracing::warn!("cannot listen on {address}: {e}"),
            }
        }
        let active: Vec<IpAddr> = wanted.into_iter().filter(|ip| listeners.contains_key(ip)).collect();
        let mode = app.config.discovery;
        let (home, mut problem) = match mode {
            Announce::Home => {
                home.interfaces().await.map_or_else(|e| (BTreeSet::new(), Some(e)), |h| (h, None))
            }
            _ => (BTreeSet::new(), None),
        };
        let mut local = discovery::addresses(mode, &interfaces, &home);
        local.retain(|ip| active.contains(ip));
        if discovery.is_some() || !local.is_empty() {
            problem = announce(&mut discovery, &app, local).err().or(problem);
        }
        *app.discovery_problem.lock().unwrap() = problem;
        *app.listening.lock().unwrap() = active;
        tokio::time::sleep(RESCAN).await;
    }
}

fn announce(slot: &mut Option<Discovery>, app: &App, local: Vec<IpAddr>) -> Result<(), String> {
    let discovery = match slot {
        Some(d) => d,
        None => slot.insert(Discovery::new()?),
    };
    discovery.announce(&app.config.name, &app.identity, local, app.config.port)
}

/// Serves everyone who connects to one address.
pub async fn accept(app: Arc<App>, listener: TcpListener) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let app = app.clone();
                tokio::spawn(async move {
                    if let Err(e) = serve(app, stream, peer.ip()).await {
                        tracing::debug!("{peer}: {}", brief(&e.to_string()));
                    }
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
    let ticket = app.admission.enter(peer).map_err(anyhow::Error::msg)?;
    stream.set_nodelay(true)?;
    let own = stream.local_addr()?;
    let deadline = Instant::now() + HANDSHAKE;
    let tls = timeout_at(deadline, TlsAcceptor::from(app.identity.tls.clone()).accept(stream)).await??;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let upgrade = tokio_tungstenite::accept_hdr_async_with_config(
        tls,
        |request: &Upgrade, response| check_origin(request, response, own),
        Some(config),
    );
    let mut socket = timeout_at(deadline, upgrade).await??;

    let nonce: Nonce = files::random();
    let hello = ServerMessage::Hello {
        protocol: PROTOCOL_VERSION,
        server_id: app.identity.server_id(),
        server_name: app.config.name.clone(),
        nonce: encode(&nonce),
    };
    send(&mut socket, &hello).await?;

    let connection = match authenticate(&app, &mut socket, &nonce, peer).await {
        Ok(device) => app.connect_device(&device),
        Err(Rejected::Gone) => return Ok(()),
        Err(Rejected::Failure { failure, guess }) => {
            if guess {
                app.limiter.failure(peer);
            }
            Err(failure)
        }
    };
    let connection = match connection {
        Ok(c) => c,
        Err(failure) => {
            tracing::info!("{peer}: {}", brief(&failure.message));
            return farewell(&mut socket, failure).await;
        }
    };
    app.admission.remember(peer);
    drop(ticket);
    let caller = connection.caller.clone();
    let name = brief(&caller.name);
    tracing::info!("{name} connected from {peer}");

    // Around the whole session: whatever it waits for, removal comes first.
    let result = tokio::select! {
        biased;
        () = caller.gone.cancelled() => None,
        result = session(&app, &caller, &mut socket) => Some(result),
    };
    drop(connection);
    tracing::info!("{name} disconnected");
    match result {
        Some(result) => result,
        None => {
            let removed = Failure::new(ErrorCode::Unauthorized, "this device was removed on the computer");
            farewell(&mut socket, removed).await
        }
    }
}

async fn farewell(socket: &mut Socket, failure: Failure) -> anyhow::Result<()> {
    timeout(FAREWELL, async {
        send(socket, &error(None, failure)).await?;
        socket.close(None).await?;
        // The other side can only read the reason while the socket is open.
        while let Some(Ok(_)) = socket.next().await {}
        Ok(())
    })
    .await?
}

/// Browsers always send `Origin`, and no web page may use one as a bridge.
/// React Native sends the address it connects to, which is fine if that is
/// really this computer and not a name that somebody pointed here.
#[allow(clippy::result_large_err)] // The signature is given by tungstenite.
fn check_origin(request: &Upgrade, response: Response, own: SocketAddr) -> Result<Response, ErrorResponse> {
    let header = |name| request.headers().get(name).map(|v| v.to_str().unwrap_or("?"));
    let host = header("host").unwrap_or_default();
    let same_origin = header("origin").is_none_or(|o| o.strip_prefix("https://") == Some(host));
    if same_origin && is_own(host, own, &host_name()) {
        return Ok(response);
    }
    let mut refusal = ErrorResponse::new(Some("this is not an address of this computer".into()));
    *refusal.status_mut() = StatusCode::FORBIDDEN;
    Err(refusal)
}

fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_lowercase()
}

/// Whether `host:port` names the address this connection arrived at: the
/// address itself, the host name, or that name from mDNS or Tailscale.
fn is_own(host: &str, own: SocketAddr, name: &str) -> bool {
    if let Ok(address) = host.parse::<SocketAddr>() {
        return address.ip() == own.ip().to_canonical() && address.port() == own.port();
    }
    let Some((called, port)) = host.rsplit_once(':') else { return false };
    let called = called.to_lowercase();
    let rest = called.strip_prefix(name).filter(|_| !name.is_empty());
    port.parse() == Ok(own.port())
        && (called == "localhost" && own.ip().is_loopback()
            || rest.is_some_and(|r| {
                r.is_empty() || r == ".local" || r.starts_with('.') && r.ends_with(".ts.net")
            }))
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
    let refused = |r| match r {
        Refusal::Closed => guess(ErrorCode::PairingClosed, "open the pairing window on the computer first"),
        Refusal::WrongMethod if method == PairMethod::Pin => {
            guess(ErrorCode::PairingClosed, "the computer shows a QR code, scan it")
        }
        Refusal::WrongMethod => guess(ErrorCode::PairingClosed, "the computer expects pairing by code"),
        Refusal::Busy => reject(ErrorCode::RateLimited, "another device is pairing right now"),
    };
    let secret = app.pairing.secret(method).map_err(refused)?;
    // With a QR code, only a device that knows the secret may occupy the window.
    let claim = match method {
        PairMethod::Pin => Some(app.pairing.claim(&secret).map_err(refused)?),
        PairMethod::Qr => None,
    };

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
        if !handshake::same(&sent, &handshake::qr_proof(&secret, &transcript)) {
            return Err(guess(ErrorCode::PairingRejected, "the QR code is not valid any more"));
        }
    }
    let claim = match claim {
        Some(c) => c,
        None => app.pairing.claim(&secret).map_err(refused)?,
    };
    reply(socket, &ServerMessage::PairPending).await?;

    let id = handshake::device_id(&key);
    let ask = PairingAsk {
        device_id: id.clone(),
        device_name: device_name.clone(),
        method,
        peer: peer.to_canonical().to_string(),
    };
    let accepted = tokio::select! {
        accepted = claim.ask(ask, handshake::comparison_code(&transcript)) => accepted,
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

async fn session(app: &Arc<App>, caller: &Caller, socket: &mut Socket) -> anyhow::Result<()> {
    let ok = ServerMessage::AuthOk {
        device_id: caller.device.clone(),
        permissions: caller.permissions.iter().copied().collect(),
        addresses: app.addresses(),
    };
    send(socket, &ok).await?;

    let (answers, mut outgoing) = mpsc::channel::<ServerMessage>(MAX_RUNNING * 2);
    let running = Arc::new(Semaphore::new(MAX_RUNNING));
    // Read ahead, because only reading shows that the device has gone.
    let mut waiting: VecDeque<(Envelope, usize)> = VecDeque::new();
    let mut waiting_bytes = 0;
    // Keys and buttons that are down once everything accepted is performed.
    let mut holding: HashSet<u16> = HashSet::new();
    let mut tick = tokio::time::interval(TICK);
    // A late tick must not count the time this loop was busy as silence.
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut silent = 0;
    loop {
        while !waiting.is_empty()
            && let Ok(slot) = running.clone().try_acquire_owned()
            && let Some((Envelope { id, request }, size)) = waiting.pop_front()
        {
            waiting_bytes -= size;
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
        tokio::select! {
            message = socket.next() => {
                silent = 0;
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
                match serde_json::from_str::<Envelope>(&text) {
                    Ok(e) => {
                        if e.id.is_none()
                            && let Some((Envelope { id: None, request: last }, _)) = waiting.back_mut()
                            && input::merge(last, &e.request)
                        {
                            continue;
                        }
                        let held = input::holds(&e.request);
                        // Letting go of something is never refused. Each time
                        // needs an accepted press, which limits it too.
                        let release = held.is_some_and(|(code, p)| p == Press::Up && holding.contains(&code));
                        let full = waiting.len() >= MAX_WAITING || waiting_bytes + text.len() > MAX_WAITING_BYTES;
                        if full && !release {
                            let full = Failure::new(ErrorCode::RateLimited, "too many requests are waiting");
                            send(socket, &error(e.id, full)).await?;
                            continue;
                        }
                        match held {
                            Some((code, Press::Down)) => drop(holding.insert(code)),
                            Some((code, Press::Up)) => drop(holding.remove(&code)),
                            _ => {}
                        }
                        waiting_bytes += text.len();
                        waiting.push_back((e, text.len()));
                    }
                    Err(e) => {
                        // Even a broken request gets its answer if the ID is readable.
                        let id = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["id"].as_u64());
                        send(socket, &error(id, Failure::bad_request(e.to_string()))).await?;
                    }
                }
            }
            // Only wakes the loop, which then starts what is waiting.
            _ = running.acquire(), if !waiting.is_empty() => {}
            Some(message) = outgoing.recv() => send(socket, &message).await?,
            _ = tick.tick() => {
                // Until it is really up, not only until the release arrived.
                let holds = !holding.is_empty() || app.input.may_hold(caller.owner);
                let (every, limit) = if !holds {
                    (PING_EVERY, SILENCE)
                } else {
                    (PING_EVERY_HOLDING, SILENCE_HOLDING)
                };
                silent += 1;
                if silent > limit {
                    // Ending the connection releases what it holds.
                    anyhow::bail!("the device went silent");
                }
                if silent % every == 0 {
                    timeout(HANDSHAKE, socket.send(Message::Ping(Vec::new().into()))).await??;
                }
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
    fn only_own_addresses_are_accepted() {
        let own: SocketAddr = "192.168.1.5:9797".parse().unwrap();
        let allowed = |host: &str, origin: Option<&str>| {
            let mut request = Upgrade::builder().header("Host", host);
            if let Some(o) = origin {
                request = request.header("Origin", o);
            }
            check_origin(&request.body(()).unwrap(), Response::new(()), own).is_ok()
        };
        let host = "192.168.1.5:9797";
        assert!(allowed(host, None) && allowed(host, Some("https://192.168.1.5:9797")));
        for origin in ["https://example.org", "http://192.168.1.5:9797", "null", ""] {
            assert!(!allowed(host, Some(origin)), "{origin}");
        }
        // A name of somebody else that resolves to this computer.
        assert!(!allowed("evil.example:9797", Some("https://evil.example:9797")));
        assert!(!allowed("evil.example:9797", None) && !allowed("192.168.1.6:9797", None));
    }

    #[test]
    fn own_names() {
        let own = |host: &str| is_own(host, "192.168.1.5:9797".parse().unwrap(), "desk");
        assert!(own("desk:9797") && own("Desk.local:9797") && own("desk.tail1234.ts.net:9797"));
        for other in
            ["desk", "desk:80", "desk.evil.example:9797", "deskts.net:9797", "localhost:9797", ":9797"]
        {
            assert!(!own(other), "{other}");
        }
        assert!(is_own("localhost:9797", "127.0.0.1:9797".parse().unwrap(), ""));
        assert!(is_own("[::1]:9797", "[::1]:9797".parse().unwrap(), ""));
        assert!(!is_own(":9797", "127.0.0.1:9797".parse().unwrap(), ""));
    }
}
