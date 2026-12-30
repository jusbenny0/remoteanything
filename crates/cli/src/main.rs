mod lights;

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use ed25519_dalek::SigningKey;
use remoteanything_client::doctor::{self, Level};
use remoteanything_client::text::{log_line, preview, visible};
use remoteanything_client::{Client, Refused, host::Local};
use remoteanything_daemon::config::Config;
use remoteanything_daemon::files::{self, Dirs};
use remoteanything_protocol::handshake::{Hash, PairingUri, decode, encode};
use remoteanything_protocol::local::{Device, HostRequest, LocalReply};
use remoteanything_protocol::message::{
    Button, MediaCommand, PairMethod, Permission, PowerAction, Press, Reply, Request, VolumeChange,
};
use remoteanything_protocol::remote::{CatalogueEntry, RemoteSummary};
use remoteanything_protocol::{DEFAULT_PORT, SERVICE_TYPE};
use serde::{Deserialize, Serialize};

/// Manages RemoteAnything on this computer.
#[derive(Parser)]
#[command(name = "ractl", version)]
struct Cli {
    /// Directory given to `remoteanythingd --root`.
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show a QR code and pair a phone.
    Pair {
        /// Pair a device that cannot scan, by typing the code it shows.
        #[arg(long)]
        pin: bool,
        /// Open this address or name instead of the first one in the home network.
        #[arg(long, value_name = "HOST")]
        address: Option<String>,
    },
    /// Find out why something does not work.
    Doctor {
        /// Check from this device whether HOST:PORT can be reached.
        #[arg(long, value_name = "HOST:PORT")]
        connect: Option<String>,
        /// For programs.
        #[arg(long)]
        json: bool,
    },
    /// List paired devices.
    Devices,
    /// Allow a device more, for example `files`, `clipboard` or `screen`.
    Allow {
        device: String,
        #[arg(required = true)]
        permissions: Vec<Permission>,
    },
    /// Take permissions away from a device.
    Deny {
        device: String,
        #[arg(required = true)]
        permissions: Vec<Permission>,
    },
    /// Remove a paired device and end its connections.
    Revoke { device: String },
    /// List remotes and whether they are approved.
    Remotes,
    /// Print the definition of a remote.
    Show { remote: String },
    /// Install remote files; each has to be confirmed.
    Import { files: Vec<PathBuf> },
    /// Review a remote and allow it to run.
    Approve { remote: String },
    /// Withdraw the approval of a remote.
    Disable { remote: String },
    /// List the remotes that come with this program, or let phones use them.
    Catalogue {
        #[arg(value_enum)]
        turn: Option<Turn>,
    },
    /// List the lights that phones may control, or add and remove them.
    Lights {
        #[command(subcommand)]
        command: Option<lights::LightCommands>,
    },
    /// Show who ran what.
    Log {
        #[arg(short = 'n', default_value_t = 20)]
        limit: usize,
    },
    /// Act as a phone, for testing.
    Client(ClientArgs),
}

#[derive(Args)]
struct ClientArgs {
    /// Where the test client keeps its key and paired computers.
    #[arg(long, global = true)]
    state: Option<PathBuf>,
    #[command(subcommand)]
    command: ClientCommands,
}

