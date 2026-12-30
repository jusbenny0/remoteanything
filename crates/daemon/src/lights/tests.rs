//! Lights that are only pretended, on loopback.

use remoteanything_protocol::light::Color;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::frames::{self, Key};
use super::*;

const KEY: &str = "0123456789abcdef";
const DEVICE: &str = "bf00000000000000test";

type Changes = Arc<Mutex<Vec<Value>>>;

struct Bulb {
    address: String,
    changes: Changes,
    task: JoinHandle<()>,
}

/// Takes one connection at a time and changes only with the right key.
async fn bulb(version: Version) -> Bulb {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let changes = Changes::default();
    let told = changes.clone();
    let task = tokio::spawn(async move {
        let mut points = json!({"20": false, "21": "white", "22": 1000, "23": 0, "24": "000003e803e8"});
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = serve(&mut stream, version, &mut points, &told).await;
        }
    });
    Bulb { address, changes, task }
}

async fn serve(stream: &mut TcpStream, version: Version, points: &mut Value, told: &Changes) -> Option<()> {
    let real: Key = *b"0123456789abcdef";
    let (mut key, mut bytes) = (real, Vec::new());
    let ours: Key = files::random();
    let mut theirs: Key = [0; 16];
    loop {
        let Some(frame) = frames::read(version, &key, &mut bytes).ok()? else {
            let mut part = [0; 1000];
            let n = stream.read(&mut part).await.ok().filter(|n| *n > 0)?;
            bytes.extend_from_slice(&part[..n]);
            continue;
        };
        let answers = match frame.command {
            frames::NEGOTIATE => {
                theirs = frame.content.try_into().ok()?;
                vec![(frames::NEGOTIATED, [&ours[..], &frames::sign(&real, &theirs)].concat())]
            }
            frames::NEGOTIATION_DONE => {
                assert_eq!(frame.content, frames::sign(&real, &ours));
                key = frames::session_key(version, &real, &theirs, &ours);
                continue;
            }
            frames::QUERY | frames::QUERY_NEW => vec![
                (frames::STATUS, json!({"dps": {"26": 0}}).to_string().into_bytes()),
                (frame.command, json!({ "dps": points }).to_string().into_bytes()),
            ],
            _ => {
                let mut asked: Value = serde_json::from_slice(&frame.content).ok()?;
                let change =
                    if version == Version::V33 { asked["dps"].take() } else { asked["data"]["dps"].take() };
                points.as_object_mut()?.extend(change.as_object()?.clone());
                told.lock().unwrap().push(change);
                vec![(frame.command, Vec::new())]
            }
        };
        for (command, text) in answers {
            stream.write_all(&frames::write(version, &key, 1, command, &text)).await.ok()?;
        }
    }
}

fn lights(dir: &tempfile::TempDir) -> Lights {
    // Any free port, so that nothing in the real network is heard.
    Lights { port: 0, ..Lights::load(dir.path()) }
}

fn new(address: &str, version: Option<Version>) -> NewLight {
    NewLight {
        name: "Lamp".into(),
        device: DEVICE.into(),
        key: Secret(KEY.into()),
        address: Some(address.into()),
        version: version.map(|v| v.name().into()),
    }
}

fn change(json: Value) -> LightChange {
    serde_json::from_value(json).unwrap()
}

#[tokio::test]
async fn a_light_is_added_and_controlled() {
    for version in Version::ALL {
        let dir = tempfile::tempdir().unwrap();
        let (all, bulb) = (lights(&dir), bulb(version).await);
        assert!(!all.any());
        all.add(new(&bulb.address, Some(version)), false).await.unwrap();
        let light = all.list(false).await.remove(0);
        assert!(light.available && !light.on && light.has_color && light.level == Some(1.0), "{light:?}");

        let on = all.set(&light.id, &change(json!({"on": true})), false).await.unwrap();
        assert!(on.available && on.on);
        let wanted = json!({"color": {"hue": 240, "saturation": 1}, "level": 0.5});
        let blue = all.set(&light.id, &change(wanted), false).await.unwrap();
        assert_eq!((blue.level, blue.color), (Some(0.5), Some(Color { hue: 240.0, saturation: 1.0 })));
        assert_eq!(all.list(false).await, [blue]);
        let sent = json!([{"20": true}, {"20": true, "21": "colour", "24": "00f003e801f4"}]);
        assert_eq!(json!(*bulb.changes.lock().unwrap()), sent, "{version:?}");

        // After a start of the agent it is found again, and then its power goes away.
        drop(all);
        let all = lights(&dir);
        assert!(all.list(false).await[0].available);
        bulb.task.abort();
        let _ = bulb.task.await;
        let gone = all.set(&light.id, &change(json!({"on": false})), false).await.unwrap();
        assert!(!gone.available && gone.name == "Lamp");
        let own = all.own(false).await;
        assert!(!own.lights[0].light.available && own.lights[0].problem.is_some());
        all.remove(&light.id).unwrap();
        assert!(!all.any() && all.remove(&light.id).is_err());
        assert_eq!(all.set(&light.id, &change(json!({"on": true})), false).await.unwrap_err(), unknown());
    }
}

