//! Supported models, discovery and the high-level device API.

use crate::color::Rgb;
use crate::commands::{self as cmd, led};
use crate::effects::{Effect, WaveDirection};
use crate::error::{Error, Result};
use crate::layout;
use crate::report::{Report, store};
use crate::transport::{HidTransport, Transport};
use std::time::Duration;

pub const RAZER_VID: u16 = 0x1532;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Model {
    HuntsmanElite,
    ViperUltimateWired,
    ViperUltimateWireless,
    MouseDock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Mouse,
    Dock,
}

pub struct ModelInfo {
    pub model: Model,
    pub pid: u16,
    pub name: &'static str,
    pub kind: Kind,
    /// Preferred HID interface / collection carrying the control reports
    /// (values used by OpenRGB on Windows).
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub wait: Duration,
    /// LED id the lighting commands target.
    pub led: u8,
    /// Storage flag for lighting effects and brightness. The Huntsman Elite
    /// silently ignores VARSTORE (confirmed with `razerctl keyboard diagnose`)
    /// and only reacts to NOSTORE, as OpenRGB sends it.
    pub lighting_storage: u8,
}

pub const MODELS: &[ModelInfo] = &[
    ModelInfo {
        model: Model::HuntsmanElite,
        pid: 0x0226,
        name: "Razer Huntsman Elite",
        kind: Kind::Keyboard,
        interface: 2,
        usage_page: 0x01,
        usage: 0x02,
        wait: Duration::from_millis(1),
        led: led::BACKLIGHT,
        lighting_storage: store::NOSTORE,
    },
    ModelInfo {
        model: Model::ViperUltimateWired,
        pid: 0x007A,
        name: "Razer Viper Ultimate (wired)",
        kind: Kind::Mouse,
        interface: 0,
        usage_page: 0x01,
        usage: 0x02,
        wait: Duration::from_millis(60),
        led: led::LOGO,
        lighting_storage: store::VARSTORE,
    },
    ModelInfo {
        model: Model::ViperUltimateWireless,
        pid: 0x007B,
        name: "Razer Viper Ultimate (wireless)",
        kind: Kind::Mouse,
        interface: 0,
        usage_page: 0x01,
        usage: 0x02,
        wait: Duration::from_millis(60),
        led: led::LOGO,
        lighting_storage: store::VARSTORE,
    },
    ModelInfo {
        model: Model::MouseDock,
        pid: 0x007E,
        name: "Razer Mouse Dock",
        kind: Kind::Dock,
        interface: 0,
        usage_page: 0x01,
        usage: 0x02,
        wait: Duration::from_millis(31),
        led: led::ZERO,
        lighting_storage: store::VARSTORE,
    },
];

impl Model {
    pub fn info(self) -> &'static ModelInfo {
        MODELS
            .iter()
            .find(|m| m.model == self)
            .expect("every model has info")
    }
    pub fn from_pid(pid: u16) -> Option<Model> {
        MODELS.iter().find(|m| m.pid == pid).map(|m| m.model)
    }
    pub fn kind(self) -> Kind {
        self.info().kind
    }
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// Which lighting effects the hardware offers.
    pub fn supports(self, effect: &Effect) -> bool {
        use Effect::*;
        match self.kind() {
            Kind::Keyboard => true,
            Kind::Mouse => matches!(
                effect,
                Off | Static { .. } | Breathing { .. } | Spectrum | Reactive { .. }
            ),
            Kind::Dock => matches!(effect, Off | Static { .. } | Breathing { .. } | Spectrum),
        }
    }
}

/// One HID collection found during enumeration.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub model: Model,
    pub path: std::ffi::CString,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
}

impl Candidate {
    fn preference(&self) -> u8 {
        let info = self.model.info();
        let iface = self.interface == info.interface;
        let usage = self.usage_page == info.usage_page && self.usage == info.usage;
        match (iface, usage) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        }
    }
}

