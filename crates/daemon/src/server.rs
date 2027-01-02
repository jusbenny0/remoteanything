//! WebSocket connections: TLS, pairing, authentication, then requests.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{FutureExt, SinkExt, StreamExt};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::upgrade::Upgraded;
use hyper::{StatusCode, header};
use hyper_util::rt::{TokioIo, TokioTimer};
use remoteanything_protocol::handshake::{self, Nonce, Transcript, decode, encode};
use remoteanything_protocol::local::{Device, PairingAsk};
use remoteanything_protocol::message::{
    Envelope, ErrorCode, PairMethod, Permission, Reply, Request, ServerMessage, Topic,
};
use remoteanything_protocol::text::brief;
use remoteanything_protocol::{MAX_MESSAGE_BYTES, PROTOCOL_VERSION};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, MissedTickBehavior, timeout, timeout_at};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{Request as Upgrade, create_response};
use tokio_tungstenite::tungstenite::protocol::{Message, Role, WebSocketConfig};

use crate::admission::Ticket;
use crate::app::{self, App, Caller};
use crate::config::{Announce, Networks};
use crate::discovery::{self, Discovery};
use crate::error::Failure;
use crate::events::Latest;
use crate::home::HomeNetworks;
use crate::net::Places;
use crate::pairing::Refusal;
use crate::transfer::Activity;
use crate::{files, net, tailscale, web};

type Socket = WebSocketStream<TokioIo<Upgraded>>;

const HANDSHAKE: Duration = Duration::from_secs(10);
/// Longest silence of a connection that is not a WebSocket.
const IDLE: Duration = Duration::from_secs(5);
/// Longest life of a connection that only loads the client.
const PAGES: Duration = Duration::from_secs(60);
/// First byte of every TLS connection, never one of plain HTTP.
const TLS_HANDSHAKE: u8 = 0x16;
const TICK: Duration = Duration::from_secs(1);
/// Ticks between pings, and ticks without any sign of life that end a connection.
const PING_EVERY: u32 = 15;
const SILENCE: u32 = 45;
/// Ticks without a message while the device holds a key or button down, which
/// would otherwise stay pressed long after the signal was lost. Answers to pings
/// do not count: a browser sends them even for a page that is frozen.
const SILENCE_HOLDING: u32 = 5;
const RESCAN: Duration = Duration::from_secs(5);
/// Scans between two questions to Tailscale if the addresses stay the same.
const ASK_TAILSCALE: u32 = 6;
/// Requests of one connection that may be in progress at a time.
const MAX_RUNNING: usize = 32;
/// Requests of one connection that may wait for that, and their size in bytes.
const MAX_WAITING: usize = 256;
const MAX_WAITING_BYTES: usize = 1024 * 1024;
/// Time to tell a removed device why it is disconnected.
const FAREWELL: Duration = Duration::from_secs(2);

