//! Lights of the Tuya kind, sold under many names, spoken to directly in the
//! local network. Each has a key that its maker's cloud gave it when it was
//! paired with an app.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use remoteanything_protocol::handshake::same;
use remoteanything_protocol::light::{Color, Light, LightChange};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

use super::Trouble;
use super::frames::{self, Frame, Key, Version, sign};
use crate::{files, net};

pub const PORT: u16 = 6668;
/// Where they announce themselves every few seconds, since version 3.3.
pub const ANNOUNCE_PORT: u16 = 6667;
const CONNECT: Duration = Duration::from_millis(1500);
const ANSWER: Duration = Duration::from_millis(2500);
/// These lights take one connection only, so it is given back soon.
const IDLE: Duration = Duration::from_secs(2);
/// One that did not answer is left alone for this long, unless a person wants something from it.
const REST: Duration = Duration::from_secs(8);
/// More devices than any home has.
const MAX_HEARD: usize = 500;
/// Lights announce themselves about every five seconds, so one that stopped is gone.
const FORGOTTEN: Duration = Duration::from_secs(60);

/// Values by the number that the maker gave them.
type Points = Map<String, Value>;

const SWITCH: &str = "20";
const MODE: &str = "21";
const LEVEL: &str = "22";
const TEMPERATURE: &str = "23";
const COLOR: &str = "24";
/// Of a plug, and of old lights, which can only be switched here.
const OLD_SWITCH: &str = "1";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub address: SocketAddr,
    pub version: Version,
}

/// Reads an address without a name or port, as people know it.
pub fn address(text: &str) -> Option<SocketAddr> {
    let address = text.parse().or_else(|_| text.parse().map(|ip: IpAddr| SocketAddr::new(ip, PORT)));
    address.ok().filter(|a| net::is_private(a.ip()) || a.ip().is_loopback())
}

struct Connection {
    stream: TcpStream,
    bytes: Vec<u8>,
    version: Version,
    key: Key,
    number: u32,
}

impl Connection {
    async fn open(place: Place, key: &Key) -> Result<Connection, Trouble> {
        let stream = tokio::time::timeout(CONNECT, TcpStream::connect(place.address)).await;
        let stream = stream.map_err(|_| Trouble::Away)?.map_err(|_| Trouble::Away)?;
        let _ = stream.set_nodelay(true);
        let mut c = Connection { stream, bytes: Vec::new(), version: place.version, key: *key, number: 1 };
        if c.version == Version::V33 {
            return Ok(c);
        }
        // From here somebody is there, so silence means that the key is not good.
        let ours: Key = files::random();
        c.send(frames::NEGOTIATE, &ours).await.map_err(|_| Trouble::Key)?;
        let answer = loop {
            let frame = c.next().await.map_err(|_| Trouble::Key)?;
            if frame.command == frames::NEGOTIATED {
                break frame.content;
            }
        };
        let (theirs, proof) = answer.split_first_chunk::<16>().ok_or(Trouble::Key)?;
        let proof = proof.first_chunk::<32>().ok_or(Trouble::Key)?;
        if !same(proof, &sign(key, &ours)) {
            return Err(Trouble::Key);
        }
        c.send(frames::NEGOTIATION_DONE, &sign(key, theirs)).await?;
        c.key = frames::session_key(c.version, key, &ours, theirs);
        Ok(c)
    }

    async fn send(&mut self, command: u32, content: &[u8]) -> Result<(), Trouble> {
        let bytes = frames::write(self.version, &self.key, self.number, command, content);
        self.number += 1;
        self.stream.write_all(&bytes).await.map_err(|_| Trouble::Away)
    }

    async fn next(&mut self) -> Result<Frame, Trouble> {
        loop {
            match frames::read(self.version, &self.key, &mut self.bytes) {
                Ok(Some(frame)) => return Ok(frame),
                Ok(None) => {}
                Err(frames::Unreadable) => return Err(Trouble::Key),
            }
            let mut part = [0; 2048];
            match self.stream.read(&mut part).await {
                Ok(0) | Err(_) => return Err(Trouble::Away),
                Ok(n) => self.bytes.extend_from_slice(&part[..n]),
            }
        }
    }