/// List every HID collection belonging to a supported model, best candidates first.
pub fn enumerate(api: &mut hidapi::HidApi) -> Result<Vec<Candidate>> {
    api.refresh_devices()?;
    let mut out: Vec<Candidate> = api
        .device_list()
        .filter(|d| d.vendor_id() == RAZER_VID)
        .filter_map(|d| {
            Model::from_pid(d.product_id()).map(|model| Candidate {
                model,
                path: d.path().to_owned(),
                interface: d.interface_number(),
                usage_page: d.usage_page(),
                usage: d.usage(),
            })
        })
        .collect();
    out.sort_by_key(|c| (c.model, c.preference()));
    Ok(out)
}

/// Open the first collection of `model` that answers a firmware query.
/// Open one specific collection, without probing or resetting anything (diagnostics).
pub fn open_candidate(api: &hidapi::HidApi, c: &Candidate) -> Result<Device> {
    let dev = api.open_path(&c.path)?;
    Ok(Device::new(
        c.model,
        Box::new(HidTransport::new(dev, c.model.info().wait)),
    ))
}

pub fn open(api: &mut hidapi::HidApi, model: Model) -> Result<Device> {
    let candidates: Vec<_> = enumerate(api)?
        .into_iter()
        .filter(|c| c.model == model)
        .collect();
    if candidates.is_empty() {
        return Err(Error::NotConnected(model.name()));
    }
    let mut last = None;
    for c in candidates {
        match api.open_path(&c.path) {
            Ok(dev) => {
                let mut device =
                    Device::new(model, Box::new(HidTransport::new(dev, model.info().wait)));
                match device.firmware() {
                    Ok(_) => {
                        log::debug!(
                            "{}: using interface {} usage {:#x}/{:#x}",
                            model.name(),
                            c.interface,
                            c.usage_page,
                            c.usage
                        );
                        if model.kind() == Kind::Keyboard {
                            // Synapse can leave the keyboard in driver mode, where only
                            // software-sent frames show and built-in effects do nothing.
                            // OpenRazer resets this the same way when it finds the device.
                            if let Err(e) = device.set_device_mode(0x00) {
                                log::warn!("{}: could not reset device mode: {e}", model.name());
                            }
                        }
                        return Ok(device);
                    }
                    Err(e) => {
                        log::debug!(
                            "{}: interface {} did not answer: {e}",
                            model.name(),
                            c.interface
                        );
                        last = Some(e);
                    }
                }
            }
            Err(e) => {
                log::debug!(
                    "{}: cannot open interface {}: {e}",
                    model.name(),
                    c.interface
                );
                last = Some(e.into());
            }
        }
    }
    Err(last.unwrap_or(Error::NotConnected(model.name())))
}