#[tokio::test]
async fn the_version_is_found_out() {
    for version in Version::ALL {
        let dir = tempfile::tempdir().unwrap();
        let (all, bulb) = (lights(&dir), bulb(version).await);
        let bulb_there = NewLight { version: None, ..new(&bulb.address, None) };
        // Nothing is heard, so it asks in every language.
        tokio::time::timeout(Duration::from_secs(25), all.add(bulb_there, false)).await.unwrap().unwrap();
        assert_eq!(all.own(false).await.lights[0].version, version.name());
    }
}

#[tokio::test]
async fn keys_stay_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lights.json");
    let (all, bulb) = (lights(&dir), bulb(Version::V34).await);
    let wrong = "fedcba9876543210";
    let bad = NewLight { key: Secret(wrong.into()), ..new(&bulb.address, Some(Version::V34)) };
    let e = all.add(bad, false).await.unwrap_err();
    assert!(e.message.contains("key") && !e.message.contains(wrong), "{e}");
    assert!(!path.exists());

    all.add(new(&bulb.address, Some(Version::V34)), false).await.unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let own = all.own(false).await;
    assert!(!serde_json::to_string(&own).unwrap().contains(KEY));
    assert!(!format!("{:?}", all.stored).contains(KEY));

    // Paired anew: the same light with another name, and phones still know it.
    let again = NewLight { name: "Desk".into(), ..new(&bulb.address, Some(Version::V34)) };
    all.add(again, false).await.unwrap();
    let now = all.list(false).await;
    assert_eq!((now.len(), now[0].name.as_str(), &now[0].id), (1, "Desk", &own.lights[0].light.id));

    // A damaged file only turns the lights off, and nothing writes over it.
    let damaged = format!(r#"{{"tuya": "{KEY}"}}"#);
    std::fs::write(&path, &damaged).unwrap();
    let all = lights(&dir);
    let e = all.check().unwrap_err();
    assert!(e.message.contains("lights.json is damaged: line 1") && !e.message.contains(KEY), "{e}");
    assert!(!all.any() && all.list(false).await.is_empty());
    assert_eq!(all.add(new(&bulb.address, Some(Version::V34)), false).await.unwrap_err(), e);
    assert_eq!(all.remove("a").unwrap_err(), e);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
}

#[tokio::test]
async fn an_announcement_is_only_a_hint() {
    let dir = tempfile::tempdir().unwrap();
    let (all, bulb) = (lights(&dir), bulb(Version::V35).await);
    all.add(new(&bulb.address, Some(Version::V35)), false).await.unwrap();
    let id = all.list(false).await[0].id.clone();
    let place = |address: &str| Place { address: tuya::address(address).unwrap(), version: Version::V35 };

    // Somebody else says to be this light. It answers where it is, so nobody asks there.
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let elsewhere = other.local_addr().unwrap().to_string();
    all.lamps.lock().unwrap().clear();
    all.heard.note(DEVICE.into(), place(&elsewhere));
    assert!(all.set(&id, &change(json!({"on": true})), false).await.unwrap().available);
    assert_eq!(all.own(false).await.lights[0].address, bulb.address);
    assert!(tokio::time::timeout(Duration::from_millis(50), other.accept()).await.is_err());

    // It has moved: found where it was heard, and kept because it has the key.
    drop(other);
    let settle = |address: &str| all.stored.lock().unwrap().tuya[0].settle(place(address));
    settle(&elsewhere);
    all.lamps.lock().unwrap().clear();
    all.heard.note(DEVICE.into(), place(&bulb.address));
    assert!(all.set(&id, &change(json!({"on": false})), false).await.unwrap().available);
    assert!(std::fs::read_to_string(dir.path().join("lights.json")).unwrap().contains(&bulb.address));
}