    /// Everything the light tells about itself.
    async fn query(&mut self, device: &str) -> Result<Points, Trouble> {
        let command = if self.version == Version::V33 {
            let ask = json!({"gwId": device, "devId": device, "uid": device, "t": now().to_string()});
            self.send(frames::QUERY, ask.to_string().as_bytes()).await?;
            frames::QUERY
        } else {
            self.send(frames::QUERY_NEW, b"{}").await?;
            frames::QUERY_NEW
        };
        loop {
            let frame = self.next().await?;
            // Between them it may tell single values that have changed.
            if frame.command == command {
                return match points(&frame.content) {
                    Some(points) => Ok(points),
                    // Some answer only when they are asked for each value.
                    None => self.query_each(device).await,
                };
            }
        }
    }

    async fn query_each(&mut self, device: &str) -> Result<Points, Trouble> {
        let wanted: Points = [OLD_SWITCH, SWITCH, MODE, LEVEL, TEMPERATURE, COLOR]
            .map(|id| (id.to_string(), Value::Null))
            .into_iter()
            .collect();
        let ask = self.wrap(device, &wanted);
        self.send(frames::CONTROL_NEW, &ask).await?;
        loop {
            let frame = self.next().await?;
            if let Some(points) = points(&frame.content) {
                return Ok(points);
            }
            if frame.command == frames::CONTROL_NEW && frame.code != 0 {
                return Err(Trouble::Refused);
            }
        }
    }

    fn wrap(&self, device: &str, points: &Points) -> Vec<u8> {
        let text = if self.version == Version::V33 {
            json!({"devId": device, "uid": device, "t": now().to_string(), "dps": points})
        } else {
            json!({"protocol": 5, "t": now(), "data": {"dps": points}})
        };
        text.to_string().into_bytes()
    }

    async fn change(&mut self, device: &str, change: &Points) -> Result<(), Trouble> {
        let command = if self.version == Version::V33 { frames::CONTROL } else { frames::CONTROL_NEW };
        let text = self.wrap(device, change);
        self.send(command, &text).await?;
        loop {
            let frame = self.next().await?;
            if frame.command == command {
                return if frame.code == 0 { Ok(()) } else { Err(Trouble::Refused) };
            }
            // Some only tell what is new.
            let told = points(&frame.content).filter(|_| frame.command == frames::STATUS);
            if told.is_some_and(|told| change.iter().any(|(id, value)| told.get(id) == Some(value))) {
                return Ok(());
            }
        }
    }
}

fn now() -> u64 {
    files::unix_time()
}

fn points(content: &[u8]) -> Option<Points> {
    let mut all: Value = serde_json::from_slice(content).ok()?;
    let dps = match all.get_mut("dps") {
        Some(dps) => dps.take(),
        None => all.get_mut("data")?.get_mut("dps")?.take(),
    };
    match dps {
        Value::Object(points) => Some(points),
        _ => None,
    }
}

/// One light with its connection and what it said last.
#[derive(Default)]
pub struct Lamp(tokio::sync::Mutex<Live>);

#[derive(Default)]
struct Live {
    connection: Option<(Connection, Place, Key)>,
    points: Points,
    used: Option<Instant>,
    failed: Option<(Instant, Trouble)>,
}

/// What is needed to talk to a light, looked up each time because it may change.
pub struct Target {
    pub device: String,
    pub key: Key,
    /// Where it may be, first where it has answered before.
    pub places: Vec<Place>,
}

impl Lamp {
    /// Asks the light, but not one that has just failed to answer. `None` for
    /// the place if the light did not answer now.
    pub async fn look(self: &Arc<Self>, target: &Target) -> (Points, Result<Option<Place>, Trouble>) {
        let mut live = self.0.lock().await;
        if let Some((when, trouble)) = live.failed
            && when.elapsed() < REST
        {
            return (live.points.clone(), Err(trouble));
        }
        let result = live.work(target, None).await;
        self.rest_later(&live);
        (live.points.clone(), result.map(Some))
    }

    pub async fn change(
        self: &Arc<Self>,
        target: &Target,
        change: &LightChange,
    ) -> (Points, Result<Place, Trouble>) {
        let mut live = self.0.lock().await;
        let result = live.work(target, Some(change)).await;
        self.rest_later(&live);
        (live.points.clone(), result)
    }

