//! Volume of outputs and programs. PipeWire's `pw-dump` tells what there is,
//! WirePlumber's `wpctl` changes it.

use std::collections::BTreeMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use remoteanything_protocol::computer::{Audio, Sound};
use remoteanything_protocol::message::{Mute, Volume, VolumeChange};
use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

use crate::error::Failure;
use crate::process;

const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const TIME: Duration = Duration::from_secs(3);
/// More than PipeWire ever prints about one computer.
const MAX_DUMP: usize = 16 * 1024 * 1024;
/// Before asking again when PipeWire has ended.
const AGAIN: Duration = Duration::from_secs(2);

async fn wpctl(args: &[&str]) -> Result<String, Failure> {
    process::run(&[&["wpctl"], args].concat(), TIME).await
}

pub async fn get() -> Result<Volume, Failure> {
    let text = wpctl(&["get-volume", SINK]).await?;
    parse(&text).ok_or_else(|| Failure::failed(format!("wpctl answered {text:?}")))
}

pub async fn change(change: &VolumeChange) -> Result<Volume, Failure> {
    change_of(SINK, change).await?;
    get().await
}

async fn change_of(target: &str, change: &VolumeChange) -> Result<(), Failure> {
    change.validate().map_err(Failure::bad_request)?;
    let amount = match (change.level, change.delta) {
        (Some(level), _) => Some(format!("{level:.4}")),
        (_, Some(d)) => Some(format!("{:.4}{}", d.abs(), if d < 0.0 { '-' } else { '+' })),
        _ => None,
    };
    if let Some(amount) = amount {
        // Never above 100 %, which would distort.
        wpctl(&["set-volume", "--limit", "1.0", target, &amount]).await?;
    }
    if let Some(mute) = change.mute {
        let value = match mute {
            Mute::On => "1",
            Mute::Off => "0",
            Mute::Toggle => "toggle",
        };
        wpctl(&["set-mute", target, value]).await?;
    }
    Ok(())
}

/// One object of PipeWire. Its fields differ by type, so little is assumed.
#[derive(Deserialize)]
struct Object {
    id: u32,
    /// `null` if it has gone.
    #[serde(default)]
    info: Value,
    #[serde(default)]
    props: Value,
    #[serde(default)]
    metadata: Value,
}

/// What `pw-dump` has told so far.
#[derive(Default)]
struct Dump(BTreeMap<u32, Object>);

/// A sound, and the number that `wpctl` knows it by. That number is used again
/// for others, the ID in the message is not.
struct Numbered(u32, Sound);

impl Dump {
    fn add(&mut self, json: &str) -> Result<(), serde_json::Error> {
        for object in serde_json::from_str::<Vec<Object>>(json)? {
            if object.info.is_null() && object.metadata.is_null() {
                self.0.remove(&object.id);
            } else {
                self.0.insert(object.id, object);
            }
        }
        Ok(())
    }

    /// Outputs and programs.
    fn sounds(&self) -> [Vec<Numbered>; 2] {
        let default = self.0.values().find(|o| o.props["metadata.name"] == "default");
        let entries = default.and_then(|o| o.metadata.as_array()).into_iter().flatten();
        let used =
            entries.into_iter().find(|e| e["key"] == "default.audio.sink").map(|e| &e["value"]["name"]);
        let (mut outputs, mut programs) = (Vec::new(), Vec::new());
        for object in self.0.values() {
            let props = &object.info["props"];
            let name = |keys: &[&str]| {
                let found = keys.iter().find_map(|k| props[*k].as_str().filter(|n| !n.trim().is_empty()));
                found.unwrap_or("?").chars().filter(|c| !c.is_control()).take(200).collect()
            };
            let (list, name) = match props["media.class"].as_str() {
                Some("Audio/Sink") => (&mut outputs, name(&["node.description", "node.nick", "node.name"])),
                Some("Stream/Output/Audio") => {
                    (&mut programs, name(&["application.name", "node.description", "node.name"]))
                }
                _ => continue,
            };
            let Some(volume) = object.info["params"]["Props"].as_array().and_then(|p| volume(p)) else {
                continue;
            };
            let serial = props["object.serial"].as_u64().unwrap_or(object.id.into());
            let active = used.is_some_and(|u| !u.is_null() && *u == props["node.name"]);
            list.push(Numbered(object.id, Sound { id: serial.to_string(), name, volume, active }));
        }
        [outputs, programs]
    }

    fn state(&self) -> State {
        let [outputs, programs] = self.sounds().map(|list| list.into_iter().map(|n| n.1).collect::<Vec<_>>());
        let volume = outputs.iter().find(|o| o.active).map(|o| o.volume);
        State { volume, audio: Audio { outputs, programs } }
    }
}

/// The scale people see is the cube root of the factor.
fn volume(params: &[Value]) -> Option<Volume> {
    let props = params.iter().find(|p| p["mute"].is_boolean())?;
    let channels = props["channelVolumes"].as_array().into_iter().flatten().filter_map(Value::as_f64);
    let factor = channels.reduce(f64::max).or(props["volume"].as_f64())?;
    let level = (factor.max(0.0).cbrt() * 100.0).round() / 100.0;
    Some(Volume { level, muted: props["mute"].as_bool()? })
}

async fn dump() -> Result<Dump, Failure> {
    let text = process::run_long(&["pw-dump", "--no-colors"], TIME, MAX_DUMP).await?;
    let mut dump = Dump::default();
    dump.add(&text).map_err(|e| Failure::failed(format!("pw-dump: {e}")))?;
    Ok(dump)
}

pub async fn list() -> Result<Audio, Failure> {
    Ok(dump().await?.state().audio)
}

