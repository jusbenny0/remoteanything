//! Volume of the default output, through WirePlumber's `wpctl`.

use std::time::Duration;

use remoteanything_protocol::message::{Mute, Volume, VolumeChange};

use crate::error::Failure;
use crate::process;

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

async fn wpctl(args: &[&str]) -> Result<String, Failure> {
    process::run(&[&["wpctl"], args].concat(), Duration::from_secs(3)).await
}

pub async fn get() -> Result<Volume, Failure> {
    let text = wpctl(&["get-volume", SINK]).await?;
    parse(&text).ok_or_else(|| Failure::failed(format!("wpctl answered {text:?}")))
}

pub async fn change(change: &VolumeChange) -> Result<Volume, Failure> {
    change.validate().map_err(Failure::bad_request)?;
    let amount = match (change.level, change.delta) {
        (Some(level), _) => Some(format!("{level:.4}")),
        (_, Some(d)) => Some(format!("{:.4}{}", d.abs(), if d < 0.0 { '-' } else { '+' })),
        _ => None,
    };
    if let Some(amount) = amount {
        // Never above 100 %, which would distort.
        wpctl(&["set-volume", "--limit", "1.0", SINK, &amount]).await?;
    }
    if let Some(mute) = change.mute {
        let value = match mute {
            Mute::On => "1",
            Mute::Off => "0",
            Mute::Toggle => "toggle",
        };
        wpctl(&["set-mute", SINK, value]).await?;
    }
    get().await
}

/// Reads `Volume: 0.28 [MUTED]`.
fn parse(text: &str) -> Option<Volume> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let level = rest.split_whitespace().next()?.parse().ok()?;
    Some(Volume { level, muted: rest.contains("[MUTED]") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wpctl() {
        assert_eq!(parse("Volume: 0.28\n"), Some(Volume { level: 0.28, muted: false }));
        assert_eq!(parse("Volume: 1.00 [MUTED]\n"), Some(Volume { level: 1.0, muted: true }));
        assert_eq!(parse("error"), None);
    }
}