    fn rest_later(self: &Arc<Self>, live: &Live) {
        if live.connection.is_none() {
            return;
        }
        let lamp = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(IDLE).await;
            let Some(lamp) = lamp.upgrade() else { return };
            let mut live = lamp.0.lock().await;
            if live.used.is_none_or(|used| used.elapsed() >= IDLE) {
                live.connection = None;
            }
        });
    }
}

impl Live {
    async fn work(&mut self, target: &Target, change: Option<&LightChange>) -> Result<Place, Trouble> {
        // Taken out, so that a connection in the middle of something is never used again.
        let open = self
            .connection
            .take()
            .filter(|(_, place, key)| *key == target.key && target.places.contains(place));
        let mut result = Err(Trouble::Away);
        if let Some((connection, place, _)) = open {
            result = self.talk(connection, false, place, target, change).await;
        }
        // The light may have closed a connection that was quiet, so it gets a new one.
        for place in &target.places {
            if result.is_ok() || result == Err(Trouble::Refused) {
                break;
            }
            let opened = tokio::time::timeout(ANSWER, Connection::open(*place, &target.key)).await;
            result = match opened.unwrap_or(Err(Trouble::Key)) {
                Ok(connection) => self.talk(connection, true, *place, target, change).await,
                Err(e) => Err(e),
            };
        }
        self.failed = result.as_ref().err().map(|e| (Instant::now(), *e));
        result
    }

    async fn talk(
        &mut self,
        mut connection: Connection,
        fresh: bool,
        place: Place,
        target: &Target,
        change: Option<&LightChange>,
    ) -> Result<Place, Trouble> {
        let work = async {
            // A colour contains the brightness, so a change starts from what is there,
            // which others may have changed since the last connection.
            if change.is_none() || fresh {
                self.points = connection.query(&target.device).await?;
            }
            if let Some(change) = change {
                let new = changed(&self.points, change);
                connection.change(&target.device, &new).await?;
                self.points.extend(new);
            }
            Ok(())
        };
        // One that takes a connection but is silent or ends it does not understand.
        let result: Result<(), Trouble> =
            tokio::time::timeout(ANSWER, work).await.unwrap_or(Err(Trouble::Key));
        result.map_err(|e| if e == Trouble::Away && fresh { Trouble::Key } else { e })?;
        self.used = Some(Instant::now());
        self.connection = Some((connection, place, target.key));
        Ok(place)
    }
}

/// The light as everybody else sees it.
pub fn light(id: &str, name: &str, available: bool, points: &Points) -> Light {
    let number = |id: &str| points.get(id).and_then(Value::as_f64).map(|v| (v / 1000.0).clamp(0.0, 1.0));
    let switch = points.get(SWITCH).or_else(|| points.get(OLD_SWITCH));
    let shining = points.get(COLOR).and_then(Value::as_str).and_then(hsv);
    let mode = points.get(MODE).and_then(Value::as_str);
    let colored = shining.filter(|_| mode == Some("colour"));
    Light {
        id: id.into(),
        name: name.into(),
        available,
        on: switch.and_then(Value::as_bool).unwrap_or(false),
        level: colored.map(|(_, level)| level).or_else(|| number(LEVEL)),
        temperature: number(TEMPERATURE).filter(|_| mode.is_none_or(|m| m == "white")),
        color: colored.map(|(color, _)| color),
        has_level: points.contains_key(LEVEL),
        has_temperature: points.contains_key(TEMPERATURE),
        has_color: points.contains_key(COLOR),
    }
}

/// What has to be sent for a change. What the light cannot do is left out.
fn changed(points: &Points, change: &LightChange) -> Points {
    let switch = if points.contains_key(SWITCH) { SWITCH } else { OLD_SWITCH };
    let mut new = Points::new();
    new.insert(switch.into(), json!(change.on != Some(false)));
    if change.on == Some(false) {
        return new;
    }
    let now = light("", "", true, points);
    let level = change.level.or(now.level).unwrap_or(1.0);
    let part = |share: f64, least: f64| (share * 1000.0).round().clamp(least, 1000.0) as u32;
    let color = change.color.or(now.color.filter(|_| change.temperature.is_none() && change.level.is_some()));
    if let Some(color) = color.filter(|_| now.has_color) {
        new.insert(MODE.into(), json!("colour"));
        let (hue, saturation) = (color.hue.round() as u32, part(color.saturation, 0.0));
        new.insert(COLOR.into(), json!(format!("{hue:04x}{saturation:04x}{:04x}", part(level, 10.0))));
    } else if (change.level.is_some() && now.has_level)
        || (change.temperature.is_some() && now.has_temperature)
    {
        if points.contains_key(MODE) {
            new.insert(MODE.into(), json!("white"));
        }
        if now.has_level {
            new.insert(LEVEL.into(), json!(part(level, 10.0)));
        }
        if let Some(temperature) = change.temperature.filter(|_| now.has_temperature) {
            new.insert(TEMPERATURE.into(), json!(part(temperature, 0.0)));
        }
    }
    new
}