pub async fn change_sound(id: &str, change: &VolumeChange) -> Result<Audio, Failure> {
    let found = dump().await?.sounds().into_iter().flatten().find(|n| n.1.id == id);
    let Numbered(number, _) = found.ok_or_else(|| Failure::not_found("this sound has ended"))?;
    change_of(&number.to_string(), change).await?;
    list().await
}

pub async fn use_output(id: &str) -> Result<Audio, Failure> {
    let [outputs, _] = dump().await?.sounds();
    let found = outputs.into_iter().find(|n| n.1.id == id);
    let Numbered(number, _) = found.ok_or_else(|| Failure::not_found("there is no such output"))?;
    wpctl(&["set-default", &number.to_string()]).await?;
    // The session manager needs a moment to do it.
    for _ in 0..10 {
        let audio = list().await?;
        if audio.outputs.iter().any(|o| o.id == id && o.active) {
            return Ok(audio);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(Failure::failed("the output was not changed"))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// Of the output in use.
    pub volume: Option<Volume>,
    pub audio: Audio,
}

/// Reports changes, with one `pw-dump` for everybody who listens.
#[derive(Default)]
pub struct Sounds(Arc<Mutex<Option<watch::Sender<Option<State>>>>>);

impl Sounds {
    /// `None` until the first answer.
    pub fn watch(&self) -> watch::Receiver<Option<State>> {
        let mut slot = self.0.lock().unwrap();
        if let Some(sender) = &*slot {
            return sender.subscribe();
        }
        let (sender, receiver) = watch::channel(None);
        *slot = Some(sender.clone());
        let slot = self.0.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = sender.closed() => {
                        // Somebody may have come between that and the lock.
                        let mut slot = slot.lock().unwrap();
                        if sender.receiver_count() == 0 {
                            *slot = None;
                            return;
                        }
                    }
                    () = follow(&sender) => tokio::time::sleep(AGAIN).await,
                }
            }
        });
        receiver
    }
}

/// Until PipeWire ends.
async fn follow(sender: &watch::Sender<Option<State>>) {
    let child = tokio::process::Command::new("pw-dump")
        .args(["--monitor", "--no-colors"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => return tracing::debug!("pw-dump: {e}"),
    };
    let mut lines = BufReader::new(child.stdout.take().expect("piped")).lines();
    let (mut dump, mut part) = (Dump::default(), String::new());
    while let Ok(Some(line)) = lines.next_line().await {
        part.push_str(&line);
        // Every report is a list whose end stands alone at the beginning.
        if line == "]" {
            if let Err(e) = dump.add(&part) {
                return tracing::debug!("pw-dump: {e}");
            }
            part.clear();
            let new = Some(dump.state());
            sender.send_if_modified(|old| {
                let changed = *old != new;
                *old = new;
                changed
            });
        } else if part.len() > MAX_DUMP {
            return;
        }
    }
}

/// Reads `Volume: 0.28 [MUTED]`.
fn parse(text: &str) -> Option<Volume> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let level = rest.split_whitespace().next()?.parse().ok()?;
    Some(Volume { level, muted: rest.contains("[MUTED]") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wpctl() {
        assert_eq!(parse("Volume: 0.28\n"), Some(Volume { level: 0.28, muted: false }));
        assert_eq!(parse("Volume: 1.00 [MUTED]\n"), Some(Volume { level: 1.0, muted: true }));
        assert_eq!(parse("error"), None);
    }

    const DUMP: &str = r#"[
      {"id": 39, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"}, "metadata": [
        {"subject": 0, "key": "default.audio.source", "value": {"name": "mic"}},
        {"subject": 0, "key": "default.audio.sink", "value": {"name": "hdmi"}}]},
      {"id": 53, "info": {"props": {"object.serial": 53, "media.class": "Audio/Sink", "node.name": "analog",
        "node.description": "Built-in"}, "params": {"Props": [{"volume": 1.0, "mute": true, "channelVolumes": [1.0, 1.0]}]}}},
      {"id": 67, "info": {"props": {"object.serial": 13271, "media.class": "Audio/Sink", "node.name": "hdmi",
        "node.description": " "}, "params": {"Props": [{"params": []}, {"volume": 1.0, "mute": false, "channelVolumes": [0.021952, 0.01]}]}}},
      {"id": 70, "info": {"props": {"object.serial": 99, "media.class": "Stream/Output/Audio", "node.name": "x",
        "application.name": "Fire\u0007fox"}, "params": {"Props": [{"volume": 0.125, "mute": false}]}}},
      {"id": 71, "info": {"props": {"media.class": "Audio/Source", "node.name": "mic"}}},
      {"id": 72, "info": {"props": {"media.class": "Audio/Sink", "node.name": "without a volume"}, "params": {}}}
    ]"#;

    #[test]
    fn reads_pipewire() {
        let mut dump = Dump::default();
        dump.add(DUMP).unwrap();
        let sound = |id: &str, name: &str, level, muted, active| Sound {
            id: id.into(),
            name: name.into(),
            volume: Volume { level, muted },
            active,
        };
        let state = dump.state();
        assert_eq!(
            state.audio.outputs,
            [sound("53", "Built-in", 1.0, true, false), sound("13271", "hdmi", 0.28, false, true),]
        );
        assert_eq!(state.audio.programs, [sound("99", "Firefox", 0.5, false, false)]);
        assert_eq!(state.volume, Some(Volume { level: 0.28, muted: false }));
        assert_eq!(dump.sounds()[1][0].0, 70);
        // What a running pw-dump adds later.
        dump.add(r#"[{"id": 67, "info": null}, {"id": 1000, "type": "new"}]"#).unwrap();
        let state = dump.state();
        assert_eq!((state.audio.outputs.len(), state.volume), (1, None));
        assert!(dump.add("[{").is_err());
    }
}
