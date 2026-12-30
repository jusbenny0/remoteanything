//! Brightness of the screen: PowerDevil's on KDE Plasma, which also knows
//! external monitors, else that of a built-in panel through logind.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{Stream, StreamExt};

use crate::error::Failure;
use crate::sys::power;

const SERVICE: &str = "org.kde.Solid.PowerManagement";
const PATH: &str = "/org/kde/Solid/PowerManagement/Actions/BrightnessControl";
const INTERFACE: &str = "org.kde.Solid.PowerManagement.Actions.BrightnessControl";
const PANELS: &str = "/sys/class/backlight";
/// Never quite dark, or nobody could find the way back.
const LEAST: f64 = 0.01;

enum Screen {
    Plasma(zbus::Proxy<'static>),
    Panel(PathBuf),
}

pub async fn session_bus() -> Result<zbus::Connection, Failure> {
    let bus = zbus::connection::Builder::session().map_err(Failure::unavailable)?;
    let bus = bus.method_timeout(Duration::from_secs(5)).build().await;
    bus.map_err(|e| Failure::unavailable(format!("no session bus: {e}")))
}

/// The screen with its present and its highest value.
async fn find() -> Result<(Screen, u32, u32), Failure> {
    if let Ok(bus) = session_bus().await
        && let Ok(proxy) = zbus::Proxy::new(&bus, SERVICE, PATH, INTERFACE).await
        && let Ok(most @ 1..) = proxy.call::<_, _, i32>("brightnessMax", &()).await
        && let Ok(now) = proxy.call::<_, _, i32>("brightness", &()).await
    {
        return Ok((Screen::Plasma(proxy), now.max(0) as u32, most as u32));
    }
    let panel = panel(Path::new(PANELS)).ok_or_else(|| Failure::unavailable("no brightness to change"))?;
    let (now, most) = (number(&panel, "brightness"), number(&panel, "max_brightness"));
    Ok((Screen::Panel(panel), now.unwrap_or(0), most.unwrap_or(1)))
}

fn number(panel: &Path, file: &str) -> Option<u32> {
    std::fs::read_to_string(panel.join(file)).ok()?.trim().parse().ok()
}

/// The one that knows the panel best, as the kernel recommends.
fn panel(all: &Path) -> Option<PathBuf> {
    let found = std::fs::read_dir(all).ok()?.flatten().map(|e| e.path());
    let usable = found.filter(|p| number(p, "max_brightness").is_some_and(|n| n > 0));
    let rank = |p: &PathBuf| match std::fs::read_to_string(p.join("type")).unwrap_or_default().trim() {
        "firmware" => 0,
        "platform" => 1,
        _ => 2,
    };
    usable.min_by_key(|p| (rank(p), p.clone()))
}

fn share(now: u32, most: u32) -> f64 {
    (f64::from(now) / f64::from(most)).clamp(0.0, 1.0)
}

pub async fn get() -> Result<f64, Failure> {
    let (_, now, most) = find().await?;
    Ok(share(now, most))
}

pub async fn set(level: Option<f64>, delta: Option<f64>) -> Result<(), Failure> {
    let (screen, now, most) = find().await?;
    let wanted = level.unwrap_or(share(now, most) + delta.unwrap_or(0.0)).clamp(LEAST, 1.0);
    let value = ((wanted * f64::from(most)).round() as u32).max(1);
    match screen {
        Screen::Plasma(proxy) => {
            let value = value as i32;
            proxy.call::<_, _, ()>("setBrightness", &(value,)).await.map_err(Failure::failed)
        }
        Screen::Panel(path) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            power::set_panel(&name, value).await
        }
    }
}

/// Yields when somebody has changed it, as far as the desktop tells.
pub async fn changes() -> Option<impl Stream<Item = ()> + Send + Unpin> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)
        .and_then(|r| r.interface(INTERFACE))
        .and_then(|r| r.member("brightnessChanged"));
    let bus = session_bus().await.ok()?;
    let messages = zbus::MessageStream::for_match_rule(rule.ok()?.build(), &bus, Some(4)).await.ok()?;
    Some(messages.map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_a_panel() {
        let dir = tempfile::tempdir().unwrap();
        assert!(panel(dir.path()).is_none() && panel(&dir.path().join("none")).is_none());
        for (name, kind, most) in [("a", "raw", "100"), ("b", "firmware", "15"), ("c", "firmware", "0")] {
            let one = dir.path().join(name);
            std::fs::create_dir(&one).unwrap();
            std::fs::write(one.join("type"), format!("{kind}\n")).unwrap();
            std::fs::write(one.join("max_brightness"), format!("{most}\n")).unwrap();
        }
        assert!(panel(dir.path()).unwrap().ends_with("b"));
        assert_eq!((share(5, 10), share(20, 10)), (0.5, 1.0));
    }
}
