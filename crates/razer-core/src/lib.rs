//! Talk to a Razer Huntsman Elite, Viper Ultimate and its dock without Synapse.
//!
//! The protocol knowledge (report format, command ids, per-device quirks) comes
//! from the OpenRazer project (GPL-2.0-or-later) and OpenRGB; this crate is
//! licensed the same way.

pub mod color;
pub mod commands;
pub mod config;
pub mod device;
pub mod effects;
pub mod error;
pub mod layout;
pub mod report;
pub mod transport;

pub use color::Rgb;
pub use device::{Battery, Device, DpiStages, Kind, Model};
pub use effects::{Effect, WaveDirection};
pub use error::{Error, Result};

/// Re-exported so front-ends do not need their own hidapi dependency.
pub use hidapi::HidApi;
