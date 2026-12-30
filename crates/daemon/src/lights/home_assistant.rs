//! The lights of a Home Assistant, over its REST interface.

use std::io::Read;
use std::time::Duration;

use remoteanything_protocol::light::{Color, Light, LightChange, Secret};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Trouble;
use crate::error::Failure;
use crate::net;

const TIMEOUT: Duration = Duration::from_secs(4);
/// All states of a large home fit into it.
pub const MAX_ANSWER: usize = 8 * 1024 * 1024;
/// Marks their IDs, which could otherwise be those of other lights.
pub const PREFIX: &str = "ha:";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Without a path or a slash at the end.
    pub address: String,
    pub token: Secret,
}

impl Account {
    pub fn new(address: &str, token: &str) -> Result<Account, Failure> {
        let address = address.trim().trim_end_matches('/');
        let full = if address.contains("://") { address.to_string() } else { format!("http://{address}") };
        let wrong = || Failure::bad_request("the address must look like http://homeassistant.local:8123");
        let uri: ureq::http::Uri = full.parse().map_err(|_| wrong())?;
        let host = uri.host().filter(|h| !h.is_empty()).ok_or_else(wrong)?;
        let plain = matches!(uri.scheme_str(), Some("http" | "https")) && matches!(uri.path(), "" | "/");
        if !plain || uri.query().is_some() || uri.authority().is_some_and(|a| a.as_str().contains('@')) {
            return Err(wrong());
        }
        if uri.scheme_str() == Some("http") && !is_near(host) {
            return Err(Failure::bad_request(
                "the token would travel unprotected, so an address outside of the home needs https://",
            ));
        }
        let token = token.trim();
        if token.is_empty() || token.len() > 4096 || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Failure::bad_request("this is not a token of Home Assistant"));
        }
        Ok(Account { address: full, token: Secret(token.into()) })
    }

    /// Whether somebody else could stand at this address in a foreign network.
    pub fn only_at_home(&self) -> bool {
        let host = self.address.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_string));
        let ip = host.as_deref().and_then(ip_of);
        self.address.starts_with("http://") && !ip.is_some_and(|ip| ip.is_loopback())
    }
}

fn ip_of(host: &str) -> Option<std::net::IpAddr> {
    host.trim_matches(['[', ']']).parse().ok()
}

fn is_near(host: &str) -> bool {
    match ip_of(host) {
        Some(ip) => net::is_private(ip) && !net::is_tailscale(ip.to_canonical()),
        None => {
            !host.contains('.')
                || [".local", ".lan", ".home.arpa", ".internal"].iter().any(|e| host.ends_with(e))
        }
    }
}

/// One request. Problems never contain the token or what the server said.
async fn ask(account: &Account, path: &str, body: Option<Value>) -> Result<Vec<u8>, Trouble> {
    let (url, bearer) = (format!("{}{path}", account.address), format!("Bearer {}", account.token.0));
    let work = move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            // The token belongs to this address and to nobody else.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        let answer = match body {
            None => agent.get(url).header("Authorization", bearer).call(),
            Some(body) => agent
                .post(url)
                .header("Authorization", bearer)
                .header("Content-Type", "application/json")
                .send(body.to_string()),
        };
        let mut answer = answer.map_err(|_| Trouble::Away)?;
        match answer.status().as_u16() {
            200 | 201 => {}
            401 | 403 => return Err(Trouble::Token),
            _ => return Err(Trouble::Refused),
        }
        let mut bytes = Vec::new();
        let mut body = answer.body_mut().as_reader().take(MAX_ANSWER as u64 + 1);
        body.read_to_end(&mut bytes).map_err(|_| Trouble::Away)?;
        if bytes.len() > MAX_ANSWER { Err(Trouble::TooLong) } else { Ok(bytes) }
    };
    tokio::task::spawn_blocking(work).await.map_err(|_| Trouble::Away)?
}

/// One entity as Home Assistant tells it, and what is needed to change it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub light: Light,
    /// Kelvin of the warmest and the coldest white.
    range: Option<(f64, f64)>,
}

pub async fn lights(account: &Account) -> Result<Vec<Entity>, Trouble> {
    let bytes = ask(account, "/api/states", None).await?;
    let states: Vec<Value> = serde_json::from_slice(&bytes).map_err(|_| Trouble::Refused)?;
    Ok(states.iter().filter_map(entity).collect())
}

