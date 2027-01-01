//! What the window shows, and what a person may do in it: the questions of
//! `ractl pair`, with the same answers when nothing is chosen.

use std::future::Future;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use remoteanything_local::Dirs;
use remoteanything_protocol::handshake::{Hash, decode};
use remoteanything_protocol::local::{Device, HostRequest, LocalReply, Status};
use remoteanything_protocol::message::{PairMethod, Permission};
use remoteanything_protocol::text::visible;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::browser::Open;
use crate::only::{Only, Wish};
use crate::server::Server;
use crate::settings::{self, Finding, Settings, Tailscale, Wanted};
use crate::setup::{self, Plan};
use crate::{agent, system, tray, words};

/// How often it looks for what another start wants, and at the pages.
const TICK: Duration = Duration::from_millis(250);
/// How often it asks the agent.
const LOOK: Duration = Duration::from_secs(2);
/// Another start of the window is quicker than that.
const LINGER: Duration = Duration::from_secs(3);
/// A browser that is just starting on a slow computer is there sooner.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct State {
    language: &'static str,
    computer: String,
    running: bool,
    /// Something is being changed in the system.
    busy: bool,
    error: Option<String>,
    need: Option<Need>,
    devices: Vec<Phone>,
    pairing: Option<Pairing>,
    setup: Option<Setup>,
    network: Option<Network>,
    /// Counts what a person did, so that the page also shows the same error again.
    turn: u64,
}

/// Why phones will not get far.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Need {
    Input,
    Network,
    Firewall,
    PublicNetwork,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Phone {
    id: String,
    name: String,
    paired_at: u64,
    permissions: Vec<Permission>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Setup {
    /// Nobody has decided yet.
    first: bool,
    #[serde(flatten)]
    plan: Plan,
}

/// The page about the network.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Network {
    settings: Settings,
    /// A port that the firewall of Windows does not let in by itself.
    unopened: Option<u16>,
    plan: Option<Plan>,
    tailscale: Tailscale,
    /// Where the agent listens now, without this computer itself.
    listening: Vec<String>,
    findings: Option<Vec<Finding>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum Pairing {
    Code { code: Code, trusted: bool, fingerprint: String },
    Ask { device: String, name: String, number: String, peer: String, offer: bool },
    Expired,
    Paired { name: String },
}

/// The dark squares as an outline for SVG.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Code {
    size: usize,
    path: String,
}

impl Code {
    fn new(text: &str) -> Result<Code> {
        let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)?;
        let (size, colors) = (code.width(), code.to_colors());
        let mut path = String::new();
        for (i, _) in colors.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
            path += &format!("M{} {}h1v1h-1z", i % size, i / size);
        }
        Ok(Code { size, path })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Pair,
    Cancel,
    Decide(Decision),
    Remove { device: String },
    Permit { device: String, permission: Permission, allowed: bool },
    Start,
    OpenSetup,
    #[cfg(windows)]
    OpenHomeSettings,
    Setup { networks: Vec<String> },
    OpenNetwork,
    SaveNetwork(Wanted),
    Check,
}

/// `number` is the one that was on the screen, so that an answer never counts
/// for a question that came in between.
#[derive(Debug, Deserialize)]
struct Decision {
    device: String,
    number: String,
    accept: bool,
    #[serde(default)]
    sensitive: bool,
    /// The ready-made remotes, if nobody has decided about them.
    #[serde(default)]
    remotes: bool,
}

struct Turn {
    task: JoinHandle<()>,
    decisions: mpsc::Sender<Decision>,
}

struct Window {
    dirs: Dirs,
    root: Option<PathBuf>,
    state: watch::Sender<State>,
    lines: watch::Sender<String>,
    pairing: Mutex<Option<Turn>>,
    /// What the agent told when the plan was made, so that it is made again only
    /// after a change.
    planned: tokio::sync::Mutex<Option<(Option<Status>, Option<Plan>)>>,
}

impl crate::server::Window for Window {
    fn state(&self) -> watch::Receiver<String> {
        self.lines.subscribe()
    }