#[derive(Subcommand)]
#[command(rename_all = "kebab-case")]
enum ClientCommands {
    /// Find computers on the local network.
    Discover,
    /// Pair with the link from a QR code, or with HOST[:PORT] by comparing a code.
    Pair {
        target: String,
        #[arg(long, default_value = "ractl")]
        name: String,
    },
    #[command(allow_negative_numbers = true)]
    Move {
        dx: f64,
        dy: f64,
    },
    Click {
        #[arg(value_parser = json::<Button>, default_value = "left")]
        button: Button,
    },
    #[command(allow_negative_numbers = true)]
    Scroll {
        dy: f64,
    },
    /// Press a combination such as ctrl+l.
    Keys {
        keys: String,
    },
    Type {
        text: String,
    },
    Players,
    Media {
        #[arg(value_parser = json::<MediaCommand>)]
        command: MediaCommand,
        #[arg(long)]
        player: Option<String>,
    },
    /// Show the volume, or set it: `0.3`, `+0.05`, `-0.05`.
    #[command(allow_negative_numbers = true)]
    Volume {
        change: Option<String>,
    },
    Power {
        #[arg(value_parser = json::<PowerAction>)]
        action: PowerAction,
        #[arg(value_enum, long, default_value_t = Really::No)]
        really: Really,
    },
    /// Show the versions of the agent, or install the newest one.
    Update {
        #[arg(long)]
        install: bool,
    },
    Remotes,
    Run {
        remote: String,
        control: String,
    },
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Turn {
    On,
    Off,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Really {
    Yes,
    No,
}

/// Accepts the names used on the wire.
fn json<T: serde::de::DeserializeOwned>(s: &str) -> Result<T, String> {
    serde_json::from_value(s.into()).map_err(|e| e.to_string())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run(Cli::parse()).await {
        eprintln!("ractl: {}", visible(&format!("{e:#}"), true));
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<()> {
    let dirs = Dirs::new(cli.root.as_deref())?;
    let command = match cli.command {
        Commands::Client(args) => return client(args).await,
        Commands::Doctor { connect, json } => return check(&dirs, connect, json).await,
        other => other,
    };
    let mut agent = Local::connect(&dirs.host_socket()).await?;
    match command {
        Commands::Pair { pin, address } => {
            // First, so that the phone has them at once and its time is not spent on this.
            if std::io::stdin().is_terminal() {
                offer(&mut agent, false).await?;
            }
            pair(&mut agent, pin, address).await?
        }
        Commands::Devices => {
            if let LocalReply::Devices(devices) = agent.call(&HostRequest::Devices).await? {
                devices.iter().for_each(print_device);
            }
        }
        Commands::Allow { device, permissions } => permit(&mut agent, device, permissions, true).await?,
        Commands::Deny { device, permissions } => permit(&mut agent, device, permissions, false).await?,
        Commands::Revoke { device } => {
            agent.call(&HostRequest::Revoke { device_id: device }).await?;
            println!("removed");
        }
        Commands::Remotes => {
            if let LocalReply::Remotes(remotes) = agent.call(&HostRequest::Remotes).await? {
                let authors = match agent.call(&HostRequest::RemoteAuthors).await? {
                    LocalReply::RemoteAuthors(authors) => authors,
                    _ => bail!("unexpected answer from the agent"),
                };
                print_remotes(&remotes, &authors);
            }
            if let LocalReply::Catalogue { replaced, .. } = agent.call(&HostRequest::Catalogue).await?
                && !replaced.is_empty()
            {
                println!(
                    "\nThese files are used instead of the remotes that come with the program, so its newer\n\
                     versions do not show. Unless you made or changed them, put them aside:"
                );
                for path in &replaced {
                    let path = visible(path, false).replace('\'', r"'\''");
                    println!("  mv -i '{path}' '{path}.bak'");
                }
            }
        }
        Commands::Show { remote } => {
            if let LocalReply::Remote { toml, .. } = agent.call(&HostRequest::RemoteShow { remote }).await? {
                // Unchanged only for a file or another program.
                let terminal = std::io::stdout().is_terminal();
                print!("{}", if terminal { visible(&toml, true) } else { toml });
            }
        }
        Commands::Import { files } => {
            for file in files {
                let toml = std::fs::read_to_string(&file)
                    .with_context(|| format!("cannot read {}", file.display()))?;
                let reply = agent.call(&HostRequest::RemoteImport { toml }).await?;
                review(&mut agent, reply).await?;
            }
        }
        Commands::Approve { remote } => {
            let reply = agent.call(&HostRequest::RemoteShow { remote }).await?;
            review(&mut agent, reply).await?;
        }
        Commands::Disable { remote } => {
            agent.call(&HostRequest::RemoteDisable { remote }).await?;
            println!("disabled");
        }
        Commands::Catalogue { turn: None } => print_catalogue(&mut agent).await?,
        Commands::Catalogue { turn: Some(Turn::On) } => offer(&mut agent, true).await?,
        Commands::Catalogue { turn: Some(Turn::Off) } => {
            agent.call(&HostRequest::CatalogueAllow { allowed: false }).await?;
            println!("phones see only remotes that you approved one by one");
        }
        Commands::Lights { command } => lights::run(&mut agent, command).await?,
        Commands::Log { limit } => {
            if let LocalReply::Log(entries) = agent.call(&HostRequest::Log { limit }).await? {
                let now = files::unix_time();
                for e in entries {
                    println!("{}", log_line(&e, now));
                }
            }
        }
        Commands::Client(_) | Commands::Doctor { .. } => unreachable!("handled above"),
    }
    Ok(())
}

fn confirm(text: &str) -> Result<bool> {
    let answer = question(&format!("{text} [y/N]"))?;
    Ok(matches!(answer.as_str(), "y" | "Y" | "yes" | "a" | "ano"))
}

/// A question only a person can answer; scripts have no terminal.
fn question(text: &str) -> Result<String> {
    if !std::io::stdin().is_terminal() {
        bail!("this has to be confirmed by a person in a terminal");
    }
    print!("{text} ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer)? == 0 {
        bail!("no answer");
    }
    Ok(answer.trim().to_string())
}

async fn catalogue(agent: &mut Local) -> Result<(Option<bool>, Vec<CatalogueEntry>)> {
    match agent.call(&HostRequest::Catalogue).await? {
        LocalReply::Catalogue { allowed, remotes, .. } => Ok((allowed, remotes)),
        _ => bail!("unexpected answer from the agent"),
    }
}

/// Asks whether phones may use the remotes that come with the program, once or `again`.
async fn offer(agent: &mut Local, again: bool) -> Result<()> {
    let (allowed, remotes) = catalogue(agent).await?;
    if allowed.is_some() && !again {
        return Ok(());
    }
    let on: Vec<&str> = remotes.iter().filter(|r| r.on).map(|r| r.name.as_str()).collect();
    println!(
        "Ready-made remotes for this computer:\n  {}\n\
         More appear when you install their programs. Phones that may edit remotes can turn each of\n\
         the {} on and off. Assistants on this computer can use those that are on.",
        on.join(", "),
        remotes.len()
    );
    let answer = question("Put them on your phones? [Y/n]")?;
    let allowed = matches!(answer.to_lowercase().as_str(), "" | "y" | "yes" | "a" | "ano");
    agent.call(&HostRequest::CatalogueAllow { allowed }).await?;
    let (now, change) = if allowed { ("on", "off") } else { ("off", "on") };
    println!("They are {now}. To change that: ractl catalogue {change}\n");
    Ok(())
}

async fn print_catalogue(agent: &mut Local) -> Result<()> {
    let (allowed, remotes) = catalogue(agent).await?;
    if allowed != Some(true) {
        println!("Phones do not get these. To change that: ractl catalogue on\n");
    }
    for r in remotes {
        let on = if r.on && allowed == Some(true) { "on " } else { "off" };
        let missing: Vec<&str> = r.missing_programs.iter().map(String::as_str).collect();
        let missing =
            if missing.is_empty() { String::new() } else { format!("  (missing: {})", missing.join(", ")) };
        println!("{on}  {}  {}{missing}", r.id, r.name);
    }
    Ok(())
}

async fn pair(agent: &mut Local, by_code: bool, address: Option<String>) -> Result<()> {
    let method = if by_code { PairMethod::Pin } else { PairMethod::Qr };
    let reply = agent.call(&HostRequest::PairOpen { method, address }).await?;
    let LocalReply::PairingOpen { uri, address, trusted, others, fingerprint, seconds } = reply else {
        bail!("unexpected answer from the agent");
    };
    if !others.is_empty() {
        println!("Other addresses, chosen with --address: {}\n", others.join(" "));
    }
    if trusted {
        println!(
            "This is the Tailscale name, so the device needs Tailscale turned on. The browser must not\n\
             warn; if it does, do not continue.\n"
        );
    } else {
        let fingerprint: Hash = decode(&fingerprint).map_err(anyhow::Error::msg)?;
        println!(
            "The browser warns once, because this computer made its certificate itself. Continue only if\n\
         the details of the certificate show this SHA-256 fingerprint:\n{}\n",
            readable(&fingerprint)
        );
    }
    // The code comes last, or the text would push it out of a small window.
    if let Some(uri) = uri {
        println!("{uri}\n");
        for line in picture(&uri)? {
            println!("{line}");
        }
        // No new line, so that the code and this fit 24 lines.
        print!("Scan it within {seconds} s. Is the top cut off? Make the letters smaller: Ctrl and -");
        std::io::stdout().flush()?;
    } else {
        println!("Open https://{address} on the device within {seconds} seconds.");
    }
    let LocalReply::PairingAsk(ask) = agent.call(&HostRequest::PairWait).await? else {
        println!();
        bail!("no device paired in time, run `ractl pair` again");
    };
    println!("\n\"{}\" from {} wants to control this computer.", visible(&ask.device_name, false), ask.peer);
    if let Some(code) = &ask.code {
        println!("It shows the number {} {}. If yours shows another one, refuse.", &code[..3], &code[3..]);
    }
    println!(
        "It will act as you: move the mouse, type, start programs and use approved remotes. Whoever can\n\
         type can open anything, so allow only devices of people who may sit at this computer."
    );
    let (accept, code) = match ask.method {
        PairMethod::Qr => (confirm("Allow?")?, String::new()),
        PairMethod::Pin => {
            let typed = question("Type the six digits shown on the device, or nothing to refuse:")?;
            let code: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
            if !code.is_empty() {
                let device_id = ask.device_id.clone();
                agent.call(&HostRequest::PairCheck { device_id, code: code.clone() }).await?;
            }
            (!code.is_empty(), code)
        }
    };
    let sensitive = accept
        && confirm(
            "Also show it your files, the clipboard and the screen directly, and let it control your lights?",
        )?;
    agent.call(&HostRequest::PairDecide { device_id: ask.device_id, accept, code, sensitive }).await?;
    println!("{}", if accept { "paired" } else { "refused" });
    Ok(())
}

/// The QR code in half blocks, two rows of it in one line, black on white in
/// every terminal theme. The standard wants a margin of four, but two are enough
/// for phones and let the code fit a window of 24 lines.
fn picture(text: &str) -> Result<Vec<String>> {
    const MARGIN: usize = 2;
    const FITS: usize = 23 * 2 - 2 * MARGIN;
    let encode = |text: &str| qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L);
    let mut code = encode(text)?;
    if let Some((host, rest)) = text.strip_prefix("https://").and_then(|t| t.split_once('/'))
        && code.width() > FITS
    {
        // Capital letters take less room in the code, and in a host they mean the same.
        code = encode(&format!("https://{}/{rest}", host.to_uppercase()))?;
    }
    let (size, colors) = (code.width(), code.to_colors());
    let dark = |x: usize, y: usize| {
        let inside = (MARGIN..size + MARGIN).contains(&x) && (MARGIN..size + MARGIN).contains(&y);
        inside && colors[(y - MARGIN) * size + x - MARGIN] == qrcode::Color::Dark
    };
    let side = size + 2 * MARGIN;
    let line = |y| {
        let blocks = (0..side).map(|x| match (dark(x, y), dark(x, y + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        });
        format!("\x1b[107;30m{}\x1b[0m", blocks.collect::<String>())
    };
    Ok((0..side).step_by(2).map(line).collect())
}

/// As browsers show it.
fn readable(fingerprint: &Hash) -> String {
    fingerprint.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

async fn permit(
    agent: &mut Local,
    device_id: String,
    permissions: Vec<Permission>,
    allowed: bool,
) -> Result<()> {
    let id = device_id.clone();
    let reply = agent.call(&HostRequest::Permit { device_id, permissions, allowed }).await?;
    if let LocalReply::Devices(devices) = reply {
        devices.iter().filter(|d| d.id == id).for_each(print_device);
    }
    Ok(())
}

fn print_device(d: &Device) {
    let permissions: Vec<&str> = d.permissions.iter().map(|p| p.name()).collect();
    println!("{}  {}  ({})", d.id, visible(&d.name, false), permissions.join(", "));
}

/// What it means that a person did not approve a remote.
fn refused(id: &str, unreviewed: bool) -> String {
    if unreviewed {
        format!("not approved, but it still works on phones; `ractl disable {id}` turns it off")
    } else {
        "not approved".into()
    }
}

async fn review(agent: &mut Local, reply: LocalReply) -> Result<()> {
    let LocalReply::Remote { toml, hash, approved, unreviewed, watched } = reply else {
        bail!("unexpected answer from the agent");
    };
    let remote = remoteanything_protocol::remote::Remote::from_toml(&toml).map_err(|e| anyhow!(e))?;
    if approved {
        println!("{} is already approved", remote.id);
        return Ok(());
    }
    let permissions: Vec<&str> = remote.permissions.iter().map(|p| p.name()).collect();
    print!("{}", preview(&toml, &permissions, &watched));
    if confirm(&format!("Allow paired devices and assistants to run {:?}?", remote.id))? {
        agent.call(&HostRequest::RemoteApprove { remote: remote.id, hash }).await?;
        println!("approved");
    } else {
        println!("{}", refused(&remote.id, unreviewed));
    }
    Ok(())
}

/// `authors` are the names of the devices that saved them, as far as known.
fn print_remotes(remotes: &[RemoteSummary], authors: &BTreeMap<String, String>) {
    for r in remotes {
        let state = match r.approved {
            true if r.unreviewed => "works without approval, the phone that saved it may do the same",
            true => "approved",
            false => "WAITING FOR APPROVAL",
        };
        let permissions: Vec<&str> = r.permissions.iter().map(|p| p.name()).collect();
        println!("{}  {}  [{}]  {state}", r.id, visible(&r.name, false), permissions.join(", "));
        if let Some(name) = authors.get(&r.id) {
            println!("  saved by: {}", visible(name, false));
        }
        for name in &r.missing_programs {
            println!("  missing program: {}", visible(name, false));
        }
    }
}

async fn check(dirs: &Dirs, connect: Option<String>, json: bool) -> Result<()> {
    let findings = match connect {
        Some(address) => vec![doctor::reach(&with_port(&address)).await],
        None => {
            let status = match Local::connect(&dirs.host_socket()).await {
                Ok(mut agent) => match agent.call(&HostRequest::Status).await? {
                    LocalReply::Status(s) => Some(s),
                    _ => None,
                },
                Err(_) => None,
            };
            let port = status
                .as_ref()
                .and_then(|s| s.listening.first()?.parse::<std::net::SocketAddr>().ok())
                .map_or_else(|| Config::load(&dirs.config).map(|c| c.port), |a| Ok(a.port()))?;
            let chosen = Config::load(&dirs.config).map(|c| c.interfaces).unwrap_or_default();
            // The checks use blocking calls with their own small runtimes.
            tokio::task::spawn_blocking(move || doctor::computer(status.as_ref(), port, &chosen)).await?
        }
    };
    if json {
        println!("{}", serde_json::to_string(&findings)?);
        return Ok(());
    }
    let mut problems = 0;
    for f in findings {
        let mark = match f.level {
            Level::Ok => "ok      ",
            Level::Note => "note    ",
            Level::Problem => "PROBLEM ",
        };
        problems += usize::from(matches!(f.level, Level::Problem));
        println!("{mark} {}", f.text);
        for command in f.fix {
            println!("             {command}");
        }
    }
    if problems > 0 {
        bail!("{problems} problem(s) found");
    }
    Ok(())
}

fn with_port(address: &str) -> String {
    let bare_v6 = address.parse::<std::net::Ipv6Addr>().is_ok();
    match address.rsplit_once(':') {
        _ if bare_v6 => format!("[{address}]:{DEFAULT_PORT}"),
        Some((_, port)) if port.parse::<u16>().is_ok() => address.to_string(),
        _ => format!("{address}:{DEFAULT_PORT}"),
    }
}

#[derive(Serialize, Deserialize)]
struct ClientState {
    key: String,
    computers: Vec<Computer>,
}

#[derive(Serialize, Deserialize)]
struct Computer {
    id: String,
    name: String,
    fingerprint: String,
    addresses: Vec<String>,
}

async fn client(args: ClientArgs) -> Result<()> {
    let dir = match args.state {
        Some(d) => d,
        None => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?)
            .join(".config/remoteanything-client"),
    };
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("client.json");
    let mut state: ClientState = match files::read_optional(&path)? {
        Some(b) => serde_json::from_slice(&b)?,
        None => ClientState { key: encode(&files::random::<32>()), computers: Vec::new() },
    };
    let key = SigningKey::from_bytes(&decode(&state.key).map_err(|e| anyhow!(e))?);

    let request = match args.command {
        ClientCommands::Discover => return tokio::task::spawn_blocking(discover).await?,
        ClientCommands::Pair { target, name } => {
            let computer = client_pair(&key, &target, &name).await?;
            let done = format!("paired with {:?}", computer.name);
            state.computers.retain(|c| c.id != computer.id);
            state.computers.insert(0, computer);
            files::write_private(&path, &serde_json::to_vec_pretty(&state)?)?;
            println!("{done}");
            return Ok(());
        }
        ClientCommands::Move { dx, dy } => Request::PointerMove { dx, dy },
        ClientCommands::Click { button } => Request::PointerButton { button, action: Press::Click },
        ClientCommands::Scroll { dy } => Request::PointerScroll { dx: 0.0, dy },
        ClientCommands::Keys { keys } => Request::KeyCombo { keys },
        ClientCommands::Type { text } => Request::TextType { text },
        ClientCommands::Players => Request::MediaPlayers,
        ClientCommands::Media { command, player } => Request::MediaControl { command, player },
        ClientCommands::Volume { change: None } => Request::VolumeGet,
        ClientCommands::Volume { change: Some(text) } => {
            let number: f64 = text.parse().context("the volume must be a number")?;
            Request::VolumeSet(if text.starts_with(['+', '-']) {
                VolumeChange { delta: Some(number), ..Default::default() }
            } else {
                VolumeChange { level: Some(number), ..Default::default() }
            })
        }
        ClientCommands::Power { action, really } => Request::Power { action, dry_run: really == Really::No },
        ClientCommands::Update { install: false } => Request::UpdateGet,
        ClientCommands::Update { install: true } => Request::UpdateInstall,
        ClientCommands::Remotes => Request::RemotesList,
        ClientCommands::Run { remote, control } => Request::RemotesRun { remote, control, value: None },
    };

    let computer = state.computers.first_mut().context("not paired yet, use `ractl client pair`")?;
    let mut connection = connect(computer).await?;
    connection.authenticate(&key).await?;
    // Remembered for the next network.
    if !connection.addresses.is_empty() && connection.addresses != computer.addresses {
        computer.addresses = connection.addresses.clone();
        files::write_private(&path, &serde_json::to_vec_pretty(&state)?)?;
    }
    match connection.request(request).await? {
        Reply::Empty => println!("ok"),
        Reply::Remotes(remotes) => print_remotes(&remotes, &BTreeMap::new()),
        Reply::Run(report) => print!("{} step(s) done\n{}", report.steps, visible(&report.output, true)),
        other => println!("{}", serde_json::to_string(&other)?),
    }
    connection.close().await;
    Ok(())
}

/// Tries the known addresses in order, accepting only the paired computer.
async fn connect(computer: &Computer) -> Result<Client> {
    let pin = decode(&computer.fingerprint).map_err(|e| anyhow!(e))?;
    connect_any(&computer.addresses, Some(pin)).await
}

async fn connect_any(addresses: &[String], pin: Option<[u8; 32]>) -> Result<Client> {
    let mut last = anyhow!("no address is known");
    for address in addresses {
        match Client::connect(address, pin).await {
            Ok(c) => return Ok(c),
            Err(e) => last = e,
        }
    }
    Err(last.context("the computer cannot be reached"))
}

async fn client_pair(key: &SigningKey, target: &str, name: &str) -> Result<Computer> {
    let (addresses, pin, secret) = match target.parse::<PairingUri>() {
        Ok(uri) => (vec![uri.address], Some(uri.fingerprint), Some(uri.secret)),
        Err(_) => (vec![with_port(target)], None, None),
    };
    let mut c = connect_any(&addresses, pin).await?;
    let code = c.request_pairing(key, name, secret.as_ref().map(|s| &s[..])).await?;
    println!("waiting for confirmation on {:?}", c.server_name);
    match secret {
        None => println!("type this code on the computer: {code}"),
        Some(_) => println!("the computer has to show the number {code}"),
    }
    let paired = tokio::time::timeout(Duration::from_secs(130), c.finish_pairing()).await?;
    paired.map_err(|e| match e.downcast::<Refused>() {
        Ok(r) => anyhow!("the computer refused: {}", r.message),
        Err(e) => e,
    })?;
    // Somebody in between could claim success without the computer knowing.
    if secret.is_none() && !confirm("Does the computer say \"paired\"?")? {
        bail!("not paired: somebody may be intercepting the connection");
    }
    let computer = Computer {
        id: c.server_id.clone(),
        name: c.server_name.clone(),
        fingerprint: encode(&c.fingerprint),
        addresses,
    };
    c.close().await;
    Ok(computer)
}

fn discover() -> Result<()> {
    let mdns = mdns_sd::ServiceDaemon::new()?;
    let events = mdns.browse(&format!("{SERVICE_TYPE}.local."))?;
    let end = std::time::Instant::now() + Duration::from_secs(4);
    while let Ok(event) = events.recv_deadline(end) {
        if let mdns_sd::ServiceEvent::ServiceResolved(s) = event {
            let name = s.fullname.split('.').next().unwrap_or_default();
            let mut addresses: Vec<String> =
                s.addresses.iter().map(|a| with_port_number(&a.to_string(), s.port)).collect();
            addresses.sort();
            println!("{}  {}", visible(name, false), addresses.join(" "));
        }
    }
    let _ = mdns.shutdown();
    Ok(())
}

fn with_port_number(address: &str, port: u16) -> String {
    if address.contains(':') { format!("[{address}]:{port}") } else { format!("{address}:{port}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_tells_whether_the_remote_still_works() {
        assert_eq!(refused("mine", false), "not approved");
        assert!(
            refused("mine", true).contains("still works")
                && refused("mine", true).contains("ractl disable mine")
        );
    }

    #[test]
    fn the_code_fits_a_small_window() {
        for host in [
            "192.168.100.100",
            "a-long-host-name.tailnet-name.ts.net",
            "a-long-name-of-a-workstation-or-laptop.tail0a1b2c.ts.net",
            "[2001:db8:1234:5678:9abc:def0:1234:5678]",
        ] {
            let uri = format!("https://{host}:9797/#pair?v=1&fp={}&s={}", "a".repeat(43), "b".repeat(22));
            let lines = picture(&uri).unwrap();
            // One more line tells what to do with it.
            assert!(lines.len() < 24, "{host}: {}", lines.len());
            for line in lines {
                println!("{line}");
                assert!(line.chars().filter(|c| " █▀▄".contains(*c)).count() <= 80);
            }
        }
    }
}
