//! Pure command builders. Each function returns a [`Report`] ready to send.
//!
//! Command classes/ids, argument layouts and transaction ids follow what the
//! OpenRazer driver uses for the Huntsman Elite (1532:0226), Viper Ultimate
//! (1532:007A wired, 1532:007B wireless) and Mouse Dock (1532:007E).

use crate::color::Rgb;
use crate::report::{Report, store::*, tid};

/// LED ids.
pub mod led {
    pub const ZERO: u8 = 0x00;
    pub const BATTERY: u8 = 0x03;
    pub const LOGO: u8 = 0x04;
    pub const BACKLIGHT: u8 = 0x05;
    pub const GAME: u8 = 0x08;
}

// ---------------------------------------------------------------- general

pub fn get_firmware() -> Report {
    Report::new(0x00, 0x81, 0x02).with_tid(tid::STANDARD)
}

/// 0x00 = normal (hardware effects run on the device), 0x03 = driver mode
/// (the device waits for software to drive it, as Synapse does).
pub fn set_device_mode(mode: u8) -> Report {
    let mode = if mode == 0x03 { 0x03 } else { 0x00 };
    Report::new(0x00, 0x04, 0x02)
        .with_tid(tid::STANDARD)
        .args_from(0, &[mode, 0x00])
}

pub fn get_device_mode() -> Report {
    Report::new(0x00, 0x84, 0x02).with_tid(tid::STANDARD)
}

pub fn get_serial() -> Report {
    Report::new(0x00, 0x82, 0x16).with_tid(tid::STANDARD)
}

// ------------------------------------------------- standard LED (game mode)

pub fn set_led_state(led_id: u8, on: bool) -> Report {
    Report::new(0x03, 0x00, 0x03)
        .with_tid(tid::STANDARD)
        .args_from(0, &[VARSTORE, led_id, on as u8])
}

pub fn get_led_state(led_id: u8) -> Report {
    Report::new(0x03, 0x80, 0x03)
        .with_tid(tid::STANDARD)
        .args_from(0, &[VARSTORE, led_id])
}

pub fn set_led_rgb(storage: u8, led_id: u8, c: Rgb) -> Report {
    Report::new(0x03, 0x01, 0x05)
        .with_tid(tid::STANDARD)
        .args_from(0, &[storage, led_id, c.r, c.g, c.b])
}

// ---------------------------------------------------- extended matrix FX

fn ext_effect(size: u8, led_id: u8, effect: u8) -> Report {
    Report::new(0x0F, 0x02, size)
        .with_tid(tid::EXTENDED)
        .args_from(0, &[VARSTORE, led_id, effect])
}

pub fn ext_none(led_id: u8) -> Report {
    ext_effect(0x06, led_id, 0x00)
}

pub fn ext_static(led_id: u8, c: Rgb) -> Report {
    ext_effect(0x09, led_id, 0x01)
        .arg(5, 0x01)
        .args_from(6, &c.bytes())
}

pub fn ext_breathing_random(led_id: u8) -> Report {
    ext_effect(0x06, led_id, 0x02)
}

pub fn ext_breathing_single(led_id: u8, c: Rgb) -> Report {
    ext_effect(0x09, led_id, 0x02)
        .arg(3, 0x01)
        .arg(5, 0x01)
        .args_from(6, &c.bytes())
}

pub fn ext_breathing_dual(led_id: u8, a: Rgb, b: Rgb) -> Report {
    ext_effect(0x0C, led_id, 0x02)
        .arg(3, 0x02)
        .arg(5, 0x02)
        .args_from(6, &a.bytes())
        .args_from(9, &b.bytes())
}

pub fn ext_spectrum(led_id: u8) -> Report {
    ext_effect(0x06, led_id, 0x03)
}

/// `direction` is the raw device value (0x00 or 0x01 on the Huntsman Elite).
pub fn ext_wave(led_id: u8, direction: u8) -> Report {
    ext_effect(0x06, led_id, 0x04)
        .arg(3, direction.min(2))
        .arg(4, 0x28)
}

/// `speed` 1 (short afterglow) ..= 4 (long).
pub fn ext_reactive(led_id: u8, speed: u8, c: Rgb) -> Report {
    ext_effect(0x09, led_id, 0x05)
        .arg(4, speed.clamp(1, 4))
        .arg(5, 0x01)
        .args_from(6, &c.bytes())
}

