//! Lights in the home that the computer can control.

use serde::{Deserialize, Serialize};

/// One light, the same for every maker. What it cannot do, or what does not
/// apply now, is left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Light {
    pub id: String,
    pub name: String,
    /// False while it has no power or cannot be reached. The rest is then what
    /// was known last.
    pub available: bool,
    #[serde(default)]
    pub on: bool,
    /// Brightness, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    /// 0 is the warmest white of this light and 1 the coldest. Missing while it
    /// shows a colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// Missing while it is white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default)]
    pub has_level: bool,
    #[serde(default)]
    pub has_temperature: bool,
    #[serde(default)]
    pub has_color: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Color {
    /// Angle on the colour wheel: 0 red, 120 green, 240 blue.
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 360)))]
    pub hue: f64,
    /// 0 is white, 1 the full colour.
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
    pub saturation: f64,
}

/// Everything is optional, but something has to be given. Whatever changes how
/// it shines also turns it on, unless `on` is false.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend(
    "anyOf" = [{"required": ["on"]}, {"required": ["level"]}, {"required": ["temperature"]}, {"required": ["color"]}],
    "not" = {"required": ["temperature", "color"]})))]
pub struct LightChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
    pub level: Option<f64>,
    /// Makes it white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl LightChange {
    pub fn validate(&self) -> Result<(), String> {
        if *self == LightChange::default() {
            return Err("nothing to change".into());
        }
        if self.temperature.is_some() && self.color.is_some() {
            return Err("use either temperature or color, not both".into());
        }
        let share = |v: Option<f64>| v.is_none_or(|v| (0.0..=1.0).contains(&v));
        if !share(self.level) || !share(self.temperature) || !share(self.color.map(|c| c.saturation)) {
            return Err("level, temperature and saturation must be between 0 and 1".into());
        }
        if self.color.is_some_and(|c| !(0.0..=360.0).contains(&c.hue)) {
            return Err("hue must be between 0 and 360".into());
        }
        Ok(())
    }
}

/// A key or token. It never shows up in anything that is printed for debugging.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("(secret)")
    }
}

/// What the person at the computer sees of the lights. It has no keys either.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lights {
    pub lights: Vec<OwnLight>,
    #[serde(default)]
    pub home_assistant: Option<HomeAssistant>,
}

/// A light that was added one by one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnLight {
    pub light: Light,
    /// ID given by the maker.
    pub device: String,
    pub address: String,
    /// Of the protocol it speaks.
    pub version: String,
    /// Why it is not available.
    #[serde(default)]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeAssistant {
    pub address: String,
    pub lights: Vec<Light>,
    #[serde(default)]
    pub problem: Option<String>,
}

/// A device that said in the network that it is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundLight {
    pub device: String,
    pub address: String,
    pub version: String,
    /// It was added already.
    #[serde(default)]
    pub known: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_checked() {
        let ok = |json: &str| serde_json::from_str::<LightChange>(json).unwrap().validate().is_ok();
        assert!(ok(r#"{"on":false}"#) && ok(r#"{"level":0}"#) && ok(r#"{"on":true,"temperature":1}"#));
        assert!(ok(r#"{"color":{"hue":360,"saturation":0.5},"level":1}"#));
        assert!(!ok("{}") && !ok(r#"{"level":1.1}"#) && !ok(r#"{"temperature":-0.1}"#));
        assert!(!ok(r#"{"color":{"hue":361,"saturation":1}}"#));
        assert!(!ok(r#"{"color":{"hue":1,"saturation":1},"temperature":1}"#));
    }

    #[test]
    fn a_secret_is_not_printed() {
        assert!(!format!("{:?}", Secret("0123456789abcdef".into())).contains("0123"));
    }
}