fn entity(state: &Value) -> Option<Entity> {
    let id = state["entity_id"].as_str()?;
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    if !id.strip_prefix("light.")?.bytes().all(plain) {
        return None;
    }
    let about = &state["attributes"];
    let modes: Vec<&str> =
        about["supported_color_modes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mode = about["color_mode"].as_str().unwrap_or_default();
    let colors = ["hs", "xy", "rgb", "rgbw", "rgbww"];
    let number = |name: &str| about[name].as_f64();
    let range = number("min_color_temp_kelvin").zip(number("max_color_temp_kelvin")).filter(|(a, b)| a < b);
    let has_temperature = modes.contains(&"color_temp") && range.is_some();
    let kelvin = number("color_temp_kelvin").filter(|_| mode == "color_temp").zip(range);
    let hs = about["hs_color"].as_array().filter(|_| colors.contains(&mode));
    let hs = hs.and_then(|hs| Some((hs.first()?.as_f64()?, hs.get(1)?.as_f64()?)));
    let on = state["state"] == "on";
    let light = Light {
        id: format!("{PREFIX}{id}"),
        name: about["friendly_name"]
            .as_str()
            .unwrap_or(id)
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect(),
        available: on || state["state"] == "off",
        on,
        level: number("brightness").map(|b| (b / 255.0).clamp(0.0, 1.0)),
        temperature: kelvin.map(|(k, (min, max))| ((k - min) / (max - min)).clamp(0.0, 1.0)),
        color: hs.map(|(h, s)| Color { hue: h.clamp(0.0, 360.0), saturation: (s / 100.0).clamp(0.0, 1.0) }),
        has_level: modes.iter().any(|m| *m != "onoff"),
        has_temperature,
        has_color: modes.iter().any(|m| colors.contains(m)),
    };
    Some(Entity { light, range })
}

/// Changes a light and returns how it is meant to be then: Home Assistant
/// answers before a slow light has done it.
pub async fn change(account: &Account, entity: &Entity, change: &LightChange) -> Result<Light, Trouble> {
    let Entity { light: now, range } = entity;
    let mut light = now.clone();
    let mut body = json!({"entity_id": now.id.strip_prefix(PREFIX).unwrap_or_default()});
    if change.on == Some(false) {
        ask(account, "/api/services/light/turn_off", Some(body)).await?;
        light.on = false;
        return Ok(light);
    }
    light.on = true;
    if let Some(level) = change.level.filter(|_| now.has_level) {
        // Zero would turn it off.
        body["brightness"] = json!((level * 255.0).round().max(1.0) as u32);
        light.level = Some(level);
    }
    if let (Some(share), Some((min, max))) = (change.temperature.filter(|_| now.has_temperature), range) {
        body["color_temp_kelvin"] = json!((min + share * (max - min)).round() as u32);
        (light.temperature, light.color) = (Some(share), None);
    }
    if let Some(color) = change.color.filter(|_| now.has_color) {
        body["hs_color"] = json!([color.hue, (color.saturation * 1000.0).round() / 10.0]);
        (light.temperature, light.color) = (None, Some(color));
    }
    ask(account, "/api/services/light/turn_on", Some(body)).await?;
    Ok(light)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let new = |a: &str| Account::new(a, "token").map(|a| a.address);
        assert_eq!(new("homeassistant.local:8123/").unwrap(), "http://homeassistant.local:8123");
        assert_eq!(new("https://home.example.org").unwrap(), "https://home.example.org");
        assert_eq!(new("http://192.168.7.9:8123").unwrap(), "http://192.168.7.9:8123");
        assert_eq!(new("https://100.100.1.1").unwrap(), "https://100.100.1.1");
        for bad in [
            "",
            "ftp://homeassistant",
            "http://a/b",
            "http://me:secret@homeassistant",
            "http://homeassistant?x",
            "http://home.example.org",
            "http://8.8.8.8",
            "http://100.100.1.1",
            "http://[::ffff:100.100.1.1]",
            "http://[fd7a:115c:a1e0::1]:8123",
        ] {
            assert!(new(bad).is_err(), "{bad}");
        }
        assert!(
            Account::new("homeassistant", "two\r\nlines").is_err()
                && Account::new("homeassistant", " ").is_err()
        );
        let away = |a: &str| Account::new(a, "token").unwrap().only_at_home();
        assert!(away("http://192.168.7.9") && away("homeassistant.local"));
        assert!(!away("https://192.168.7.9") && !away("http://127.0.0.1:1") && !away("https://100.100.1.1"));
    }

    #[test]
    fn entities() {
        let read = |state: &str, about: Value| {
            entity(&json!({"entity_id": "light.desk", "state": state, "attributes": about}))
        };
        let modes = json!(["color_temp", "hs"]);
        let white = json!({"friendly_name": "Desk", "supported_color_modes": modes, "color_mode": "color_temp",
            "brightness": 51, "color_temp_kelvin": 3500, "min_color_temp_kelvin": 2000, "max_color_temp_kelvin": 6500,
            "hs_color": [30.0, 40.0]});
        let light = read("on", white).unwrap().light;
        assert_eq!((light.id.as_str(), light.name.as_str(), light.on), ("ha:light.desk", "Desk", true));
        assert_eq!((light.level, light.color), (Some(0.2), None));
        assert!((light.temperature.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert!(light.has_level && light.has_temperature && light.has_color);
        let off = json!({"supported_color_modes": ["onoff"], "color_mode": null, "brightness": null});
        let off = read("off", off).unwrap().light;
        assert!(off.available && !off.on && !off.has_level && off.name == "light.desk");
        assert!(!read("unavailable", json!({"supported_color_modes": modes})).unwrap().light.available);
        assert!(entity(&json!({"entity_id": "switch.desk", "state": "on", "attributes": {}})).is_none());
        assert!(entity(&json!({"entity_id": "light.a/../b", "state": "on", "attributes": {"supported_color_modes": []}})).is_none());
    }
}