    fn chosen(self: &Arc<Self>, action: &[u8]) -> bool {
        let Ok(action) = serde_json::from_slice(action) else { return false };
        self.act(action);
        true
    }
}

impl Window {
    fn change(&self, change: impl FnOnce(&mut State)) {
        self.state.send_if_modified(|state| {
            let before = state.clone();
            change(state);
            let changed = *state != before;
            if changed {
                self.lines.send_replace(serde_json::to_string(state).expect("a state is plain data"));
            }
            changed
        });
    }

    fn show(&self, pairing: Option<Pairing>) {
        self.change(|s| s.pairing = pairing);
    }

    fn act(self: &Arc<Self>, action: Action) {
        // A question that is being answered keeps its error-free page.
        self.change(|s| (s.error, s.turn) = (None, s.turn + 1));
        let window = self.clone();
        match action {
            Action::Pair => self.pair(),
            Action::Cancel => {
                self.stop_pairing();
                self.change(|s| (s.pairing, s.setup) = (None, s.setup.take().filter(|setup| setup.first)));
                self.change(|s| s.network = None);
            }
            Action::Decide(decision) => {
                if let Some(turn) = &*self.pairing.lock().unwrap() {
                    let _ = turn.decisions.try_send(decision);
                }
            }
            Action::Remove { device } => self.run(async move {
                agent::ask(&window.dirs, HostRequest::Revoke { device_id: device }).await?;
                window.look().await;
                Ok(())
            }),
            Action::Permit { device, permission, allowed } => self.run(async move {
                let permissions = vec![permission];
                let permit = HostRequest::Permit { device_id: device, permissions, allowed };
                agent::ask(&window.dirs, permit).await?;
                window.look().await;
                Ok(())
            }),
            Action::OpenNetwork => self.run(async move { window.network().await }),
            Action::SaveNetwork(wanted) => self.busy(async move { window.save(wanted).await }),
            Action::Check => self.busy(async move { window.network().await }),
            Action::Start => self.busy(async move {
                window.start().await?;
                window.look().await;
                window.refresh().await
            }),
            #[cfg(windows)]
            Action::OpenHomeSettings => {
                if self.state.borrow().need == Some(Need::PublicNetwork) {
                    self.run(async { system::open_network_settings() });
                }
            }
            Action::OpenSetup => self.run(async move {
                *window.planned.lock().await = None;
                window.look().await;
                let plan = window.planned.lock().await.as_ref().and_then(|(_, plan)| plan.clone());
                window.change(|s| s.setup = plan.map(|plan| Setup { first: false, plan }));
                Ok(())
            }),
            Action::Setup { networks } => self.busy(async move {
                let arguments: Vec<String> =
                    networks.into_iter().flat_map(|n| ["--home".into(), n]).collect();
                setup::apply(&arguments).await?;
                if agent::status(&window.dirs).await.is_none() {
                    window.start().await?;
                }
                // The agent sees new networks within five seconds.
                for _ in 0..24 {
                    if agent::status(&window.dirs).await.is_some_and(|s| is_reachable(&s)) {
                        break;
                    }
                    tokio::time::sleep(TICK).await;
                }
                *window.planned.lock().await = None;
                window.change(|s| s.setup = None);
                window.look().await;
                window.greet();
                window.refresh().await
            }),
        }
    }

    /// The page about the network, if it is open.
    async fn refresh(&self) -> Result<()> {
        if self.state.borrow().network.is_some() { self.network().await } else { Ok(()) }
    }

    /// Shows the page at once and what the check finds as soon as it is known.
    async fn network(&self) -> Result<()> {
        let settings = settings::load(&self.dirs.config)?;
        let (plan, tailscale) = tokio::join!(setup::plan(), settings::tailscale());
        let listening = agent::status(&self.dirs).await.map(|s| reachable(&s)).unwrap_or_default();
        let unopened = settings::unopened(cfg!(windows), settings.port);
        self.change(|s| {
            let findings = s.network.take().and_then(|n| n.findings);
            s.network = Some(Network { settings, unopened, plan, tailscale, listening, findings });
        });
        let findings = settings::doctor(self.root.as_deref()).await?;
        self.change(|s| {
            if let Some(network) = &mut s.network {
                network.findings = Some(findings);
            }
        });
        Ok(())
    }

