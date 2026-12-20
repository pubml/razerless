//! The TOML config file and applying a profile to the connected devices.

use crate::color::Rgb;
use crate::device::{self, DpiStages, Kind, Model};
use crate::effects::Effect;
use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Profile applied at start-up.
    #[serde(default = "default_profile_name")]
    pub active_profile: String,
    #[serde(default)]
    pub app: AppSettings,
    pub profiles: BTreeMap<String, Profile>,
}

fn default_profile_name() -> String {
    "default".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct AppSettings {
    /// Show a notification when the mouse battery drops to this percentage (0 = never).
    pub battery_notify_percent: u8,
    /// How often to look for reconnected devices and read the battery, in seconds.
    pub poll_seconds: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            battery_notify_percent: 15,
            poll_seconds: 5,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyboard: Option<KeyboardSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mouse: Option<MouseSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dock: Option<DockSettings>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KeyboardSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Effect>,
    /// Percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    /// Disables the Windows key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum DpiValue {
    Same(u16),
    Xy(u16, u16),
}

impl DpiValue {
    pub fn xy(&self) -> (u16, u16) {
        match *self {
            DpiValue::Same(v) => (v, v),
            DpiValue::Xy(x, y) => (x, y),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MouseSettings {
    /// Up to 5 stages; each is a number or [x, y].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dpi_stages: Option<Vec<DpiValue>>,
    /// 1-based stage selected when the profile is applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_stage: Option<u8>,
    /// 125, 500 or 1000.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polling_rate: Option<u16>,
    /// Seconds before sleeping, 60-900.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sleep_after: Option<u16>,
    /// Percent, 5-25.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_battery_warning: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Effect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DockSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Effect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    /// Fixed colour while the mouse charges; leave out for the default animation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charging_color: Option<Rgb>,
}

pub const EXAMPLE: &str = include_str!("../config.example.toml");

impl Config {
    /// Serialise for saving (comments from the original file are not kept).
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let text = format!(
            "# razerless configuration, written by the settings window.\n# See config.example.toml in the source for every option.\n\n{}",
            self.to_toml()?
        );
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Write then rename, so the tray app never reads a half-written file.
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn parse(text: &str) -> Result<Config, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Checks that do not need a device: names exist, effects fit the hardware, values in range.
    pub fn validate(&self) -> Result<(), String> {
        if !self.profiles.contains_key(&self.active_profile) {
            return Err(format!(
                "active_profile '{}' is not defined in [profiles]",
                self.active_profile
            ));
        }
        for (name, p) in &self.profiles {
            let ctx = |what: &str, e: String| format!("profile '{name}', {what}: {e}");
            if let Some(k) = &p.keyboard {
                if let Some(e) = &k.lighting {
                    check_effect(Model::HuntsmanElite, e).map_err(|e| ctx("keyboard", e))?;
                }
                check_pct(k.brightness, 0, 100).map_err(|e| ctx("keyboard brightness", e))?;
            }
            if let Some(m) = &p.mouse {
                if let Some(e) = &m.lighting {
                    check_effect(Model::ViperUltimateWired, e).map_err(|e| ctx("mouse", e))?;
                }
                check_pct(m.brightness, 0, 100).map_err(|e| ctx("mouse brightness", e))?;
                check_pct(m.low_battery_warning, 5, 25)
                    .map_err(|e| ctx("mouse low_battery_warning", e))?;
                if let Some(s) = m.sleep_after
                    && !(60..=900).contains(&s)
                {
                    return Err(ctx("mouse sleep_after", "must be 60-900 seconds".into()));
                }
                if let Some(hz) = m.polling_rate
                    && ![125, 500, 1000].contains(&hz)
                {
                    return Err(ctx("mouse polling_rate", "must be 125, 500 or 1000".into()));
                }
                if let Some(st) = m.stages() {
                    if st.stages.is_empty() || st.stages.len() > 5 {
                        return Err(ctx("mouse dpi_stages", "between 1 and 5 stages".into()));
                    }
                    if st.active < 1 || st.active as usize > st.stages.len() {
                        return Err(ctx(
                            "mouse active_stage",
                            format!("must be 1-{}", st.stages.len()),
                        ));
                    }
                    for (x, y) in &st.stages {
                        if !(100..=20000).contains(x) || !(100..=20000).contains(y) {
                            return Err(ctx("mouse dpi_stages", "values must be 100-20000".into()));
                        }
                    }
                } else if m.active_stage.is_some() {
                    return Err(ctx("mouse active_stage", "needs dpi_stages".into()));
                }
            }
            if let Some(d) = &p.dock {
                if let Some(e) = &d.lighting {
                    check_effect(Model::MouseDock, e).map_err(|e| ctx("dock", e))?;
                }
                check_pct(d.brightness, 0, 100).map_err(|e| ctx("dock brightness", e))?;
            }
        }
        Ok(())
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.get(name)
    }
}

impl MouseSettings {
    pub fn stages(&self) -> Option<DpiStages> {
        self.dpi_stages.as_ref().map(|v| DpiStages {
            active: self.active_stage.unwrap_or(1),
            stages: v.iter().map(DpiValue::xy).collect(),
        })
    }
}

fn check_pct(v: Option<u8>, min: u8, max: u8) -> Result<(), String> {
    match v {
        Some(p) if p < min || p > max => Err(format!("{p} is outside {min}-{max}")),
        _ => Ok(()),
    }
}

fn check_effect(model: Model, e: &Effect) -> Result<(), String> {
    if !model.supports(e) {
        return Err(format!(
            "the {} effect is not available on this device",
            e.name()
        ));
    }
    match e {
        Effect::Breathing { colors } | Effect::Starlight { colors, .. } if colors.len() > 2 => {
            Err("at most 2 colours".into())
        }
        Effect::Reactive { speed, .. } if !(1..=4).contains(speed) => {
            Err("reactive speed is 1-4".into())
        }
        Effect::Starlight { speed, .. } if !(1..=3).contains(speed) => {
            Err("starlight speed is 1-3".into())
        }
        Effect::Custom {
            base,
            underglow,
            keys,
        } => device::build_frame(*base, *underglow, keys)
            .map(|_| ())
            .map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

/// Default location: `%APPDATA%\razerless\config.toml` on Windows,
/// `$XDG_CONFIG_HOME/razerless/config.toml` (or `~/.config/...`) elsewhere.
pub fn default_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("razerless").join("config.toml"))
}

/// Result of applying one setting.
#[derive(Debug)]
pub struct Outcome {
    pub model: Model,
    pub setting: &'static str,
    pub result: Result<(), String>,
}

/// Apply `profile` to every connected device it covers. Never stops at the first error.
pub fn apply_profile(
    api: &mut hidapi::HidApi,
    profile: &Profile,
    only: Option<&[Model]>,
) -> Vec<Outcome> {
    let mut out = Vec::new();
    let models = match device::connected_models(api) {
        Ok(m) => m,
        Err(e) => {
            log::warn!("cannot enumerate devices: {e}");
            return out;
        }
    };
    for model in models {
        if only.is_some_and(|o| !o.contains(&model)) {
            continue;
        }
        let mut dev = match device::open(api, model) {
            Ok(d) => d,
            Err(e) => {
                out.push(Outcome {
                    model,
                    setting: "open",
                    result: Err(e.to_string()),
                });
                continue;
            }
        };
        let mut run = |setting: &'static str, r: Result<(), Error>| {
            out.push(Outcome {
                model,
                setting,
                result: r.map_err(|e| e.to_string()),
            });
        };
        match model.kind() {
            Kind::Keyboard => {
                if let Some(k) = &profile.keyboard {
                    if let Some(e) = &k.lighting {
                        run("lighting", dev.set_effect(e));
                    }
                    if let Some(b) = k.brightness {
                        run("brightness", dev.set_brightness(b));
                    }
                    if let Some(g) = k.game_mode {
                        run("game mode", dev.set_game_mode(g));
                    }
                }
            }
            Kind::Mouse => {
                if let Some(m) = &profile.mouse {
                    if let Some(s) = m.stages() {
                        run("DPI stages", dev.set_dpi_stages(&s));
                    }
                    if let Some(hz) = m.polling_rate {
                        run("polling rate", dev.set_polling_rate(hz));
                    }
                    if let Some(s) = m.sleep_after {
                        run("sleep timer", dev.set_idle_time(s));
                    }
                    if let Some(p) = m.low_battery_warning {
                        run("low-battery warning", dev.set_low_battery_threshold(p));
                    }
                    if let Some(e) = &m.lighting {
                        run("lighting", dev.set_effect(e));
                    }
                    if let Some(b) = m.brightness {
                        run("brightness", dev.set_brightness(b));
                    }
                }
                // Only when a colour is set: unticked means "leave it alone", like every
                // other setting. Not every dongle/dock combination accepts this command.
                if model == Model::ViperUltimateWireless
                    && let Some(colour) = profile.dock.as_ref().and_then(|d| d.charging_color)
                {
                    run(
                        "dock charging colour",
                        dev.set_charge_colour(Some(colour)).map_err(|e| match e {
                            Error::NotSupported => Error::InvalidValue(
                                "your dongle does not accept this command; untick 'Fixed colour' in the Dock tab".into(),
                            ),
                            other => other,
                        }),
                    );
                }
            }
            Kind::Dock => {
                if let Some(d) = &profile.dock {
                    if let Some(e) = &d.lighting {
                        run("lighting", dev.set_effect(e));
                    }
                    if let Some(b) = d.brightness {
                        run("brightness", dev.set_brightness(b));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_is_valid() {
        let cfg = Config::parse(EXAMPLE).unwrap();
        assert!(cfg.profiles.len() >= 2);
        let m = cfg.profile("default").unwrap().mouse.as_ref().unwrap();
        assert_eq!(m.stages().unwrap().stages[0], (400, 400));
    }

    #[test]
    fn roundtrip() {
        let cfg = Config::parse(EXAMPLE).unwrap();
        let text = cfg.to_toml().unwrap();
        assert_eq!(Config::parse(&text).unwrap(), cfg);
    }

    #[test]
    fn rejects_bad_values() {
        let bad = |s: &str| Config::parse(s).is_err();
        assert!(bad("active_profile = 'x'\n[profiles.default]"));
        assert!(bad("[profiles.default.mouse]\npolling_rate = 250"));
        assert!(bad(
            "[profiles.default.mouse]\nlighting = { effect = 'wave' }"
        ));
        assert!(bad(
            "[profiles.default.mouse]\ndpi_stages = [800]\nactive_stage = 2"
        ));
        assert!(bad(
            "[profiles.default.keyboard]\nlighting = { effect = 'custom', base = 'red', keys = { foo = 'blue' } }"
        ));
        assert!(bad("[profiles.default.keyboard]\ntypo = 1"));
        assert!(!bad(
            "[profiles.default.mouse]\ndpi_stages = [800, [1600, 1200]]\nactive_stage = 2"
        ));
    }
}
