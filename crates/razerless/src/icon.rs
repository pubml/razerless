//! Tray icon drawn in code: the mouse battery percentage on a coloured tile.
//!
//! Windows shows tray icons at 16 px (or 24/32 px on high-DPI screens), so the
//! digits use a chunky 3x5 pixel font scaled up: it stays readable when shrunk.

use razer_core::Battery;

const SIZE: u32 = 32;

/// 3x5 glyphs, one row per byte, top bit = left column.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        _ => [0b000, 0b000, 0b111, 0b000, 0b000], // '-'
    }
}

fn background(battery: Option<Battery>) -> [u8; 3] {
    match battery {
        None => [70, 72, 80],
        Some(b) if b.charging => [36, 120, 220],
        Some(b) if b.percent > 50 => [34, 150, 80],
        Some(b) if b.percent > 15 => [200, 130, 20],
        Some(_) => [210, 55, 45],
    }
}

/// Text shown on the icon.
pub fn label(battery: Option<Battery>) -> String {
    match battery {
        Some(b) => b.percent.min(100).to_string(),
        None => "-".into(),
    }
}

/// RGBA pixels.
pub fn rgba(battery: Option<Battery>) -> Vec<u8> {
    let s = SIZE as i32;
    let [r, g, b] = background(battery);
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    let put = |px: &mut Vec<u8>, x: i32, y: i32, c: [u8; 4]| {
        if (0..s).contains(&x) && (0..s).contains(&y) {
            let i = ((y * s + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&c);
        }
    };

    // Rounded tile.
    let rad = 6;
    for y in 0..s {
        for x in 0..s {
            let cx = x.clamp(rad, s - 1 - rad);
            let cy = y.clamp(rad, s - 1 - rad);
            if (x - cx).pow(2) + (y - cy).pow(2) <= rad * rad {
                put(&mut px, x, y, [r, g, b, 255]);
            }
        }
    }

    // Digits: scale 5 for one digit, 4 for two, 3 for "100".
    let text = label(battery);
    let n = text.chars().count() as i32;
    let scale = match n {
        1 => 5,
        2 => 4,
        _ => 3,
    };
    let gap = if n >= 3 { 1 } else { 2 };
    let w = n * 3 * scale + (n - 1) * gap;
    let h = 5 * scale;
    let x0 = (s - w) / 2;
    let y0 = (s - h) / 2;
    for (i, ch) in text.chars().enumerate() {
        let gx = x0 + i as i32 * (3 * scale + gap);
        for (row, bits) in glyph(ch).iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            put(
                                &mut px,
                                gx + col * scale + dx,
                                y0 + row as i32 * scale + dy,
                                [255, 255, 255, 255],
                            );
                        }
                    }
                }
            }
        }
    }
    px
}

#[allow(dead_code)] // unused by the icon preview example
pub fn icon(battery: Option<Battery>) -> tray_icon::Icon {
    tray_icon::Icon::from_rgba(rgba(battery), SIZE, SIZE).expect("valid icon size")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white_pixels(px: &[u8]) -> usize {
        px.chunks(4).filter(|p| p == &[255, 255, 255, 255]).count()
    }

    #[test]
    fn labels() {
        assert_eq!(label(None), "-");
        assert_eq!(
            label(Some(Battery {
                percent: 7,
                charging: false
            })),
            "7"
        );
        assert_eq!(
            label(Some(Battery {
                percent: 100,
                charging: true
            })),
            "100"
        );
    }

    #[test]
    fn digits_fit_and_are_drawn() {
        for p in [0u8, 7, 42, 88, 100] {
            let px = rgba(Some(Battery {
                percent: p,
                charging: false,
            }));
            assert_eq!(px.len(), 32 * 32 * 4);
            assert!(white_pixels(&px) > 20, "{p} has no digits");
            assert_eq!(px[3], 0, "corners stay transparent");
        }
    }

    #[test]
    fn colour_follows_level() {
        let bg = |p: u8, c: bool| {
            let px = rgba(Some(Battery {
                percent: p,
                charging: c,
            }));
            px[(2 * 32 + 16) * 4..(2 * 32 + 16) * 4 + 3].to_vec()
        };
        assert_eq!(bg(90, false), vec![34, 150, 80]);
        assert_eq!(bg(10, false), vec![210, 55, 45]);
        assert_eq!(bg(10, true), vec![36, 120, 220]);
    }
}
