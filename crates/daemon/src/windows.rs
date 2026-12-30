//! What the desktop tells about windows. How it is asked depends on the system.

use std::sync::Arc;

use remoteanything_protocol::computer::{Desktop, Monitor};
use serde::Deserialize;

pub use crate::sys::windows::Desk;

/// A window as the desktop describes it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Window {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// ID of its application, often empty or different from the installed one.
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub window_class: String,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    #[serde(default)]
    pub desktops: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Windows {
    pub windows: Vec<Window>,
    pub desktops: Vec<Desktop>,
    #[serde(default)]
    pub monitors: Vec<Monitor>,
    /// What gets the keys. It may be a window that is in no list, such as a
    /// running presentation.
    #[serde(default)]
    pub front: Option<Front>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Front {
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub window_class: String,
}

/// The last report, or why there is none.
pub type Report = Result<Arc<Windows>, String>;

/// Whether an application, named by its desktop file ID or window class, owns
/// a window that says this about itself.
pub fn belongs(own: [&str; 2], app: &str) -> bool {
    !app.is_empty() && own.iter().any(|own| own.eq_ignore_ascii_case(app) || is_snap_of(own, app))
}

/// Snap calls Firefox `firefox_firefox`.
pub fn is_snap_of(id: &str, app: &str) -> bool {
    id.split_once('_').is_some_and(|(snap, name)| snap == name && name.eq_ignore_ascii_case(app))
}

impl Window {
    pub fn names(&self) -> [&str; 2] {
        [&self.app, &self.window_class]
    }

    pub fn belongs_to(&self, app: &str) -> bool {
        belongs(self.names(), app)
    }
}

impl Front {
    pub fn names(&self) -> [&str; 2] {
        [&self.app, &self.window_class]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reports() {
        let json = r#"{"windows":[{"id":"{a-1}","title":"T","app":"org.kde.kate","window_class":"kate",
            "active":true,"minimized":false,"maximized":false,"fullscreen":false,"desktops":["d"]}],
            "desktops":[{"id":"d","name":"One","active":true}]}"#;
        let report: Windows = serde_json::from_str(json).unwrap();
        let window = &report.windows[0];
        assert!(window.belongs_to("org.kde.kate") && window.belongs_to("Kate"));
        assert!(!window.belongs_to("") && !window.belongs_to("kde"));
    }
}
