//! Who can reach the agent on Windows, in the network of the computer that runs
//! the test. It changes nothing about that network.

#![cfg(windows)]

use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use remoteanything_daemon::{home, net};

struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn answers(ip: IpAddr, port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_millis(500)).is_ok()
}

/// Which of the addresses reach an agent for which these networks are home.
fn open(chosen: &str, addresses: &[IpAddr]) -> Vec<bool> {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    std::fs::create_dir(&config).unwrap();
    std::fs::write(config.join("config.toml"), "discovery = \"off\"\nupdates = false\n").unwrap();
    std::fs::write(config.join("home-networks"), chosen).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut command = Command::new(env!("CARGO_BIN_EXE_remoteanythingd"));
    command.arg("--root").arg(dir.path()).args(["--power-dry-run", "--port", &port.to_string()]);
    let _agent = Agent(command.spawn().unwrap());
    let until = Instant::now() + Duration::from_secs(20);
    while !answers("127.0.0.1".parse().unwrap(), port) {
        assert!(Instant::now() < until, "the agent does not listen");
        std::thread::sleep(Duration::from_millis(100));
    }
    // It opens all of them in one go; this is more than enough.
    std::thread::sleep(Duration::from_secs(2));
    addresses.iter().map(|ip| answers(*ip, port)).collect()
}

#[test]
fn only_home_networks_reach_the_agent() {
    let networks = home::networks().unwrap();
    let all = if_addrs::get_if_addrs().unwrap();
    let addresses = |network: &home::Network| -> Vec<IpAddr> {
        let own = all.iter().filter(|i| network.interfaces.contains(&i.name) && i.ip().is_ipv4());
        own.map(|i| i.ip()).filter(|ip| net::is_private(*ip)).collect()
    };
    let Some((network, addresses)) =
        networks.iter().map(|n| (n, addresses(n))).find(|(_, addresses)| !addresses.is_empty())
    else {
        assert!(std::env::var_os("CI").is_none(), "this computer is in no private network");
        return eprintln!("SKIPPED only_home_networks_reach_the_agent, this computer is in no network");
    };
    let everywhere = |is_open: bool| vec![is_open; addresses.len()];
    println!("{} addresses, private: {}", addresses.len(), network.is_private);
    assert_eq!(open("", &addresses), everywhere(network.is_private));
    assert_eq!(open(&network.id, &addresses), everywhere(true), "chosen as home");
}
