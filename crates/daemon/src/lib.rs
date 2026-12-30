//! The RemoteAnything agent.

pub mod admission;
pub mod app;
pub mod apps;
pub mod audio;
pub mod config;
pub mod controls;
pub mod devices;
pub mod discovery;
pub mod error;
pub mod events;
pub mod files;
pub mod folders;
pub mod http;
pub mod identity;
pub mod input;
pub mod lights;
pub mod limiter;
pub mod links;
pub mod local;
pub mod media;
pub mod net;
pub mod pairing;
pub mod power;
pub mod process;
pub mod ready;
pub mod remotes;
pub mod runlog;
pub mod screen;
pub mod server;
pub mod tailscale;
pub mod text;
pub mod transfer;
#[cfg(target_os = "linux")]
pub mod update;
#[cfg(windows)]
#[path = "win/update.rs"]
pub mod update;
pub mod wake;
pub mod web;
pub mod windows;

/// What depends on the system. Both have the same modules and functions.
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
pub mod sys;
#[cfg(windows)]
#[path = "win/mod.rs"]
pub mod sys;

pub use sys::{brightness, clipboard, home, processes, session};
