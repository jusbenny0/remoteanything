//! What starts together ends together: a process group.

use tokio::process::{Child, Command};

/// Kills everything the program started when dropped.
pub struct Group(Option<rustix::process::Pid>);

impl Group {
    pub fn spawn(command: &mut Command) -> std::io::Result<(Child, Group)> {
        separate(command);
        let child = command.spawn()?;
        let group = Group(child.id().and_then(|id| rustix::process::Pid::from_raw(id as i32)));
        Ok((child, group))
    }

    /// Lets everything live.
    pub fn leave(self) {
        std::mem::forget(self);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        }
    }
}

pub fn started(program: &str) -> Command {
    Command::new(program)
}

/// Into a group of its own.
pub fn separate(command: &mut Command) {
    command.process_group(0);
}

/// Output of a program.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