/// Four digits each for the hue, the saturation and the brightness.
fn hsv(text: &str) -> Option<(Color, f64)> {
    if text.len() != 12 || !text.is_ascii() {
        return None;
    }
    let part = |at: usize| u32::from_str_radix(&text[at..at + 4], 16).ok().map(f64::from);
    let share = |v: f64| (v / 1000.0).clamp(0.0, 1.0);
    Some((Color { hue: part(0)?.min(360.0), saturation: share(part(4)?) }, share(part(8)?)))
}

/// Devices that announced themselves, by their ID. Anybody in the network can
/// say this, so it is only a hint where to look.
#[derive(Clone, Default)]
pub struct Heard(Arc<Mutex<HashMap<String, (Place, Instant)>>>);

impl Heard {
    pub fn note(&self, device: String, place: Place) {
        let mut all = self.0.lock().unwrap();
        if all.len() >= MAX_HEARD && !all.contains_key(&device) {
            let oldest = all.iter().min_by_key(|(_, (_, when))| *when).map(|(device, _)| device.clone());
            oldest.map(|device| all.remove(&device));
        }
        all.insert(device, (place, Instant::now()));
    }

    pub fn get(&self, device: &str) -> Option<Place> {
        let all = self.0.lock().unwrap();
        all.get(device).filter(|(_, when)| when.elapsed() < FORGOTTEN).map(|(place, _)| *place)
    }

    pub fn all(&self) -> Vec<(String, Place)> {
        let mut all = self.0.lock().unwrap();
        all.retain(|_, (_, when)| when.elapsed() < FORGOTTEN);
        all.iter().map(|(device, (place, _))| (device.clone(), *place)).collect()
    }
}

/// Hears announcements until it is dropped. It sends nothing.
pub async fn listen(port: u16, heard: Heard) -> std::io::Result<()> {
    let socket = shared(port)?;
    let mut packet = [0; 2048];
    loop {
        let (length, from) = socket.recv_from(&mut packet).await?;
        let Some((device, version)) = announced(&packet[..length]) else { continue };
        // The address in the packet is what somebody says, this one is where it came from.
        let ip = from.ip().to_canonical();
        if !net::is_private(ip) && !ip.is_loopback() {
            continue;
        }
        heard.note(device, Place { address: SocketAddr::new(ip, PORT), version });
    }
}

fn announced(packet: &[u8]) -> Option<(String, Version)> {
    let said: Value = serde_json::from_slice(&frames::announcement(packet)?).ok()?;
    let device = said["gwId"].as_str().filter(|id| is_device(id))?;
    Some((device.into(), Version::parse(said["version"].as_str()?)?))
}

