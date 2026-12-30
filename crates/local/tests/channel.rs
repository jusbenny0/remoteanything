//! The same on every system.

use remoteanything_local::{Dirs, Listener, Local, forget};
use remoteanything_protocol::local::{HostRequest, LocalReply};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::test]
async fn programs_of_the_user_reach_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(dir.path())).unwrap();
    dirs.create().unwrap();
    let address = dirs.host_socket();
    assert!(Local::connect(&address).await.is_err(), "nobody listens yet");
    let mut listener = Listener::bind(&address).await.unwrap();
    assert!(Listener::bind(&address).await.is_err(), "only one agent");
    assert_ne!(address, dirs.agent_socket());

    let agent = tokio::spawn(async move {
        // The check for another agent may have been a connection of its own.
        loop {
            let (reader, mut writer) = tokio::io::split(listener.accept().await.unwrap());
            tokio::spawn(async move {
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let known = serde_json::from_str::<HostRequest>(&line).unwrap() == HostRequest::Devices;
                    let reply = if known { "\"done\"\n" } else { "{\"error\":\"no\"}\n" };
                    writer.write_all(reply.as_bytes()).await.unwrap();
                }
            });
        }
    });
    // Several at once, each with more than one question.
    let (mut one, mut two) =
        (Local::connect(&address).await.unwrap(), Local::connect(&address).await.unwrap());
    assert_eq!(two.call(&HostRequest::Devices).await.unwrap(), LocalReply::Done);
    assert_eq!(one.call(&HostRequest::Devices).await.unwrap(), LocalReply::Done);
    assert_eq!(one.call(&HostRequest::Status).await.unwrap_err().to_string(), "no");
    drop(one);
    assert!(Local::connect(&address).await.is_ok());
    agent.abort();
    let _ = agent.await;
    forget(&address);
    assert!(!address.exists() && Local::connect(&address).await.is_err());
}

/// Asks the system, because that is what others see.
#[cfg(windows)]
#[test]
fn files_belong_to_the_user_only() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(&dir.path().join("own"))).unwrap();
    dirs.create().unwrap();
    std::fs::write(dirs.state.join("key"), "secret").unwrap();
    for path in [&dirs.config, &dirs.state, &dirs.runtime, &dirs.state.join("key")] {
        let script = format!("(Get-Acl -LiteralPath '{}').Sddl", path.display());
        // That of a newer PowerShell around the test would hide Get-Acl.
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .env_remove("PSModulePath")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let list = text.trim().split_once("D:").unwrap_or_else(|| panic!("{out:?}")).1;
        let user = remoteanything_local::user().unwrap();
        let known = |who: &str| who == "SY" || who == user || who == "LA";
        let entries: Vec<&str> = list.split(['(', ')']).filter(|e| e.starts_with("A;")).collect();
        assert_eq!(entries.len(), 2, "{}: {text}", path.display());
        assert!(entries.iter().all(|e| known(e.rsplit(';').next().unwrap())), "{text}");
    }
}

/// Somebody else could take a name that is known before.
#[cfg(windows)]
#[tokio::test]
async fn pipes_have_a_new_name_at_every_start() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(dir.path())).unwrap();
    dirs.create().unwrap();
    let address = dirs.host_socket();
    let mut names = std::collections::BTreeSet::new();
    for _ in 0..3 {
        let listener = Listener::bind(&address).await.unwrap();
        let name = std::fs::read_to_string(&address).unwrap();
        assert!(std::fs::write(&address, "other").is_err(), "it is held");
        let taken =
            tokio::net::windows::named_pipe::ServerOptions::new().first_pipe_instance(true).create(&name);
        assert!(taken.is_err());
        // As the agent does it at its end.
        forget(&address);
        assert!(!address.exists());
        drop(listener);
        assert!(Local::connect(&address).await.is_err(), "it ended");
        names.insert(name);
    }
    assert_eq!(names.len(), 3);
    // A name that was left there leads to nothing else.
    std::fs::write(&address, dirs.config.to_str().unwrap()).unwrap();
    assert!(Local::connect(&address).await.is_err());
}
