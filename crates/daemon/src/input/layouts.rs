//! Which keyboard layouts the desktop has, and switching between them.

use super::typing::LayoutName;

pub trait Layouts: Send {
    /// All layouts and the index of the active one.
    fn read(&mut self) -> Result<(Vec<LayoutName>, usize), String>;
    fn select(&mut self, index: usize) -> Result<(), String>;

    /// The key that programs know a digit or a sign by in shortcuts, where that
    /// is not the one that types it.
    fn shortcut(&self, _layout: &LayoutName, _sign: char) -> Option<u16> {
        None
    }

    /// Whether Caps Lock is on, as the lights of the keyboards show it.
    fn caps_lock(&self) -> bool {
        std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten().any(|e| {
            e.file_name().to_string_lossy().ends_with("::capslock")
                && std::fs::read_to_string(e.path().join("brightness")).is_ok_and(|b| b.trim() != "0")
        })
    }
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
