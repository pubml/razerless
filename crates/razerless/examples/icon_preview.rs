// Writes icon previews as PPM-on-grey for visual checking (dev aid).
#[path = "../src/icon.rs"]
mod icon;
use razer_core::Battery;
fn main() {
    let cases: Vec<Option<Battery>> = vec![
        None,
        Some(Battery {
            percent: 100,
            charging: false,
        }),
        Some(Battery {
            percent: 82,
            charging: false,
        }),
        Some(Battery {
            percent: 34,
            charging: false,
        }),
        Some(Battery {
            percent: 9,
            charging: false,
        }),
        Some(Battery {
            percent: 57,
            charging: true,
        }),
    ];
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    for (i, b) in cases.into_iter().enumerate() {
        let px = icon::rgba(b);
        let mut out = b"P6\n32 32\n255\n".to_vec();
        for p in px.chunks(4) {
            let a = p[3] as u32;
            for &c in &p[..3] {
                out.push(((c as u32 * a + 40 * (255 - a)) / 255) as u8);
            }
        }
        std::fs::write(format!("{dir}/icon{i}.ppm"), out).unwrap();
    }
}
