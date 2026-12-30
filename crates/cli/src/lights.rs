//! `ractl lights`: the lights that phones may control. Keys and tokens are typed
//! without being shown or read from a file, never given as an argument, where
//! other programs and the history of the shell would see them.

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use remoteanything_client::host::Local;
use remoteanything_client::text::visible;
use remoteanything_protocol::light::{FoundLight, Light, Lights, Secret};
use remoteanything_protocol::local::{HostRequest, LocalReply};

use crate::question;

#[derive(Subcommand)]
pub enum LightCommands {
    /// Listen for a few seconds for lights of the Tuya kind in this network.
    Find,
    /// Add a light of the Tuya kind, or give a known one its new key.
    Add {
        /// ID given by the maker; without it you choose from those that are heard.
        #[arg(long)]
        device: Option<String>,
        /// What phones call it.
        #[arg(long)]
        name: Option<String>,
        /// Read the local key from this file instead of asking for it.
        #[arg(long, value_name = "FILE")]
        key_file: Option<PathBuf>,
        /// Its address, if it cannot be heard.
        #[arg(long, value_name = "IP")]
        address: Option<String>,
        /// Version of its protocol, if it cannot be heard: 3.3, 3.4 or 3.5.
        #[arg(long)]
        version: Option<String>,
    },
    /// Use all lights of a Home Assistant, such as http://homeassistant.local:8123.
    HomeAssistant {
        address: String,
        /// Read the long-lived access token from this file instead of asking for it.
        #[arg(long, value_name = "FILE")]
        token_file: Option<PathBuf>,
    },
    /// Forget a light and its key, or `home-assistant` and its token.
    Remove { light: String },
}

pub async fn run(agent: &mut Local, command: Option<LightCommands>) -> Result<()> {
    let request = match command {
        None => HostRequest::Lights,
        Some(LightCommands::Find) => {
            for found in find(agent).await? {
                println!("{}", line(&found));
            }
            return Ok(());
        }
        Some(LightCommands::Add { device, name, key_file, address, version }) => {
            let (device, address, version) = match device {
                Some(device) => (device, address, version),
                None => {
                    let found = choose(find(agent).await?)?;
                    let address = address.or(Some(found.address));
                    (found.device, address, version.or(Some(found.version)))
                }
            };
            let name = match name {
                Some(name) => name,
                None => question("Name of the light:")?,
            };
            let key = secret("Local key (16 characters, not shown):", key_file)?;
            HostRequest::LightAdd { name, device, key, address, version }
        }
        Some(LightCommands::HomeAssistant { address, token_file }) => {
            let token = secret("Long-lived access token (not shown):", token_file)?;
            HostRequest::HomeAssistantSet { address, token }
        }
        Some(LightCommands::Remove { light }) if light == "home-assistant" => {
            HostRequest::HomeAssistantRemove
        }
        Some(LightCommands::Remove { light }) => HostRequest::LightRemove { light },
    };
    let LocalReply::Lights(lights) = agent.call(&request).await? else {
        bail!("unexpected answer from the agent");
    };
    print(&lights);
    Ok(())
}

async fn find(agent: &mut Local) -> Result<Vec<FoundLight>> {
    eprintln!("Listening for lights…");
    let LocalReply::LightsFound(found) = agent.call(&HostRequest::LightsFind).await? else {
        bail!("unexpected answer from the agent");
    };
    if found.is_empty() {
        bail!(
            "no light was heard. Is it on and in this network? A firewall may hold back UDP port 6667; then use\n\
             ractl lights add --device ID --address IP"
        );
    }
    Ok(found)
}

fn line(found: &FoundLight) -> String {
    let known = if found.known { "  (added already)" } else { "" };
    format!("{}  {}  version {}{known}", found.device, found.address, found.version)
}

fn choose(mut found: Vec<FoundLight>) -> Result<FoundLight> {
    for (i, one) in found.iter().enumerate() {
        println!("{}  {}", i + 1, line(one));
    }
    let answer = question("Which one?")?;
    let chosen = answer.parse::<usize>().ok().filter(|n| (1..=found.len()).contains(n));
    Ok(found.swap_remove(chosen.context("this is not in the list")? - 1))
}

fn print(all: &Lights) {
    if all.lights.is_empty() && all.home_assistant.is_none() {
        println!("There are no lights. To add one: ractl lights add");
        return;
    }
    for own in &all.lights {
        println!("{}  {}  ({} {})", own.light.id, state(&own.light), own.address, own.version);
        if let Some(problem) = &own.problem {
            println!("  {problem}");
        }
    }
    if let Some(home) = &all.home_assistant {
        println!("home-assistant  {}", visible(&home.address, false));
        match &home.problem {
            Some(problem) => println!("  {problem}"),
            None => home.lights.iter().for_each(|l| println!("  {}", state(l))),
        }
    }
    println!("\nA phone sees them after: ractl allow DEVICE lights");
}

fn state(light: &Light) -> String {
    let now = match (light.available, light.on, light.level) {
        (false, ..) => "not available".to_string(),
        (true, false, _) => "off".to_string(),
        (true, true, None) => "on".to_string(),
        (true, true, Some(level)) => format!("on, {:.0} %", level * 100.0),
    };
    format!("{}: {now}", visible(&light.name, false))
}

/// From the file, from a pipe, or typed without being shown.
fn secret(text: &str, file: Option<PathBuf>) -> Result<Secret> {
    let read = match file {
        Some(path) => {
            std::fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?
        }
        None if std::io::stdin().is_terminal() => hidden(text)?,
        None => {
            let mut all = String::new();
            std::io::stdin().take(8192).read_to_string(&mut all)?;
            all
        }
    };
    let read = read.trim();
    if read.is_empty() {
        bail!("nothing was given");
    }
    Ok(Secret(read.into()))
}

fn hidden(text: &str) -> Result<String> {
    use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};

    struct Restore(Termios);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = tcsetattr(std::io::stdin(), OptionalActions::Now, &self.0);
            println!();
        }
    }

    print!("{text} ");
    std::io::stdout().flush()?;
    let before = tcgetattr(std::io::stdin())?;
    let mut quiet = before.clone();
    quiet.local_modes.remove(LocalModes::ECHO);
    let _restore = Restore(before);
    tcsetattr(std::io::stdin(), OptionalActions::Flush, &quiet)?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(answer)
}
