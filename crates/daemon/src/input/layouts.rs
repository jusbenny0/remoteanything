//! Which keyboard layouts the desktop has, and switching between them.

use std::path::PathBuf;
use std::time::Duration;

use super::typing::LayoutName;

pub trait Layouts: Send {
    /// All layouts and the index of the active one.
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String>;
    fn select(&mut self, index: usize) -> Result<(), String>;

    /// Whether Caps Lock is on, as the lights of the keyboards show it.
    fn caps_lock(&self) -> bool {
        std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten().any(|e| {
            e.file_name().to_string_lossy().ends_with("::capslock")
                && std::fs::read_to_string(e.path().join("brightness")).is_ok_and(|b| b.trim() != "0")
        })
    }
}

/// KDE Plasma, over the interface KWin offers on the session bus.
#[derive(Default)]
pub struct Plasma {
    connection: Option<zbus::blocking::Connection>,
}

impl Plasma {
    fn call<A, R>(&mut self, method: &str, args: &A) -> Result<R, String>
    where
        A: serde::Serialize + zbus::zvariant::DynamicType,
        R: serde::de::DeserializeOwned + zbus::zvariant::Type,
    {
        let connection = match &self.connection {
            Some(c) => c,
            None => {
                let made = zbus::blocking::connection::Builder::session()
                    .and_then(|b| b.method_timeout(Duration::from_secs(2)).build())
                    .map_err(|e| e.to_string())?;
                self.connection.insert(made)
            }
        };
        let reply = connection
            .call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), method, args)
            .map_err(|e| e.to_string());
        if reply.is_err() {
            self.connection = None;
        }
        reply?.body().deserialize().map_err(|e| e.to_string())
    }
}

impl Layouts for Plasma {
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String> {
        let list: Vec<(String, String, String)> = self.call("getLayoutsList", &())?;
        let current: u32 = self.call("getLayout", &())?;
        let layouts: Vec<String> = list.into_iter().map(|(layout, ..)| layout).collect();
        let variants = kxkbrc().map(|text| variants(&text, &layouts)).unwrap_or_default();
        let names = layouts
            .into_iter()
            .enumerate()
            .map(|(i, layout)| LayoutName { layout, variant: variants.get(i).cloned().unwrap_or_default() });
        Ok((names.collect(), current as usize))
    }

    fn select(&mut self, index: usize) -> Result<(), String> {
        let accepted: bool = self.call("setLayout", &(index as u32))?;
        accepted.then_some(()).ok_or_else(|| "the desktop refused to change the keyboard layout".into())
    }
}

fn kxkbrc() -> Option<String> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    std::fs::read_to_string(dir.join("kxkbrc")).ok()
}

/// KWin does not tell variants (such as `qwerty`) over D-Bus, only in its
/// configuration. They are used only if that lists the same layouts.
fn variants(kxkbrc: &str, layouts: &[String]) -> Vec<String> {
    let value = |key: &str| -> Vec<String> {
        kxkbrc
            .lines()
            .skip_while(|l| l.trim() != "[Layout]")
            .skip(1)
            .take_while(|l| !l.starts_with('['))
            .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key))
            .map(|(_, v)| v.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_default()
    };
    if value("LayoutList") == layouts { value("VariantList") } else { Vec::new() }
}

/// Layouts from the configuration, for desktops that do not offer an
/// interface. They cannot be switched, so the first must be the active one.
pub struct Fixed(pub Vec<LayoutName>);

impl Layouts for Fixed {
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String> {
        Ok((self.0[..1].to_vec(), 0))
    }

    fn select(&mut self, _: usize) -> Result<(), String> {
        Err("layouts can only be switched on KDE Plasma".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_come_from_a_matching_configuration() {
        let rc = "[Other]\nVariantList=x\n[Layout]\nLayoutList=us,cz\nUse=true\nVariantList=,qwerty\n";
        let list = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(variants(rc, &list(&["us", "cz"])), ["", "qwerty"]);
        assert!(variants(rc, &list(&["cz", "us"])).is_empty());
        assert!(variants("", &list(&["us"])).is_empty());
    }
}
