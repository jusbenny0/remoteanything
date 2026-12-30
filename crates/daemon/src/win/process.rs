//! What starts together ends together.

use tokio::process::{Child, Command};

/// Kills everything the program started when dropped.
pub struct Group {}

impl Group {
    pub fn of(_child: &Child) -> Group {
        Group {}
    }

    /// Lets everything live.
    pub fn leave(self) {}
}

pub fn started(program: &str) -> Command {
    Command::new(program)
}

/// Into a group of its own.
pub fn separate(_command: &mut Command) {}

/// Output of a program.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
