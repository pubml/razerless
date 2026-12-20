//! Tray icon drawn in code: a keycap whose colour shows the mouse battery.

use razer_core::Battery;

const SIZE: u32 = 32;

fn colour_for(battery: Option<Battery>) -> [u8; 3] {
    match battery {
        None => [140, 140, 140],
        Some(b) if b.charging => [60, 150, 255],
        Some(b) if b.percent > 50 => [70, 200, 90],
        Some(b) if b.percent > 15 => [240, 170, 40],
        Some(_) => [230, 60, 50],
    }
}

/// RGBA pixels of a rounded square with an inner "key top" and a battery bar.
pub fn rgba(battery: Option<Battery>) -> Vec<u8> {
    let [r, g, b] = colour_for(battery);
    let s = SIZE as i32;
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    let inside = |x: i32, y: i32, x0: i32, y0: i32, x1: i32, y1: i32, rad: i32| -> bool {
        if x < x0 || x > x1 || y < y0 || y > y1 {
            return false;
        }
        let cx = x.clamp(x0 + rad, x1 - rad);
        let cy = y.clamp(y0 + rad, y1 - rad);
        (x - cx).pow(2) + (y - cy).pow(2) <= rad * rad
    };
    // Fill level of the bar under the key top.
    let level = battery.map_or(0, |b| b.percent as i32);
    let bar_end = 7 + (18 * level / 100);
    for y in 0..s {
        for x in 0..s {
            let i = ((y * s + x) * 4) as usize;
            let mut c: Option<[u8; 4]> = None;
            if inside(x, y, 1, 1, s - 2, s - 2, 6) {
                c = Some([r / 2, g / 2, b / 2, 255]);
            }
            if inside(x, y, 5, 4, s - 6, s - 12, 4) {
                c = Some([r, g, b, 255]);
            }
            if (24..=27).contains(&y) && (7..=24).contains(&x) {
                c = Some(if x <= bar_end && battery.is_some() {
                    [255, 255, 255, 255]
                } else {
                    [r / 3, g / 3, b / 3, 255]
                });
            }
            if let Some(c) = c {
                px[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    px
}

pub fn icon(battery: Option<Battery>) -> tray_icon::Icon {
    tray_icon::Icon::from_rgba(rgba(battery), SIZE, SIZE).expect("valid icon size")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_buffer_size_and_colours() {
        let full = rgba(Some(Battery {
            percent: 90,
            charging: false,
        }));
        assert_eq!(full.len(), 32 * 32 * 4);
        let centre = ((10 * 32 + 16) * 4) as usize;
        assert_eq!(&full[centre..centre + 3], &[70, 200, 90]);
        let low = rgba(Some(Battery {
            percent: 5,
            charging: false,
        }));
        assert_eq!(&low[centre..centre + 3], &[230, 60, 50]);
        // corner stays transparent
        assert_eq!(full[3], 0);
    }
}