#[tokio::test]
async fn a_quiet_connection_is_given_back() {
    let dir = tempfile::tempdir().unwrap();
    let (all, bulb) = (lights(&dir), bulb(Version::V35).await);
    all.add(new(&bulb.address, Some(Version::V35)), false).await.unwrap();
    assert!(all.list(false).await[0].available);
    // It serves one after the other, so another program is answered only once this one has left.
    let other = tempfile::tempdir().unwrap();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let other = lights(&other);
    let added = other.add(new(&bulb.address, Some(Version::V35)), false);
    tokio::time::timeout(Duration::from_secs(1), added).await.unwrap().unwrap();
}

#[tokio::test]
async fn silence_does_not_hold_anything_up() {
    let dir = tempfile::tempdir().unwrap();
    let (mut all, real) = (lights(&dir), bulb(Version::V35).await);
    all.add(new(&real.address, Some(Version::V35)), false).await.unwrap();
    // Takes connections and says nothing.
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = silent.local_addr().unwrap().to_string();
    all.stored.get_mut().unwrap().tuya[0].address = address;
    all.lamps.get_mut().unwrap().clear();
    let id = all.stored.get_mut().unwrap().tuya[0].id.clone();
    let started = Instant::now();
    let light = all.set(&id, &change(json!({"on": true})), false).await.unwrap();
    assert!(!light.available && started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    // It is not asked again at once.
    let started = Instant::now();
    assert!(!all.list(false).await[0].available && started.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn nothing_is_sent_in_a_foreign_network() {
    let dir = tempfile::tempdir().unwrap();
    let stored = json!({
        "tuya": [{"id": "a", "name": "Lamp", "device": DEVICE, "key": KEY, "address": "192.168.7.9", "version": "3.3"}],
        "home_assistant": {"address": "http://192.168.7.8:8123", "token": "token"}
    });
    std::fs::write(dir.path().join("lights.json"), stored.to_string()).unwrap();
    let own = lights(&dir).own(false).await;
    let abroad = Some(Trouble::Abroad.to_string());
    assert_eq!(own.lights[0].problem, abroad);
    assert_eq!(own.home_assistant.unwrap().problem, abroad);
}

/// Answers like Home Assistant to whoever has the token, and keeps what it was told to do.
async fn home() -> (String, Changes, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let changes = Changes::default();
    let told = changes.clone();
    let task = tokio::spawn(async move {
        let lamp = |id: &str, state: &str| {
            json!({"entity_id": id, "state": state, "attributes": {"friendly_name": id, "brightness": 255,
                "color_mode": "hs", "hs_color": [10, 100], "supported_color_modes": ["color_temp", "hs"],
                "min_color_temp_kelvin": 2000, "max_color_temp_kelvin": 6000}})
        };
        let states = json!([lamp("light.desk", "on"), lamp("light.hall", "unavailable"), {"entity_id": "sun.sun", "state": "x"}]);
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            while stream.read_line(&mut head).await.unwrap_or(0) > 2 {
                let last = head.lines().last().unwrap().to_lowercase();
                length = last.strip_prefix("content-length: ").map_or(length, |n| n.parse().unwrap());
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).await.unwrap();
            let path = head.split(' ').nth(1).unwrap_or_default();
            let (status, answer) = if !head.contains("Bearer good-token\r\n") {
                ("401 Unauthorized", json!({"message": "good-token is wanted"}))
            } else if path == "/api/states" {
                ("200 OK", states.clone())
            } else {
                told.lock().unwrap().push(json!([path, serde_json::from_slice::<Value>(&body).unwrap()]));
                ("200 OK", json!([]))
            };
            let answer = answer.to_string();
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
            let _ = stream.get_mut().write_all(answer.as_bytes()).await;
        }
    });
    (address, changes, task)
}

#[tokio::test]
async fn the_lights_of_home_assistant() {
    let dir = tempfile::tempdir().unwrap();
    let all = lights(&dir);
    let (address, changes, task) = home().await;
    let e = all.use_home_assistant(&address, &Secret("bad-token".into()), false).await.unwrap_err();
    assert!(
        e.message.contains("token") && !e.message.contains("bad-token") && !e.message.contains("good-token")
    );
    assert!(!all.any());
    all.use_home_assistant(&address, &Secret("good-token\n".into()), false).await.unwrap();
    let known = all.list(false).await;
    assert_eq!(
        known.iter().map(|l| (l.id.as_str(), l.available)).collect::<Vec<_>>(),
        [("ha:light.desk", true), ("ha:light.hall", false)]
    );

    let desk = async |json| all.set("ha:light.desk", &change(json), false).await.unwrap();
    assert!(!desk(json!({"on": false})).await.on);
    assert_eq!(desk(json!({"level": 0})).await.level, Some(0.0));
    let white = desk(json!({"temperature": 0.25, "level": 1})).await;
    assert_eq!((white.on, white.color, white.temperature), (true, None, Some(0.25)));
    desk(json!({"color": {"hue": 120, "saturation": 0.5}})).await;
    let id = "light.desk";
    let on = "/api/services/light/turn_on";
    let sent = json!([
        ["/api/services/light/turn_off", {"entity_id": id}],
        [on, {"entity_id": id, "brightness": 1}],
        [on, {"entity_id": id, "brightness": 255, "color_temp_kelvin": 3000}],
        [on, {"entity_id": id, "hs_color": [120.0, 50.0]}]
    ]);
    assert_eq!(json!(*changes.lock().unwrap()), sent);
    let hall = all.set("ha:light.hall", &change(json!({"on": true})), false).await.unwrap();
    assert!(!hall.available && changes.lock().unwrap().len() == 4);
    assert!(all.set("ha:light.none", &change(json!({"on": true})), false).await.is_err());

    task.abort();
    let _ = task.await;
    assert!(all.list(false).await.iter().all(|l| !l.available));
    let desk = all.set("ha:light.desk", &change(json!({"on": true})), false).await.unwrap();
    assert!(!desk.available && desk.name == "light.desk");
    // Nothing is known after a start, but somebody has to learn that it is away.
    let start = lights(&dir).list(false).await;
    assert_eq!((start.len(), start[0].name.as_str(), start[0].available), (1, "Home Assistant", false));
    all.forget_home_assistant().unwrap();
    assert!(
        !all.any()
            && !std::fs::read_to_string(dir.path().join("lights.json")).unwrap().contains("good-token")
    );
}

#[tokio::test]
async fn an_answer_that_never_ends_is_given_up() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        // The longest that is read, and one byte more. Both would be good otherwise.
        for length in [home_assistant::MAX_ANSWER, home_assistant::MAX_ANSWER + 1] {
            let mut stream = BufReader::new(listener.accept().await.unwrap().0);
            let mut head = String::new();
            while stream.read_line(&mut head).await.unwrap_or(0) > 2 {}
            let answer = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n[{}]", " ".repeat(length - 2));
            let _ = stream.get_mut().write_all(answer.as_bytes()).await;
        }
    });
    let account = Account::new(&address, "token").unwrap();
    assert_eq!(home_assistant::lights(&account).await, Ok(Vec::new()));
    assert_eq!(home_assistant::lights(&account).await, Err(Trouble::TooLong));
}