    /// The system before the agent, because a person may refuse that; then nothing
    /// is changed. The settings are written before both and only put in place
    /// afterwards, so that the firewall never has another port than the agent.
    async fn save(&self, wanted: Wanted) -> Result<()> {
        settings::check(&wanted)?;
        let now = settings::load(&self.dirs.config)?;
        let ready = settings::prepare(&self.dirs.config, &wanted)?;
        let mut before = None;
        if let Some(plan) = setup::plan().await {
            let same = wanted.home.is_empty() && wanted.forget.is_empty();
            if !same || wanted.port != now.port || wanted.tailscale != plan.allowed {
                setup::apply(&arguments(wanted.port, wanted.tailscale, &wanted.home, &wanted.forget)).await?;
                before = Some(arguments(now.port, plan.allowed, &wanted.forget, &wanted.home));
            }
        }
        if let Some(ready) = ready {
            if let Err(e) = ready.save() {
                if let Some(before) = before {
                    setup::apply(&before)
                        .await
                        .with_context(|| format!("{e:#}, and the firewall is changed already"))?;
                }
                return Err(e);
            }
            if agent::status(&self.dirs).await.is_some() {
                // It reads the file only when it starts.
                agent::quit(&self.dirs).await?;
                self.start().await?;
            }
        }
        // It sees new networks within five seconds.
        tokio::time::sleep(Duration::from_secs(5)).await;
        *self.planned.lock().await = None;
        self.look().await;
        self.network().await
    }

    /// Does something and shows what went wrong.
    fn run(self: &Arc<Self>, work: impl Future<Output = Result<()>> + Send + 'static) {
        let window = self.clone();
        tokio::spawn(async move {
            if let Err(e) = work.await {
                window.change(|s| s.error = Some(visible(&format!("{e:#}"), false)));
            }
        });
    }

    /// The same for changes in the system, one at a time.
    fn busy(self: &Arc<Self>, work: impl Future<Output = Result<()>> + Send + 'static) {
        if self.state.borrow().busy {
            return;
        }
        self.change(|s| s.busy = true);
        let window = self.clone();
        self.run(async move {
            let result = work.await;
            window.change(|s| s.busy = false);
            result
        });
    }

    async fn start(&self) -> Result<()> {
        system::start().await?;
        for _ in 0..40 {
            if agent::status(&self.dirs).await.is_some() {
                return Ok(());
            }
            tokio::time::sleep(TICK).await;
        }
        bail!("the agent does not answer")
    }

    /// Asks the agent about everything outside of pairing.
    async fn look(&self) {
        let status = agent::status(&self.dirs).await;
        let devices = match agent::ask(&self.dirs, HostRequest::Devices).await {
            Ok(LocalReply::Devices(devices)) => devices.iter().map(phone).collect(),
            _ => vec![],
        };
        let plan = {
            let mut planned = self.planned.lock().await;
            // How many devices are connected says nothing about the system.
            let seen = status.clone().map(|s| Status { connected_devices: 0, ..s });
            match &*planned {
                Some((before, plan)) if *before == seen => plan.clone(),
                _ => {
                    let plan = setup::plan().await;
                    *planned = Some((seen, plan.clone()));
                    plan
                }
            }
        };
        let undecided = plan.is_some() && !self.dirs.config.join("home-networks").exists();
        let troubled = status.as_ref().is_none_or(|s| s.local_problem.is_some() || s.input_problem.is_some());
        let need = status.as_ref().and_then(|s| need(s, plan.as_ref()));
        self.change(|s| {
            s.running = status.is_some();
            if let Some(status) = &status {
                s.computer = visible(&status.server_name, false);
            }
            s.devices = devices;
            s.need = need;
            // Not while a person is choosing there.
            if undecided && troubled && s.setup.is_none() && !s.busy {
                s.setup = plan.map(|plan| Setup { first: true, plan });
            }
        });
    }