pub fn is_device(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Other programs at home, such as Home Assistant, listen on the same port.
fn shared(port: u16) -> std::io::Result<UdpSocket> {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, bind, socket_with, sockopt};
    let flags = SocketFlags::NONBLOCK | SocketFlags::CLOEXEC;
    let socket = socket_with(AddressFamily::INET, SocketType::DGRAM, flags, None)?;
    sockopt::set_socket_reuseaddr(&socket, true)?;
    bind(&socket, &SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))?;
    UdpSocket::from_std(socket.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulb(mode: &str) -> Points {
        let all = json!({"20": true, "21": mode, "22": 500, "23": 0, "24": "007803e800c8", "26": 0});
        all.as_object().unwrap().clone()
    }

    fn change(json: Value) -> LightChange {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn what_a_light_says() {
        let white = light("a", "Lamp", true, &bulb("white"));
        assert_eq!(
            (white.on, white.level, white.temperature, white.color),
            (true, Some(0.5), Some(0.0), None)
        );
        let green = light("a", "Lamp", true, &bulb("colour"));
        assert_eq!((green.level, green.temperature), (Some(0.2), None));
        assert_eq!(green.color, Some(Color { hue: 120.0, saturation: 1.0 }));
        let scene = light("a", "Lamp", true, &bulb("scene"));
        assert_eq!((scene.level, scene.temperature, scene.color), (Some(0.5), None, None));
        let plug = light("a", "Plug", true, json!({"1": true, "9": 0}).as_object().unwrap());
        assert!(plug.on && !plug.has_level && !plug.has_color && plug.level.is_none());
        let odd = json!({"20": "yes", "21": 4, "22": "x", "24": "č".repeat(6)});
        assert!(!light("a", "Odd", true, odd.as_object().unwrap()).on);
    }

    #[test]
    fn what_a_change_sends() {
        let sent = |mode: &str, wanted: Value| Value::Object(changed(&bulb(mode), &change(wanted)));
        assert_eq!(sent("white", json!({"on": false, "level": 1})), json!({"20": false}));
        assert_eq!(sent("colour", json!({"on": true})), json!({"20": true}));
        assert_eq!(sent("white", json!({"level": 0})), json!({"20": true, "21": "white", "22": 10}));
        // The colour stays, only its brightness changes.
        let dim = json!({"20": true, "21": "colour", "24": "007803e80064"});
        assert_eq!(sent("colour", json!({"level": 0.1})), dim);
        // The brightness stays, whatever it was in.
        let red = json!({"20": true, "21": "colour", "24": "000001f401f4"});
        assert_eq!(sent("white", json!({"color": {"hue": 0, "saturation": 0.5}})), red);
        let cold = json!({"20": true, "21": "white", "22": 200, "23": 1000});
        assert_eq!(sent("colour", json!({"temperature": 1})), cold);
        let plug = json!({"1": false});
        let plug = changed(plug.as_object().unwrap(), &change(json!({"level": 1})));
        assert_eq!(Value::Object(plug), json!({"1": true}));
    }

    #[test]
    fn only_addresses_at_home() {
        assert_eq!(address("192.168.7.9").unwrap().to_string(), "192.168.7.9:6668");
        assert_eq!(address("127.0.0.1:5").unwrap().port(), 5);
        assert!(address("192.0.2.1").is_none() && address("lamp").is_none() && address("8.8.8.8").is_none());
    }

    #[test]
    fn only_the_newest_announcements_are_kept() {
        let heard = Heard::default();
        let place = Place { address: address("192.168.7.9").unwrap(), version: Version::V35 };
        for number in 0..=MAX_HEARD {
            heard.note(format!("device{number}"), place);
        }
        assert_eq!(heard.all().len(), MAX_HEARD);
        assert!(heard.get("device0").is_none() && heard.get("device500").is_some());
        let long_ago = Instant::now().checked_sub(FORGOTTEN).unwrap();
        heard.0.lock().unwrap().values_mut().for_each(|(_, when)| *when = long_ago);
        assert!(heard.get("device500").is_none() && heard.all().is_empty());
    }

    #[tokio::test]
    async fn an_announcement_is_heard() {
        let port = UdpSocket::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
        let heard = Heard::default();
        let listening = [listen(port, heard.clone()), listen(port, Heard::default())].map(tokio::spawn);
        let from = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        from.set_broadcast(true).unwrap();
        // Everybody who listens hears it, like at home.
        let everybody = ("127.255.255.255", port);
        let said = br#"{"ip":"8.8.8.8","gwId":"bf00000000000000test","version":"3.3"}"#;
        let packet = frames::write(Version::V33, &frames::ANNOUNCE_KEY, 0, 19, said);
        for _ in 0..100 {
            from.send_to(b"noise", everybody).await.unwrap();
            from.send_to(&packet, everybody).await.unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
            if let Some(place) = heard.get("bf00000000000000test") {
                assert_eq!(place.address.to_string(), "127.0.0.1:6668");
                listening.iter().for_each(|l| assert!(!l.is_finished()));
                return;
            }
        }
        panic!("nothing was heard");
    }
}