/// Keeps one listener per usable address and follows network changes.
pub async fn listen(app: Arc<App>) {
    let mut listeners: HashMap<(String, Option<u32>, IpAddr), JoinHandle<()>> = HashMap::new();
    let mut discovery = None;
    let mut home = HomeNetworks::new(&app.config_dir);
    let mut asked = 0;
    if app.config.tailscale_https {
        tokio::spawn(tailscale::keep_certificate(app.clone()));
    }
    loop {
        let config = &app.config;
        let only_home = config.networks == Networks::Home && config.interfaces.is_empty();
        let (at_home, mut problem) = if only_home || config.discovery == Announce::Home {
            home.interfaces().await.map_or_else(|e| (BTreeSet::new(), Some(e)), |h| (h, None))
        } else {
            (BTreeSet::new(), None)
        };
        *app.local_problem.lock().unwrap() = problem.clone().filter(|_| only_home);
        let places = Places {
            interfaces: &config.interfaces,
            everywhere: !only_home,
            home: at_home.clone(),
            no_tailscale: home.refuses_tailscale(),
        };
        let interfaces = net::listen_interfaces(&places).unwrap_or_else(|e| {
            tracing::error!("cannot list network interfaces: {e}");
            Vec::new()
        });
        // The number is read before listening, so if it changes in between, the
        // next scan notices.
        let doors: BTreeSet<_> = net::doors(&interfaces)
            .into_iter()
            .map(|(name, ip)| (name.clone(), net::number(&name), ip))
            .collect();
        listeners.retain(|door, task| {
            let keep = doors.contains(door) && !task.is_finished();
            if !keep {
                task.abort();
                tracing::info!("no longer listening on {} ({})", door.2, door.0);
            }
            keep
        });
        for door in doors {
            if listeners.contains_key(&door) {
                continue;
            }
            let (name, _, ip) = &door;
            let address = SocketAddr::new(*ip, app.config.port);
            match net::bind(name, address) {
                Ok(listener) => {
                    tracing::info!("listening on {address} ({name})");
                    listeners.insert(door, tokio::spawn(accept(app.clone(), listener)));
                }
                Err(e) => tracing::warn!("cannot listen on {address} ({name}): {e}"),
            }
        }
        let open = |ip: &IpAddr| listeners.keys().any(|(_, _, own)| own == ip);
        let (active, closed): (Vec<_>, Vec<_>) = net::sorted(&interfaces).into_iter().partition(open);
        *app.closed.lock().unwrap() = closed;
        let mode = app.config.discovery;
        problem = problem.filter(|_| mode == Announce::Home);
        let mut local = discovery::addresses(mode, &interfaces, &at_home);
        local.retain(|ip| active.contains(ip));
        if discovery.is_some() || !local.is_empty() {
            problem = announce(&mut discovery, &app, local).err().or(problem);
        }
        *app.discovery_problem.lock().unwrap() = problem;
        let changed = *app.listening.lock().unwrap() != active;
        if active.iter().any(|ip| net::is_tailscale(*ip)) {
            if changed || asked == 0 {
                *app.tailscale.lock().unwrap() = tailscale::read(&app.config.tailscale_socket).await;
            }
            asked = (asked + 1) % ASK_TAILSCALE;
        } else {
            *app.tailscale.lock().unwrap() = None;
            asked = 0;
        }
        *app.listening.lock().unwrap() = active;
        app.looked.notify_one();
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
    let mut first = [0];
    timeout(IDLE, stream.peek(&mut first)).await??;
    if first[0] != TLS_HANDSHAKE {
        let own = &app.own(own);
        let redirect = service_fn(|request| async move { web::redirect(&request, own) });
        return Ok(timeout(PAGES, http().keep_alive(false).serve_connection(TokioIo::new(stream), redirect))
            .await??);
    }
    let tls = timeout(HANDSHAKE, TlsAcceptor::from(app.identity.tls.clone()).accept(stream)).await??;
    // Goes with the WebSocket if this becomes one, and ends with the pages otherwise.
    let ticket = Mutex::new(Some(ticket));
    let activity = Activity::default();
    let service = service_fn(|request| answer_http(&app, request, own, peer, &ticket, &activity));
    tokio::select! {
        result = http().serve_connection(TokioIo::new(tls), service).with_upgrades() => Ok(result?),
        () = overtime(&activity) => anyhow::bail!("this took too long"),
    }
}

/// Returns when the connection should end: pages have a fixed time, a file as
/// long as it makes progress and the device may have it.
async fn overtime(activity: &Activity) {
    loop {
        match activity.current() {
            Some(moving) => {
                let _ = timeout(TICK, moving.stop.cancelled()).await;
                if moving.stop.is_cancelled() || moving.is_stalled() {
                    return;
                }
                activity.go_on();
            }
            None if activity.since().elapsed() >= PAGES => return,
            None => tokio::time::sleep(TICK).await,
        }
    }
}

fn http() -> http1::Builder {
    let mut builder = http1::Builder::new();
    // Also the longest pause between two requests.
    builder.timer(TokioTimer::new()).header_read_timeout(IDLE).max_buf_size(16 * 1024);
    builder
}

async fn answer_http(
    app: &Arc<App>,
    mut request: web::Request,
    own: SocketAddr,
    peer: IpAddr,
    ticket: &Mutex<Option<Ticket>>,
    activity: &Activity,
) -> Result<web::Response, Infallible> {
    if !web::is_allowed(request.headers(), &app.own(own)) {
        return Ok(web::foreign());
    }
    if request.uri().path().starts_with("/t/") {
        return Ok(app.private(request, activity).await);
    }
    if request.uri().path() == "/run" {
        return Ok(app.use_link(request, peer, activity).await);
    }
    if request.uri().path() != "/" || !request.headers().contains_key(header::UPGRADE) {
        return Ok(app.web.serve(request.method(), request.uri(), request.headers()));
    }
    let mut upgrade = Upgrade::new(());
    *upgrade.method_mut() = request.method().clone();
    *upgrade.version_mut() = request.version();
    *upgrade.headers_mut() = request.headers().clone();
    let Ok(response) = create_response(&upgrade) else {
        return Ok(web::plain(StatusCode::BAD_REQUEST, "this is not a WebSocket request"));
    };
    let Some(ticket) = ticket.lock().unwrap().take() else {
        return Ok(web::plain(StatusCode::BAD_REQUEST, "this connection is already a WebSocket"));
    };
    let (app, upgraded) = (app.clone(), hyper::upgrade::on(&mut request));
    tokio::spawn(async move {
        let Ok(Ok(stream)) = timeout(HANDSHAKE, upgraded).await else { return };
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE_BYTES))
            .max_frame_size(Some(MAX_MESSAGE_BYTES));
        let socket = Socket::from_raw_socket(TokioIo::new(stream), Role::Server, Some(config)).await;
        if let Err(e) = talk(app, socket, peer, ticket).await {
            tracing::debug!("{peer}: {}", brief(&e.to_string()));
        }
    });
    Ok(response.map(|()| Default::default()))
}