/// `TINYTUYA_PYTHON=venv/bin/python cargo test -p remoteanything-daemon somebody_else -- --ignored`
#[tokio::test]
#[ignore = "needs a Python with tinytuya, named in TINYTUYA_PYTHON"]
async fn somebody_else_understands_it() {
    let python = std::env::var_os("TINYTUYA_PYTHON").expect("TINYTUYA_PYTHON is not set");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/lights/bulb.py");
    for version in Version::ALL {
        let mut bulb = tokio::process::Command::new(&python)
            .args([script, version.name(), KEY])
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(bulb.stdout.take().unwrap()).lines();
        let port = lines.next_line().await.unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let all = lights(&dir);
        all.add(new(&format!("127.0.0.1:{port}"), Some(version)), false).await.unwrap();
        let id = all.list(false).await[0].id.clone();
        let steps = [
            (json!({"on": true}), json!({"20": true})),
            (json!({"level": 0.3}), json!({"20": true, "21": "white", "22": 300})),
            (json!({"temperature": 1}), json!({"20": true, "21": "white", "22": 300, "23": 1000})),
            (
                json!({"color": {"hue": 120, "saturation": 1}}),
                json!({"20": true, "21": "colour", "24": "007803e8012c"}),
            ),
            (json!({"on": false}), json!({"20": false})),
        ];
        for (wanted, sent) in steps {
            let light = all.set(&id, &change(wanted), false).await.unwrap();
            assert!(light.available, "{version:?} {light:?}");
            let line = lines.next_line().await.unwrap().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), sent, "{version:?}");
            assert_eq!(all.list(false).await, [light], "{version:?}");
        }
        let bad = NewLight {
            key: Secret("fedcba9876543210".into()),
            ..new(&format!("127.0.0.1:{port}"), Some(version))
        };
        assert!(all.add(bad, false).await.unwrap_err().message.contains("key"), "{version:?}");
    }
}