    /// The code comes by itself when there is no phone yet and one could connect.
    fn greet(self: &Arc<Self>) {
        let state = self.state.borrow().clone();
        let ready = state.running
            && state.setup.is_none()
            && !matches!(state.need, Some(Need::Network | Need::PublicNetwork));
        if ready && state.devices.is_empty() && state.pairing.is_none() {
            self.pair();
        }
    }

    fn stop_pairing(&self) {
        // Its connection ends with it, and the agent takes the code back then.
        if let Some(turn) = self.pairing.lock().unwrap().take() {
            turn.task.abort();
        }
    }

    fn pair(self: &Arc<Self>) {
        if self.state.borrow().need == Some(Need::PublicNetwork) {
            return;
        }
        self.stop_pairing();
        let (decisions, answers) = mpsc::channel(1);
        let window = self.clone();
        let task = tokio::spawn(async move {
            if let Err(e) = window.serve_pairing(answers).await {
                let error = Some(visible(&format!("{e:#}"), false));
                window.change(|s| (s.pairing, s.error) = (None, error));
            }
            window.look().await;
        });
        *self.pairing.lock().unwrap() = Some(Turn { task, decisions });
    }

    async fn serve_pairing(&self, mut answers: mpsc::Receiver<Decision>) -> Result<()> {
        let mut agent = agent::connect(&self.dirs).await?;
        let offer =
            matches!(agent.call(&HostRequest::Catalogue).await?, LocalReply::Catalogue { allowed: None, .. });
        let open = HostRequest::PairOpen { method: PairMethod::Qr, address: None };
        let LocalReply::PairingOpen { uri: Some(uri), trusted, fingerprint, .. } = agent.call(&open).await?
        else {
            bail!("unexpected answer from the agent");
        };
        let fingerprint: Hash = decode(&fingerprint).map_err(anyhow::Error::msg)?;
        let fingerprint = fingerprint.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
        let code = Pairing::Code { code: Code::new(&uri)?, trusted, fingerprint };
        self.show(Some(code.clone()));
        loop {
            let ask = {
                let mut wait = pin!(agent.call(&HostRequest::PairWait));
                match tokio::time::timeout(TICK, &mut wait).await {
                    Ok(reply) => reply?,
                    // Nobody asks now, or not any more.
                    Err(_) => {
                        self.show(Some(code.clone()));
                        wait.await?
                    }
                }
            };
            let LocalReply::PairingAsk(ask) = ask else {
                self.show(Some(Pairing::Expired));
                return Ok(());
            };
            let Some(number) = ask.code else { bail!("the agent does not tell the number") };
            let name = visible(&ask.device_name, false);
            self.show(Some(Pairing::Ask {
                device: ask.device_id.clone(),
                name: name.clone(),
                number: number.clone(),
                peer: ask.peer,
                offer,
            }));
            // Looks again soon whether it is still asking.
            let Ok(answer) = tokio::time::timeout(Duration::from_secs(1), answers.recv()).await else {
                continue;
            };
            let Some(answer) = answer.filter(|a| a.device == ask.device_id && a.number == number) else {
                // For another question: it is asked again.
                self.change(|s| s.turn += 1);
                continue;
            };
            let accept = answer.accept;
            if accept && offer {
                // First, so that the phone has them at once.
                agent.call(&HostRequest::CatalogueAllow { allowed: answer.remotes }).await?;
            }
            let decide = HostRequest::PairDecide {
                device_id: ask.device_id,
                accept,
                code: String::new(),
                sensitive: accept && answer.sensitive,
            };
            agent.call(&decide).await?;
            self.show(accept.then_some(Pairing::Paired { name }));
            return Ok(());
        }
    }

    /// Must not end now, although no page is open.
    fn is_needed(&self) -> bool {
        let state = self.state.borrow();
        state.busy || matches!(state.pairing, Some(Pairing::Code { .. } | Pairing::Ask { .. }))
    }

