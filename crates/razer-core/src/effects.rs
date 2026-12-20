//! Lighting effects, as they appear in the config file and on the command line.

use crate::color::Rgb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaveDirection {
    #[default]
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Lighting off.
    Off,
    Static {
        color: Rgb,
    },
    /// 0 colours = random, 1 = single, 2 = alternating pair.
    Breathing {
        #[serde(default)]
        colors: Vec<Rgb>,
    },
    /// Colour cycle.
    Spectrum,
    Wave {
        #[serde(default)]
        direction: WaveDirection,
    },
    /// Keys light up when pressed. Speed 1 (short) to 4 (long afterglow).
    Reactive {
        color: Rgb,
        #[serde(default = "default_speed")]
        speed: u8,
    },
    /// Random twinkling keys. 0 colours = random, 1 or 2 colours. Speed 1 (fast) to 3 (slow).
    Starlight {
        #[serde(default)]
        colors: Vec<Rgb>,
        #[serde(default = "default_speed")]
        speed: u8,
    },
    /// Keyboard only: per-key colours uploaded as a frame.
    /// `base` fills every key, `underglow` the side/wrist-rest strip,
    /// and `keys` overrides individual keys by name (see `razerctl keys`).
    Custom {
        base: Rgb,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        underglow: Option<Rgb>,
        #[serde(default)]
        keys: BTreeMap<String, Rgb>,
    },
}

fn default_speed() -> u8 {
    2
}

impl Effect {
    pub fn name(&self) -> &'static str {
        match self {
            Effect::Off => "off",
            Effect::Static { .. } => "static",
            Effect::Breathing { .. } => "breathing",
            Effect::Spectrum => "spectrum",
            Effect::Wave { .. } => "wave",
            Effect::Reactive { .. } => "reactive",
            Effect::Starlight { .. } => "starlight",
            Effect::Custom { .. } => "custom",
        }
    }
}