/// Which supported models are plugged in right now.
pub fn connected_models(api: &mut hidapi::HidApi) -> Result<Vec<Model>> {
    let mut models: Vec<Model> = enumerate(api)?.into_iter().map(|c| c.model).collect();
    models.dedup();
    Ok(models)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DpiStages {
    /// 1-based.
    pub active: u8,
    pub stages: Vec<(u16, u16)>,
}

pub struct Device {
    model: Model,
    transport: Box<dyn Transport>,
    /// Override for the lighting LED id (for testing alternative ids).
    led_override: Option<u8>,
}

impl Device {
    pub fn new(model: Model, transport: Box<dyn Transport>) -> Self {
        Device {
            model,
            transport,
            led_override: None,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    pub fn set_led_override(&mut self, led: Option<u8>) {
        self.led_override = led;
    }

    fn led(&self) -> u8 {
        self.led_override.unwrap_or(self.model.info().led)
    }

    /// Send any report as-is (diagnostics).
    pub fn send_raw(&mut self, r: Report) -> Result<Report> {
        self.send(r)
    }

    fn send(&mut self, r: Report) -> Result<Report> {
        log::trace!("-> {r:?}");
        let resp = self.transport.exchange(&r)?;
        log::trace!("<- {resp:?}");
        Ok(resp)
    }

    fn require(&self, kind: Kind, what: &str) -> Result<()> {
        if self.model.kind() == kind {
            Ok(())
        } else {
            Err(Error::InvalidValue(format!(
                "{what} is not available on {}",
                self.model.name()
            )))
        }
    }

    // ------------------------------------------------------------ general

    pub fn firmware(&mut self) -> Result<String> {
        let r = self.send(cmd::get_firmware())?;
        Ok(format!("v{}.{}", r.args()[0], r.args()[1]))
    }

    pub fn serial(&mut self) -> Result<String> {
        let r = self.send(cmd::get_serial())?;
        let raw = &r.args()[..22];
        Ok(raw
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| b as char)
            .collect::<String>()
            .trim()
            .to_string())
    }

    /// 0x00 = normal, 0x03 = driver mode.
    pub fn device_mode(&mut self) -> Result<u8> {
        Ok(self.send(cmd::get_device_mode())?.args()[0])
    }

    pub fn set_device_mode(&mut self, mode: u8) -> Result<()> {
        self.send(cmd::set_device_mode(mode)).map(|_| ())
    }

    // ----------------------------------------------------------- lighting

    pub fn set_effect(&mut self, effect: &Effect) -> Result<()> {
        if !self.model.supports(effect) {
            return Err(Error::InvalidValue(format!(
                "the {} effect is not available on {}",
                effect.name(),
                self.model.name()
            )));
        }
        let id = self.led();
        let check_colours = |n: usize, max: usize| {
            if n > max {
                Err(Error::InvalidValue(format!(
                    "at most {max} colours for this effect"
                )))
            } else {
                Ok(())
            }
        };
        let report = match effect {
            Effect::Off => cmd::ext_none(id),
            Effect::Static { color } => cmd::ext_static(id, *color),
            Effect::Spectrum => cmd::ext_spectrum(id),
            Effect::Breathing { colors } => {
                check_colours(colors.len(), 2)?;
                match colors.as_slice() {
                    [] => cmd::ext_breathing_random(id),
                    [a] => cmd::ext_breathing_single(id, *a),
                    [a, b, ..] => cmd::ext_breathing_dual(id, *a, *b),
                }
            }
            Effect::Wave { direction } => {
                // Huntsman Elite takes 0x01 for left-to-right and 0x00 for right-to-left.
                let d = match direction {
                    WaveDirection::LeftToRight => 0x01,
                    WaveDirection::RightToLeft => 0x00,
                };
                cmd::ext_wave(id, d)
            }
            Effect::Reactive { color, speed } => cmd::ext_reactive(id, *speed, *color),
            Effect::Starlight { colors, speed } => {
                check_colours(colors.len(), 2)?;
                match colors.as_slice() {
                    [] => cmd::ext_starlight_random(id, *speed),
                    [a] => cmd::ext_starlight_single(id, *speed, *a),
                    [a, b, ..] => cmd::ext_starlight_dual(id, *speed, *a, *b),
                }
            }
            Effect::Custom {
                base,
                underglow,
                keys,
            } => {
                let frame = build_frame(*base, *underglow, keys)?;
                return self.set_custom_frame(&frame);
            }
        };
        let report = report.arg(0, self.model.info().lighting_storage);
        match self.send(report.clone()) {
            Err(e) if self.can_fall_back(&e) => {
                let alt = self.fall_back_led();
                self.send(report.arg(1, alt)).map(|_| ())
            }
            // OpenRazer sends effects with VARSTORE, OpenRGB with NOSTORE.
            Err(Error::NotSupported | Error::Rejected(_))
                if report.args()[0] == crate::report::store::VARSTORE =>
            {
                log::info!(
                    "{}: effect refused with VARSTORE, retrying with NOSTORE",
                    self.model.name()
                );
                self.send(report.arg(0, crate::report::store::NOSTORE))
                    .map(|_| ())
            }
            r => r.map(|_| ()),
        }
    }

    /// OpenRazer drives the Viper Ultimate's logo as LED 0x04, OpenRGB as 0x05.
    /// If the first is refused, switch to the other for the rest of this session.
    fn can_fall_back(&self, e: &Error) -> bool {
        self.model.kind() == Kind::Mouse
            && self.led_override.is_none()
            && matches!(e, Error::NotSupported | Error::Rejected(_))
    }

    fn fall_back_led(&mut self) -> u8 {
        log::info!(
            "{}: LED {:#04x} refused, trying {:#04x}",
            self.model.name(),
            led::LOGO,
            led::BACKLIGHT
        );
        self.led_override = Some(led::BACKLIGHT);
        led::BACKLIGHT
    }

    /// Brightness in percent (0..=100).
    pub fn set_brightness(&mut self, percent: u8) -> Result<()> {
        let raw = ((percent.min(100) as u16 * 255 + 50) / 100) as u8;
        let id = self.led();
        let storage = self.model.info().lighting_storage;
        match self.send(cmd::ext_set_brightness(id, raw).arg(0, storage)) {
            Err(e) if self.can_fall_back(&e) => {
                let alt = self.fall_back_led();
                self.send(cmd::ext_set_brightness(alt, raw).arg(0, storage))
                    .map(|_| ())
            }
            r => r.map(|_| ()),
        }
    }

    pub fn brightness(&mut self) -> Result<u8> {
        if self.model.kind() == Kind::Dock {
            // The dock does not report its brightness.
            return Err(Error::NotSupported);
        }
        let id = self.led();
        let r = self.send(cmd::ext_get_brightness(id))?;
        Ok(((r.args()[2] as u16 * 100 + 127) / 255) as u8)
    }

    /// Upload a full frame (rows x cols) and display it.
    pub fn set_custom_frame(&mut self, frame: &[Vec<Rgb>]) -> Result<()> {
        for (row, cols) in frame.iter().enumerate() {
            self.send(cmd::ext_set_frame_row(row as u8, 0, cols))?;
        }
        self.send(cmd::ext_custom_frame_mode()).map(|_| ())
    }

    // ----------------------------------------------------------- keyboard

    /// Game mode: disables the Windows key and lights the game-mode LED.
    pub fn set_game_mode(&mut self, on: bool) -> Result<()> {
        self.require(Kind::Keyboard, "game mode")?;
        self.send(cmd::set_led_state(led::GAME, on)).map(|_| ())
    }

    pub fn game_mode(&mut self) -> Result<bool> {
        self.require(Kind::Keyboard, "game mode")?;
        let r = self.send(cmd::get_led_state(led::GAME))?;
        Ok(r.args()[2] != 0)
    }

    // -------------------------------------------------------------- mouse

    pub fn dpi(&mut self) -> Result<(u16, u16)> {
        self.require(Kind::Mouse, "DPI")?;
        let r = self.send(cmd::get_dpi())?;
        let a = r.args();
        Ok((
            u16::from_be_bytes([a[1], a[2]]),
            u16::from_be_bytes([a[3], a[4]]),
        ))
    }

    pub fn set_dpi(&mut self, x: u16, y: u16) -> Result<()> {
        self.require(Kind::Mouse, "DPI")?;
        check_dpi(x)?;
        check_dpi(y)?;
        self.send(cmd::set_dpi(x, y)).map(|_| ())
    }

    pub fn dpi_stages(&mut self) -> Result<DpiStages> {
        self.require(Kind::Mouse, "DPI stages")?;
        let r = self.send(cmd::get_dpi_stages())?;
        Ok(parse_dpi_stages(&r))
    }

    pub fn set_dpi_stages(&mut self, stages: &DpiStages) -> Result<()> {
        self.require(Kind::Mouse, "DPI stages")?;
        if stages.stages.is_empty() || stages.stages.len() > 5 {
            return Err(Error::InvalidValue("between 1 and 5 DPI stages".into()));
        }
        if stages.active < 1 || stages.active as usize > stages.stages.len() {
            return Err(Error::InvalidValue(format!(
                "active stage must be between 1 and {}",
                stages.stages.len()
            )));
        }
        for &(x, y) in &stages.stages {
            check_dpi(x)?;
            check_dpi(y)?;
        }
        self.send(cmd::set_dpi_stages(stages.active, &stages.stages))?;
        // Also apply the active stage's DPI right away.
        let (x, y) = stages.stages[stages.active as usize - 1];
        self.send(cmd::set_dpi(x, y)).map(|_| ())
    }

    pub fn polling_rate(&mut self) -> Result<u16> {
        self.require(Kind::Mouse, "polling rate")?;
        let r = self.send(cmd::get_polling_rate())?;
        cmd::decode_polling_rate(r.args()[0]).ok_or(Error::BadResponse("unknown polling rate code"))
    }

    pub fn set_polling_rate(&mut self, hz: u16) -> Result<()> {
        self.require(Kind::Mouse, "polling rate")?;
        if ![125, 500, 1000].contains(&hz) {
            return Err(Error::InvalidValue(
                "polling rate must be 125, 500 or 1000".into(),
            ));
        }
        self.send(cmd::set_polling_rate(hz)).map(|_| ())
    }

    pub fn battery(&mut self) -> Result<Battery> {
        self.require(Kind::Mouse, "battery")?;
        let level = self.send(cmd::get_battery())?.args()[1];
        let charging = self.send(cmd::get_charging())?.args()[1] != 0;
        Ok(Battery {
            percent: ((level as u16 * 100 + 127) / 255) as u8,
            charging,
        })
    }

    /// Seconds of inactivity before the mouse sleeps.
    pub fn idle_time(&mut self) -> Result<u16> {
        self.require(Kind::Mouse, "sleep timer")?;
        let a = self.send(cmd::get_idle_time())?;
        Ok(u16::from_be_bytes([a.args()[0], a.args()[1]]))
    }

    pub fn set_idle_time(&mut self, seconds: u16) -> Result<()> {
        self.require(Kind::Mouse, "sleep timer")?;
        if !(60..=900).contains(&seconds) {
            return Err(Error::InvalidValue(
                "sleep timer must be 60-900 seconds".into(),
            ));
        }
        self.send(cmd::set_idle_time(seconds)).map(|_| ())
    }

    /// Low-battery warning threshold, in percent.
    pub fn low_battery_threshold(&mut self) -> Result<u8> {
        self.require(Kind::Mouse, "low-battery threshold")?;
        let raw = self.send(cmd::get_low_battery_threshold())?.args()[0];
        Ok(((raw as u16 * 100 + 127) / 255) as u8)
    }

    pub fn set_low_battery_threshold(&mut self, percent: u8) -> Result<()> {
        self.require(Kind::Mouse, "low-battery threshold")?;
        if !(5..=25).contains(&percent) {
            return Err(Error::InvalidValue(
                "low-battery threshold must be 5-25 %".into(),
            ));
        }
        let raw = ((percent as u16 * 255 + 50) / 100) as u8;
        self.send(cmd::set_low_battery_threshold(raw)).map(|_| ())
    }

    /// Dock LED while charging: `None` = default charging animation, `Some(colour)` = fixed colour.
    /// Sent through the wireless dongle, as OpenRazer does.
    pub fn set_charge_colour(&mut self, colour: Option<Rgb>) -> Result<()> {
        if self.model != Model::ViperUltimateWireless {
            return Err(Error::InvalidValue(
                "charging colour is set through the wireless dongle".into(),
            ));
        }
        match colour {
            None => self.send(cmd::set_dock_charge_type(0)).map(|_| ()),
            Some(c) => {
                self.send(cmd::set_dock_charge_type(1))?;
                self.send(cmd::set_led_rgb(
                    crate::report::store::NOSTORE,
                    led::BATTERY,
                    c,
                ))
                .map(|_| ())
            }
        }
    }
}

fn check_dpi(v: u16) -> Result<()> {
    if (100..=20000).contains(&v) {
        Ok(())
    } else {
        Err(Error::InvalidValue(format!(
            "DPI {v} out of range (100-20000)"
        )))
    }
}

fn parse_dpi_stages(r: &Report) -> DpiStages {
    let a = r.args();
    let count = (a[2] as usize).min(5);
    let size = r.data_size() as usize;
    let mut stages = Vec::with_capacity(count);
    for i in 0..count {
        let o = 4 + i * 7; // skip the stage number byte
        if o + 4 > a.len() || (size > 0 && o + 4 > size) {
            break;
        }
        stages.push((
            u16::from_be_bytes([a[o], a[o + 1]]),
            u16::from_be_bytes([a[o + 2], a[o + 3]]),
        ));
    }
    DpiStages {
        active: a[1],
        stages,
    }
}

/// Build the 9 x 22 keyboard frame from a base colour, optional underglow and per-key overrides.
pub fn build_frame(
    base: Rgb,
    underglow: Option<Rgb>,
    keys: &std::collections::BTreeMap<String, Rgb>,
) -> Result<Vec<Vec<Rgb>>> {
    let mut frame = vec![vec![base; layout::COLS]; layout::ROWS];
    if let Some(u) = underglow {
        for row in frame.iter_mut().skip(layout::KEY_ROWS) {
            row.fill(u);
        }
    }
    for (name, colour) in keys {
        let targets: Vec<&str> = match layout::group(name) {
            Some(g) => g.to_vec(),
            None => vec![name.as_str()],
        };
        for t in targets {
            let (r, c) = layout::position(t).ok_or_else(|| {
                Error::InvalidValue(format!("unknown key '{t}' (see `razerctl keys`)"))
            })?;
            frame[r][c] = *colour;
        }
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;
    use std::sync::{Arc, Mutex};

    /// MockTransport behind a shared handle so the test can inspect it.
    struct Shared(Arc<Mutex<MockTransport>>);
    impl Transport for Shared {
        fn exchange(&mut self, r: &Report) -> Result<Report> {
            self.0.lock().unwrap().exchange(r)
        }
    }

    fn device(model: Model) -> (Device, Arc<Mutex<MockTransport>>) {
        let m = Arc::new(Mutex::new(MockTransport::default()));
        (Device::new(model, Box::new(Shared(m.clone()))), m)
    }

    #[test]
    fn mouse_rejects_keyboard_only_effects() {
        let (mut d, _) = device(Model::ViperUltimateWired);
        assert!(
            d.set_effect(&Effect::Wave {
                direction: WaveDirection::LeftToRight
            })
            .is_err()
        );
        assert!(d.set_game_mode(true).is_err());
        assert!(
            d.set_effect(&Effect::Static {
                color: Rgb::new(1, 2, 3)
            })
            .is_ok()
        );
    }

    #[test]
    fn keyboard_lighting_uses_nostore() {
        let (mut d, m) = device(Model::HuntsmanElite);
        d.set_effect(&Effect::Static {
            color: Rgb::new(0, 255, 0),
        })
        .unwrap();
        d.set_brightness(50).unwrap();
        let sent = &m.lock().unwrap().sent;
        assert_eq!(
            &sent[0].args()[..3],
            &[store::NOSTORE, led::BACKLIGHT, 0x01]
        );
        assert_eq!(&sent[1].args()[..2], &[store::NOSTORE, led::BACKLIGHT]);
    }

    #[test]
    fn mouse_logo_uses_logo_led() {
        let (mut d, m) = device(Model::ViperUltimateWireless);
        d.set_effect(&Effect::Spectrum).unwrap();
        let sent = &m.lock().unwrap().sent[0];
        assert_eq!(sent.args()[1], led::LOGO);
        assert_eq!(sent.transaction_id(), 0x3F);
    }

    /// Refuses commands aimed at LED 0x04, accepts everything else.
    struct RefusesLogo(Vec<u8>);
    impl Transport for RefusesLogo {
        fn exchange(&mut self, r: &Report) -> Result<Report> {
            self.0.push(r.args()[1]);
            let mut raw = r.to_wire();
            raw[0] = if r.args()[1] == led::LOGO { 0x05 } else { 0x02 };
            Report::from_bytes(&raw).and_then(|resp| match resp.status() {
                crate::report::Status::NotSupported => Err(Error::NotSupported),
                _ => Ok(resp),
            })
        }
    }

    #[test]
    fn mouse_falls_back_to_backlight_led() {
        let mut d = Device::new(Model::ViperUltimateWired, Box::new(RefusesLogo(vec![])));
        d.set_effect(&Effect::Spectrum).unwrap();
        d.set_brightness(50).unwrap();
        assert_eq!(d.led(), led::BACKLIGHT);
    }

    #[test]
    fn battery_scaling() {
        let (mut d, m) = device(Model::ViperUltimateWireless);
        m.lock().unwrap().answers.extend([vec![0, 255], vec![0, 1]]);
        assert_eq!(
            d.battery().unwrap(),
            Battery {
                percent: 100,
                charging: true
            }
        );
    }

    #[test]
    fn dpi_stage_parsing() {
        let (mut d, m) = device(Model::ViperUltimateWired);
        let mut args = vec![
            0x01, 2, 2, 1, 0x03, 0x20, 0x03, 0x20, 0, 0, 2, 0x07, 0x08, 0x07, 0x08, 0, 0,
        ];
        args.resize(0x26, 0);
        m.lock().unwrap().answers.push_back(args);
        let s = d.dpi_stages().unwrap();
        assert_eq!(
            s,
            DpiStages {
                active: 2,
                stages: vec![(800, 800), (1800, 1800)]
            }
        );
    }

    #[test]
    fn dpi_stage_validation() {
        let (mut d, _) = device(Model::ViperUltimateWired);
        assert!(
            d.set_dpi_stages(&DpiStages {
                active: 3,
                stages: vec![(800, 800)]
            })
            .is_err()
        );
        assert!(
            d.set_dpi_stages(&DpiStages {
                active: 1,
                stages: vec![(50, 800)]
            })
            .is_err()
        );
        assert!(
            d.set_dpi_stages(&DpiStages {
                active: 1,
                stages: vec![(800, 800), (1600, 1600)]
            })
            .is_ok()
        );
    }

    #[test]
    fn custom_frame_sends_nine_rows_then_mode() {
        let (mut d, m) = device(Model::HuntsmanElite);
        let mut keys = std::collections::BTreeMap::new();
        keys.insert("wasd".to_string(), Rgb::new(255, 0, 0));
        d.set_effect(&Effect::Custom {
            base: Rgb::new(0, 0, 50),
            underglow: Some(Rgb::BLACK),
            keys,
        })
        .unwrap();
        let sent = &m.lock().unwrap().sent;
        assert_eq!(sent.len(), 10);
        assert_eq!(sent[9].command_id(), 0x02);
        // 'w' is row 2, col 3 -> argument 5 + 3*3
        assert_eq!(&sent[2].args()[14..17], &[255, 0, 0]);
        // underglow row is black
        assert_eq!(&sent[7].args()[5..8], &[0, 0, 0]);
    }

    #[test]
    fn unknown_key_is_an_error() {
        let mut keys = std::collections::BTreeMap::new();
        keys.insert("nope".to_string(), Rgb::BLACK);
        assert!(build_frame(Rgb::BLACK, None, &keys).is_err());
    }
}
