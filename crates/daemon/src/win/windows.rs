//! Windows of the desktop.

use std::path::Path;
use std::sync::Arc;

use remoteanything_protocol::computer::WindowAction;
use tokio::sync::watch;

use super::missing;
use crate::error::Failure;
use crate::windows::{Report, Windows};

pub struct Desk {
    report: watch::Sender<Report>,
    /// The report is what a test says.
    #[cfg(test)]
    pretends: bool,
}

impl Desk {
    pub fn new(_runtime: &Path) -> Desk {
        Desk {
            report: watch::Sender::new(Err("nobody has asked for the windows yet".into())),
            #[cfg(test)]
            pretends: false,
        }
    }

    #[cfg(test)]
    pub fn pretend(&mut self, windows: Windows) {
        self.pretends = true;
        let _ = self.report.send_replace(Ok(Arc::new(windows)));
    }

    /// The windows now, and every change after that.
    pub async fn watch(&self) -> Result<watch::Receiver<Report>, Failure> {
        #[cfg(test)]
        if self.pretends {
            return Ok(self.report.subscribe());
        }
        missing("the list of windows is")
    }

    pub async fn now(&self) -> Result<Arc<Windows>, Failure> {
        let receiver = self.watch().await?;
        let report = receiver.borrow().clone();
        report.map_err(Failure::unavailable)
    }

    /// The last report, without asking or waiting.
    pub fn last(&self) -> Report {
        self.report.borrow().clone()
    }

    /// Whether this desktop can tell about its windows at all.
    pub async fn is_offered(&self) -> bool {
        #[cfg(test)]
        if self.pretends {
            return true;
        }
        false
    }

    pub async fn control(&self, _window: &str, _action: WindowAction) -> Result<(), Failure> {
        missing("the list of windows is")
    }

    pub async fn switch(&self, _desktop: &str) -> Result<(), Failure> {
        missing("the list of desktops is")
    }

    pub async fn close(&self) {}
}