/// A WebSocket from the greeting to the end.
async fn talk(app: Arc<App>, mut socket: Socket, peer: IpAddr, ticket: Ticket) -> anyhow::Result<()> {
    let nonce: Nonce = files::random();
    let hello = ServerMessage::Hello {
        protocol: PROTOCOL_VERSION,
        server_id: app.identity.server_id(),
        server_name: app.config.name.clone(),
        fingerprint: Some(encode(&app.identity.fingerprint)),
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
        // Only the permissions have changed; it connects again and learns them.
        None if app.devices.get(&caller.device).is_some() => Ok(socket.close(None).await?),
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
        code: (method == PairMethod::Qr).then(|| handshake::comparison_code(&transcript)),
        peer: peer.to_canonical().to_string(),
    };
    let accepted = tokio::select! {
        accepted = claim.ask(ask, handshake::comparison_code(&transcript)) => accepted,
        // The device went away, or talks although it has to wait.
        _ = next_request(socket, Instant::now() + crate::pairing::WINDOW * 2) => return Err(Rejected::Gone),
    };
    let Some(sensitive) = accepted else {
        return Err(guess(ErrorCode::PairingRejected, "pairing was not accepted on the computer"));
    };
    let permissions = if sensitive { Permission::ALL.to_vec() } else { Permission::usual() };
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

async fn send<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
    message: &ServerMessage,
) -> anyhow::Result<()> {
    let text = serde_json::to_string(message)?;
    Ok(timeout(HANDSHAKE, socket.send(Message::text(text))).await??)
}