/// `speed` 1 (fast) ..= 3 (slow).
pub fn ext_starlight_random(led_id: u8, speed: u8) -> Report {
    ext_effect(0x06, led_id, 0x07).arg(4, speed.clamp(1, 3))
}

pub fn ext_starlight_single(led_id: u8, speed: u8, c: Rgb) -> Report {
    ext_effect(0x09, led_id, 0x07)
        .arg(4, speed.clamp(1, 3))
        .arg(5, 0x01)
        .args_from(6, &c.bytes())
}

pub fn ext_starlight_dual(led_id: u8, speed: u8, a: Rgb, b: Rgb) -> Report {
    ext_effect(0x0C, led_id, 0x07)
        .arg(4, speed.clamp(1, 3))
        .arg(5, 0x02)
        .args_from(6, &a.bytes())
        .args_from(9, &b.bytes())
}

/// Switch to displaying the uploaded custom frame.
pub fn ext_custom_frame_mode() -> Report {
    Report::new(0x0F, 0x02, 0x0C)
        .with_tid(tid::EXTENDED)
        .args_from(0, &[0x00, 0x00, 0x08])
}

/// Upload one row (or part of it) of the custom frame.
pub fn ext_set_frame_row(row: u8, start_col: u8, colours: &[Rgb]) -> Report {
    assert!(
        !colours.is_empty() && colours.len() <= 25,
        "row must hold 1..=25 colours"
    );
    let stop_col = start_col + colours.len() as u8 - 1;
    let mut r = Report::new(0x0F, 0x03, 0x47)
        .with_tid(tid::EXTENDED)
        .args_from(2, &[row, start_col, stop_col]);
    for (i, c) in colours.iter().enumerate() {
        r = r.args_from(5 + i * 3, &c.bytes());
    }
    r
}

pub fn ext_set_brightness(led_id: u8, brightness: u8) -> Report {
    Report::new(0x0F, 0x04, 0x03)
        .with_tid(tid::EXTENDED)
        .args_from(0, &[VARSTORE, led_id, brightness])
}

pub fn ext_get_brightness(led_id: u8) -> Report {
    Report::new(0x0F, 0x84, 0x03)
        .with_tid(tid::EXTENDED)
        .args_from(0, &[VARSTORE, led_id])
}

// ------------------------------------------------------------------ mouse

pub fn get_polling_rate() -> Report {
    Report::new(0x00, 0x85, 0x01).with_tid(tid::STANDARD)
}

pub fn set_polling_rate(hz: u16) -> Report {
    let code = match hz {
        1000 => 0x01,
        500 => 0x02,
        125 => 0x08,
        _ => 0x02,
    };
    Report::new(0x00, 0x05, 0x01)
        .with_tid(tid::STANDARD)
        .arg(0, code)
}

pub fn decode_polling_rate(code: u8) -> Option<u16> {
    match code {
        0x01 => Some(1000),
        0x02 => Some(500),
        0x08 => Some(125),
        _ => None,
    }
}

pub fn set_dpi(x: u16, y: u16) -> Report {
    let x = x.clamp(100, 20000).to_be_bytes();
    let y = y.clamp(100, 20000).to_be_bytes();
    Report::new(0x04, 0x05, 0x07)
        .with_tid(tid::STANDARD)
        .args_from(0, &[VARSTORE, x[0], x[1], y[0], y[1], 0, 0])
}

pub fn get_dpi() -> Report {
    Report::new(0x04, 0x85, 0x07)
        .with_tid(tid::STANDARD)
        .arg(0, NOSTORE)
}

/// `active` is 1-based. Up to 5 stages of (x, y).
pub fn set_dpi_stages(active: u8, stages: &[(u16, u16)]) -> Report {
    assert!((1..=5).contains(&stages.len()));
    let mut r = Report::new(0x04, 0x06, 0x26)
        .with_tid(tid::STANDARD)
        .args_from(0, &[VARSTORE, active, stages.len() as u8]);
    let mut off = 3;
    for (i, &(x, y)) in stages.iter().enumerate() {
        let x = x.clamp(100, 20000).to_be_bytes();
        let y = y.clamp(100, 20000).to_be_bytes();
        // Stage numbering exactly as OpenRazer writes it.
        r = r.args_from(off, &[i as u8, x[0], x[1], y[0], y[1], 0, 0]);
        off += 7;
    }
    r
}

