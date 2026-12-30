//! The part that needs the administrator, on Linux: `remoteanything-setup` works
//! out what is missing and does it. The window only shows it and passes on which
//! networks are home. On Windows the installer has done it already.

#[cfg(not(target_os = "linux"))]
use anyhow::Result;
use remoteanything_protocol::text::visible;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Network {
    pub id: String,
    pub name: String,
    /// `wifi`, `cable`, or `open` for Wi-Fi without a password.
    pub kind: String,
    /// It is home already.
    pub chosen: bool,
    /// The firewall lets phones in from there, as far as the last run knows.
    pub ready: bool,
    pub subnets: Vec<String>,
}

/// What `remoteanything-setup --plan` tells.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Plan {
    /// Access to the mouse and keyboard is missing.
    pub input: bool,
    pub firewall: bool,
    /// It lets in the search for computers too.
    pub search: bool,
    /// The firewall gets a rule for Tailscale.
    pub tailscale: bool,
    pub port: u16,
    /// The person lets phones in through Tailscale.
    pub allowed: bool,
    pub networks: Vec<Network>,
    /// Networks that are not connected now.
    pub away: Vec<Network>,
}

impl Plan {
    /// The firewall does not know of a home network that is connected now.
    pub fn is_shut(&self) -> bool {
        self.firewall && self.networks.iter().any(|n| n.chosen && !n.ready)
    }
}

/// Lines of fields separated by tabs; unknown ones are skipped.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn read(text: &str) -> Plan {
    let mut plan = Plan::default();
    for line in text.lines() {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["input", state] => plan.input = state == "missing",
            ["firewall", kind] => (plan.firewall, plan.search) = (kind != "none", kind == "firewalld"),
            ["tailscale", state] => plan.tailscale = state == "yes",
            ["allowed", state] => plan.allowed = state == "yes",
            ["away", id, kind, chosen, name] => plan.away.push(Network {
                id: id.into(),
                name: visible(name, false),
                kind: kind.into(),
                chosen: chosen == "chosen",
                ready: false,
                subnets: vec![],
            }),
            ["port", port] => plan.port = port.parse().unwrap_or_default(),
            ["network", id, kind, chosen, ready, subnets, name] => plan.networks.push(Network {
                id: id.into(),
                name: visible(name, false),
                kind: kind.into(),
                chosen: chosen == "chosen",
                ready: ready == "opened",
                subnets: subnets.split_whitespace().map(String::from).collect(),
            }),
            _ => {}
        }
    }
    plan
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::PathBuf;
    use std::process::{Output, Stdio};

    use anyhow::{Context, Result, bail};
    use tokio::process::Command;

    use super::Plan;

    fn program() -> Option<PathBuf> {
        let path = crate::system::own().ok()?.with_file_name("remoteanything-setup");
        path.is_file().then_some(path)
    }

    async fn run(arguments: &[&str]) -> Result<Output> {
        let program = program().context("remoteanything-setup is missing")?;
        let command = Command::new(program).args(arguments).stdin(Stdio::null()).output().await;
        command.context("cannot start remoteanything-setup")
    }

    pub async fn plan() -> Option<Plan> {
        let output = run(&["--plan"]).await.ok()?;
        output.status.success().then(|| super::read(&String::from_utf8_lossy(&output.stdout)))
    }

    pub async fn apply(arguments: &[String]) -> Result<()> {
        let mut all = vec!["--graphical"];
        all.extend(arguments.iter().map(String::as_str));
        let output = run(&all).await?;
        if output.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        let last = text.lines().rfind(|line| !line.trim().is_empty()).unwrap_or("the setup did not finish");
        bail!("{}", last.trim_start_matches("remoteanything-setup: "));
    }
}

#[cfg(target_os = "linux")]
pub use linux::{apply, plan};

#[cfg(not(target_os = "linux"))]
pub async fn plan() -> Option<Plan> {
    None
}

#[cfg(not(target_os = "linux"))]
pub async fn apply(_arguments: &[String]) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_plan() {
        let text = "input\tmissing\nfirewall\tfirewalld\ntailscale\tno\nport\t9797\nnew\tthing\n\
            network\t11-aa\twifi\tchosen\topened\t192.168.1.0/24 fd00:1::/64\tHome \u{202e}5 GHz\n\
            allowed\tyes\naway\t33-cc\twifi\tchosen\tOffice: 2\n\
            network\t22-bb\topen\t-\tunknown\t\tCafe\n";
        let plan = read(text);
        assert!(plan.input && plan.firewall && plan.search && !plan.tailscale && plan.port == 9797);
        assert_eq!(plan.networks[0].subnets, ["192.168.1.0/24", "fd00:1::/64"]);
        assert_eq!(plan.networks[0].name, "Home \\u{202e}5 GHz");
        assert!(plan.allowed && plan.away[0].chosen && plan.away[0].name == "Office: 2");
        assert!(plan.networks[0].chosen && plan.networks[0].ready && !plan.is_shut());
        assert!(!plan.networks[1].chosen && plan.networks[1].subnets.is_empty());
        assert!(read(&text.replace("opened", "unknown")).is_shut());
        assert!(!read(&text.replace("opened", "unknown").replace("firewalld", "none")).is_shut());
    }
}