async fn session<S: AsyncRead + AsyncWrite + Unpin>(
    app: &Arc<App>,
    caller: &Caller,
    socket: &mut WebSocketStream<S>,
) -> anyhow::Result<()> {
    let ok = ServerMessage::AuthOk {
        device_id: caller.device.clone(),
        permissions: caller.permissions.iter().copied().collect(),
        addresses: app.addresses(),
        features: app.features(),
    };
    send(socket, &ok).await?;

    let (answers, mut outgoing) = mpsc::channel::<ServerMessage>(MAX_RUNNING * 2);
    let running = Arc::new(Semaphore::new(MAX_RUNNING));
    // Read ahead, because only reading shows that the device has gone.
    let mut waiting: VecDeque<(Envelope, usize)> = VecDeque::new();
    let mut waiting_bytes = 0;
    let mut tick = tokio::time::interval(TICK);
    // A late tick must not count the time this loop was busy as silence.
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // Ticks since anything arrived, and since the last message.
    let (mut silent, mut quiet) = (0, 0);
    let events = Arc::new(Latest::default());
    // Processed one by one in arrival order, so the last watch request wins.
    let (watches, mut watch_requests) = mpsc::unbounded_channel::<(
        Option<u64>,
        Vec<Topic>,
        Option<String>,
        tokio::sync::OwnedSemaphorePermit,
    )>();
    {
        let (app, caller, answers, events) = (app.clone(), caller.clone(), answers.clone(), events.clone());
        tokio::spawn(async move {
            let mut watching = JoinSet::new();
            while let Some((id, topics, remote, slot)) = watch_requests.recv().await {
                let outcome = app.observe(&caller, topics, remote, events.clone()).await;
                let outcome = outcome.map(|new| watching = new).map(|()| Reply::Empty);
                if let Some(m) = answer(id, outcome) {
                    let _ = answers.send(m).await;
                }
                drop(slot);
            }
        });
    }
    loop {
        while !waiting.is_empty()
            && let Ok(slot) = running.clone().try_acquire_owned()
            && let Some((Envelope { id, request }, size)) = waiting.pop_front()
        {
            waiting_bytes -= size;
            if let Request::Watch { topics, remote } = request {
                let _ = watches.send((id, topics, remote, slot));
                continue;
            }
            let work = app.handle(caller, id, request);
            let answers = answers.clone();
            tokio::spawn(async move {
                if let Some(m) = answer(id, work.await) {
                    let _ = answers.send(m).await;
                }
                drop(slot);
            });
        }
        tokio::select! {
            // Answers go before new requests, so they cannot pile up.
            biased;
            _ = tick.tick() => {
                silent += 1;
                quiet += 1;
                if silent > SILENCE || quiet > SILENCE_HOLDING && app.input.holds(caller.owner) {
                    // Ending the connection releases what it holds.
                    anyhow::bail!("the device went silent");
                }
                if silent % PING_EVERY == 0 {
                    timeout(HANDSHAKE, socket.send(Message::Ping(Vec::new().into()))).await??;
                }
            }
            Some(message) = outgoing.recv() => send(socket, &message).await?,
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
                quiet = 0;
                match serde_json::from_str::<Envelope>(&text) {
                    // Input has a queue of its own, which also keeps the order.
                    Ok(e) if app::is_input(&e.request) => {
                        let mut work = app.handle(caller, e.id, e.request);
                        if let Some(outcome) = (&mut work).now_or_never() {
                            if let Some(m) = answer(e.id, outcome) {
                                send(socket, &m).await?;
                            }
                            continue;
                        }
                        let answers = answers.clone();
                        tokio::spawn(async move {
                            if let Some(m) = answer(e.id, work.await) {
                                let _ = answers.send(m).await;
                            }
                        });
                    }
                    Ok(e) if waiting.len() >= MAX_WAITING || waiting_bytes + text.len() > MAX_WAITING_BYTES => {
                        let full = Failure::new(ErrorCode::RateLimited, "too many requests are waiting");
                        send(socket, &error(e.id, full)).await?;
                    }
                    Ok(e) => {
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
            // Last, so that watching never delays what the person does.
            event = events.next() => send(socket, &event).await?,
        }
    }
}

/// Success is only reported to who asked for it.
fn answer(id: Option<u64>, outcome: Result<Reply, Failure>) -> Option<ServerMessage> {
    match outcome {
        Ok(data) => id.map(|id| ServerMessage::Result { id, data }),
        Err(e) => Some(error(id, e)),
    }
}

fn error(id: Option<u64>, e: Failure) -> ServerMessage {
    ServerMessage::Error { id, code: e.code, message: e.message }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::windows::{Window, Windows};
    use remoteanything_protocol::message::Topic;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn watch_requests_keep_their_order() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = crate::files::Dirs::new(Some(dir.path())).unwrap();
        let no_input = crate::input::InputHandle::start(Box::new(|| Err("none".into())));
        let mut app = App::new(&dirs, Config::default(), no_input).unwrap();
        app.desk.pretend(Windows {
            windows: vec![Window {
                id: "1".into(),
                title: "One".into(),
                app: "one".into(),
                window_class: String::new(),
                active: true,
                minimized: false,
                maximized: false,
                fullscreen: false,
                desktops: Vec::new(),
            }],
            ..Windows::default()
        });
        let app = Arc::new(app);
        let caller = Caller {
            owner: 1,
            name: "Phone".into(),
            device: "phone".into(),
            permissions: Permission::ALL.into_iter().collect(),
            gone: Default::default(),
            secret: [0; 32],
        };

        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let mut server_ws = WebSocketStream::from_raw_socket(server_io, Role::Server, None).await;
        let mut client_ws = WebSocketStream::from_raw_socket(client_io, Role::Client, None).await;
        let app_task = app.clone();
        let task = tokio::spawn(async move { session(&app_task, &caller, &mut server_ws).await });

        let Some(Ok(Message::Text(hello))) = client_ws.next().await else { panic!("expected AuthOk") };
        assert!(matches!(
            serde_json::from_str::<ServerMessage>(&hello).unwrap(),
            ServerMessage::AuthOk { .. }
        ));

        for round in 0..20u64 {
            let id_empty = Some(round * 2 + 1);
            let id_windows = Some(round * 2 + 2);
            let send_watch = |id, topics| {
                serde_json::to_string(&Envelope { id, request: Request::Watch { topics, remote: None } })
                    .unwrap()
            };
            client_ws.feed(Message::text(send_watch(id_empty, vec![]))).await.unwrap();
            client_ws.feed(Message::text(send_watch(id_windows, vec![Topic::Windows]))).await.unwrap();
            client_ws.flush().await.unwrap();

            let mut results = 0;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            while results < 2 {
                let msg =
                    tokio::time::timeout_at(deadline, client_ws.next()).await.unwrap().unwrap().unwrap();
                let Message::Text(text) = msg else { continue };
                if matches!(
                    serde_json::from_str::<ServerMessage>(&text).unwrap(),
                    ServerMessage::Result { .. }
                ) {
                    results += 1;
                }
            }
            // Now change the desktop title and verify the active watch is [Windows], not [].
            let expected_title = format!("Round {round}");
            app.desk.pretend_next(Windows {
                windows: vec![Window {
                    id: "1".into(),
                    title: expected_title.clone(),
                    app: "one".into(),
                    window_class: String::new(),
                    active: true,
                    minimized: false,
                    maximized: false,
                    fullscreen: false,
                    desktops: Vec::new(),
                }],
                ..Windows::default()
            });
            loop {
                let msg = tokio::time::timeout(Duration::from_secs(1), client_ws.next())
                    .await
                    .unwrap_or_else(|_| panic!("round {round}: Watch([]) overwrote Watch([Windows])"))
                    .unwrap()
                    .unwrap();
                let Message::Text(text) = msg else { continue };
                if let ServerMessage::Event { data: Reply::Windows(w) } =
                    serde_json::from_str::<ServerMessage>(&text).unwrap()
                    && w.windows.iter().any(|win| win.title == expected_title)
                {
                    break;
                }
            }
        }

        drop(client_ws);
        let _ = task.await;
    }
}