pub fn get_dpi_stages() -> Report {
    Report::new(0x04, 0x86, 0x26)
        .with_tid(tid::STANDARD)
        .arg(0, VARSTORE)
}

pub fn get_battery() -> Report {
    Report::new(0x07, 0x80, 0x02).with_tid(tid::STANDARD)
}

pub fn get_charging() -> Report {
    Report::new(0x07, 0x84, 0x02).with_tid(tid::STANDARD)
}

pub fn get_idle_time() -> Report {
    Report::new(0x07, 0x83, 0x02).with_tid(tid::STANDARD)
}

/// Seconds before the mouse goes to sleep, 60..=900.
pub fn set_idle_time(seconds: u16) -> Report {
    let s = seconds.clamp(60, 900).to_be_bytes();
    Report::new(0x07, 0x03, 0x02)
        .with_tid(tid::STANDARD)
        .args_from(0, &s)
}

pub fn get_low_battery_threshold() -> Report {
    Report::new(0x07, 0x81, 0x01).with_tid(tid::STANDARD)
}

/// Raw threshold, 0x0C..=0x3F on the device's 0-255 scale (about 5%..25%).
pub fn set_low_battery_threshold(raw: u8) -> Report {
    Report::new(0x07, 0x01, 0x01)
        .with_tid(tid::STANDARD)
        .arg(0, raw.clamp(0x0C, 0x3F))
}

/// Dock charging LED behaviour: 0 = charging animation, 1 = fixed colour.
pub fn set_dock_charge_type(kind: u8) -> Report {
    Report::new(0x03, 0x10, 0x01)
        .with_tid(tid::STANDARD)
        .arg(0, kind.min(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected bytes below are worked out by hand from OpenRazer's C builders.

    #[test]
    fn static_keyboard_backlight() {
        let w = ext_static(led::BACKLIGHT, Rgb::new(0x11, 0x22, 0x33)).to_wire();
        assert_eq!(
            &w[..17],
            &[
                0, 0x3F, 0, 0, 0, 0x09, 0x0F, 0x02, 0x01, 0x05, 0x01, 0, 0, 0x01, 0x11, 0x22, 0x33
            ]
        );
    }

    #[test]
    fn breathing_dual() {
        let w = ext_breathing_dual(led::LOGO, Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)).to_wire();
        assert_eq!(
            &w[5..20],
            &[
                0x0C, 0x0F, 0x02, 0x01, 0x04, 0x02, 0x02, 0x00, 0x02, 1, 2, 3, 4, 5, 6
            ]
        );
    }

    #[test]
    fn dpi_stages_layout() {
        let w = set_dpi_stages(2, &[(800, 800), (1800, 1600)]).to_wire();
        let a = &w[8..];
        assert_eq!(&a[..3], &[0x01, 2, 2]);
        assert_eq!(&a[3..10], &[0, 0x03, 0x20, 0x03, 0x20, 0, 0]);
        assert_eq!(&a[10..17], &[1, 0x07, 0x08, 0x06, 0x40, 0, 0]);
        assert_eq!(w[5], 0x26);
    }

    #[test]
    fn frame_row() {
        let cols = vec![Rgb::new(9, 8, 7); 22];
        let w = ext_set_frame_row(3, 0, &cols).to_wire();
        assert_eq!(&w[5..13], &[0x47, 0x0F, 0x03, 0, 0, 3, 0, 21]);
        assert_eq!(&w[13..16], &[9, 8, 7]);
        assert_eq!(&w[13 + 21 * 3..13 + 22 * 3], &[9, 8, 7]);
    }

    #[test]
    fn device_mode() {
        let w = set_device_mode(0x00).to_wire();
        assert_eq!(&w[..10], &[0, 0xFF, 0, 0, 0, 0x02, 0x00, 0x04, 0x00, 0x00]);
        assert_eq!(
            set_device_mode(0x02).to_wire()[8],
            0x00,
            "mode 2 is never sent"
        );
    }

    #[test]
    fn idle_and_polling() {
        assert_eq!(
            &set_idle_time(300).to_wire()[5..10],
            &[0x02, 0x07, 0x03, 0x01, 0x2C]
        );
        assert_eq!(set_idle_time(5).to_wire()[9], 60);
        assert_eq!(set_polling_rate(125).to_wire()[8], 0x08);
        assert_eq!(decode_polling_rate(0x01), Some(1000));
    }
}