    fn asking(&self) -> Option<(String, String)> {
        match &self.state.borrow().pairing {
            Some(Pairing::Ask { name, number, .. }) => Some((name.clone(), number.clone())),
            _ => None,
        }
    }
}

/// For `remoteanything-setup`.
fn arguments(port: u16, tailscale: bool, home: &[String], forget: &[String]) -> Vec<String> {
    let mut all = vec!["--port".into(), port.to_string()];
    all.push(if tailscale { "--tailscale" } else { "--no-tailscale" }.into());
    all.extend(home.iter().flat_map(|n| ["--home".into(), n.clone()]));
    all.extend(forget.iter().flat_map(|n| ["--forget".into(), n.clone()]));
    all
}

fn phone(device: &Device) -> Phone {
    Phone {
        id: device.id.clone(),
        name: visible(&device.name, false),
        paired_at: device.paired_at,
        permissions: device.permissions.clone(),
    }
}

/// Addresses that lead here from other devices.
fn reachable(status: &Status) -> Vec<String> {
    let elsewhere =
        |a: &&String| a.parse::<std::net::SocketAddr>().is_ok_and(|a| !a.ip().to_canonical().is_loopback());
    status.listening.iter().filter(elsewhere).cloned().collect()
}

fn is_reachable(status: &Status) -> bool {
    !reachable(status).is_empty()
}

fn need(status: &Status, plan: Option<&Plan>) -> Option<Need> {
    if status.input_problem.is_some() {
        Some(Need::Input)
    } else if !is_reachable(status) {
        // This is the Windows agent's reason when only the local computer can connect.
        if cfg!(windows) && status.local_problem.as_deref() == Some("Windows treats this network as public") {
            Some(Need::PublicNetwork)
        } else {
            Some(Need::Network)
        }
    } else if plan.is_some_and(Plan::is_shut) {
        Some(Need::Firewall)
    } else {
        None
    }
}

/// Runs until the last page is closed and no code is valid any more.
pub async fn run(dirs: Dirs, root: Option<PathBuf>, pair: bool, open: Open) -> Result<()> {
    let wish = if pair { Wish::Pair } else { Wish::Show };
    let Some(only) = Only::claim(&dirs, "window", wish)? else { return Ok(()) };
    let window = Arc::new(Window {
        dirs,
        root,
        state: watch::Sender::default(),
        lines: watch::Sender::default(),
        pairing: Mutex::default(),
        planned: tokio::sync::Mutex::default(),
    });
    window.change(|s| s.language = words::language());
    window.look().await;
    if pair && window.state.borrow().running && window.state.borrow().setup.is_none() {
        window.pair();
    } else {
        window.greet();
    }
    let server = Server::start(window.clone()).await?;
    open(&server.invite())?;

    let (mut invited, mut let_in) = (Instant::now(), 0);
    let (mut looked, mut open_until) = (Instant::now(), Instant::now());
    let mut told = None;
    let (clicked, mut clicks) = mpsc::unbounded_channel();
    loop {
        let click = tokio::time::timeout(TICK, clicks.recv()).await.is_ok();
        let wish = only.wish();
        if wish == Some(Wish::Quit) {
            break;
        }
        if click || wish.is_some() {
            open(&server.invite())?;
            (invited, let_in) = (Instant::now(), server.let_in());
            if wish == Some(Wish::Pair) && window.asking().is_none() {
                window.act(Action::Pair);
            }
        }
        if looked.elapsed() >= LOOK {
            window.look().await;
            looked = Instant::now();
        }
        if server.pages() > 0 {
            open_until = Instant::now();
            told = None;
            continue;
        }
        let arriving = server.let_in() == let_in && invited.elapsed() < PATIENCE;
        if arriving || open_until.elapsed() < LINGER {
            continue;
        }
        match window.asking() {
            // Once for each phone that asks.
            Some(ask) if told.as_ref() != Some(&ask) => {
                let clicked = clicked.clone();
                let click = move || {
                    let _ = clicked.send(());
                };
                if tray::notify(&ask.0, click).await.is_err() {
                    open(&server.invite())?;
                    (invited, let_in) = (Instant::now(), server.let_in());
                }
                told = Some(ask);
            }
            _ if !window.is_needed() => break,
            _ => {}
        }
    }
    window.stop_pairing();
    Ok(())
}

#[cfg(test)]
mod tests {
    use remoteanything_protocol::computer::SENSITIVE;

    use super::*;

    #[test]
    fn answers_are_read_strictly_and_sensitive_is_no_by_default() {
        let read = |text: &str| serde_json::from_str::<Action>(text);
        let text = r#"{"do":"decide","device":"d","number":"123456","accept":true}"#;
        let Action::Decide(decision) = read(text).unwrap() else { panic!() };
        assert!(decision.accept && !decision.sensitive && !decision.remotes);
        assert!(read(r#"{"do":"decide","device":"d","accept":true}"#).is_err(), "without the number");
        assert!(read(r#"{"do":"approve"}"#).is_err());
        assert!(read(r#"{"do":"permit","device":"d","permission":"files","allowed":true}"#).is_ok());
        assert!(read(r#"{"do":"permit","device":"d","permission":"everything","allowed":true}"#).is_err());
        assert!(read(r#"{"do":"permit","device":"d","permission":"files"}"#).is_err());
    }

    /// A new one needs a name in both languages. What the protocol calls sensitive is
    /// among the sensitive ones here too, and each of those says what it gives.
    #[test]
    fn the_page_has_a_switch_for_every_permission() {
        fn names(text: &str) -> Vec<(&str, &str)> {
            text.lines().filter_map(|line| line.strip_prefix("      ")?.split_once(": [")).collect()
        }
        let page = include_str!("../page/page.js");
        let mut all = Permission::ALL.map(Permission::name);
        all.sort();
        let languages: Vec<&str> = page.split("    permissions: {\n").skip(1).collect();
        assert_eq!(languages.len(), 2);
        for language in languages {
            let end = language.find("    allowOne:").expect("what follows the two lists");
            let (usual, sensitive) = language[..end].split_once("sensitiveOnes: {").expect("two lists");
            let (usual, sensitive) = (names(usual), names(sensitive));
            assert!(sensitive.iter().all(|(_, words)| words.contains("\", \"")), "{sensitive:?}");
            for permission in SENSITIVE {
                assert!(sensitive.iter().any(|(name, _)| *name == permission.name()), "{permission:?}");
            }
            let mut known: Vec<&str> = usual.iter().chain(&sensitive).map(|(name, _)| *name).collect();
            known.sort();
            assert_eq!(known, all);
        }
    }

    #[test]
    fn the_code_is_drawn_square_by_square() {
        let code = Code::new("https://192.168.1.2:9797/#x").unwrap();
        assert!(code.path.starts_with("M0 0h1v1h-1zM1 0h1v1h-1z"), "the corner is dark");
        assert!(!code.path.contains(&format!("M{} ", code.size)));
    }

    fn status(listening: &[&str], input: Option<&str>) -> Status {
        Status {
            version: String::new(),
            server_name: String::new(),
            server_id: String::new(),
            fingerprint: String::new(),
            listening: listening.iter().map(|s| s.to_string()).collect(),
            closed: vec![],
            connected_devices: 0,
            input_problem: input.map(String::from),
            discovery_problem: None,
            certificate_problem: None,
            local_problem: None,
        }
    }

    #[test]
    fn says_what_is_missing() {
        let loopback = ["127.0.0.1:9797", "[::1]:9797"];
        assert_eq!(need(&status(&loopback, Some("x")), None), Some(Need::Input));
        assert_eq!(need(&status(&loopback, None), None), Some(Need::Network));
        let public = Status {
            local_problem: Some("Windows treats this network as public".into()),
            ..status(&loopback, None)
        };
        let expected = if cfg!(windows) { Need::PublicNetwork } else { Need::Network };
        assert_eq!(need(&public, None), Some(expected));
        assert_eq!(need(&status(&["127.0.0.1:9797", "192.168.1.2:9797"], None), None), None);
    }
}
