//! Key-name to LED position map for the Huntsman Elite's 9 x 22 matrix.
//!
//! Rows 0-5 are the keys, rows 6-8 the underglow (sides and wrist rest).
//! Column 0 is unused. The grid is the standard full-size layout shifted one
//! column right, with the four media keys at the end of row 0 (as OpenRGB
//! describes this keyboard). Positions for a few keys can differ between ANSI
//! and ISO units: check with `razerctl keyboard probe <row> <col>` and adjust.

pub const ROWS: usize = 9;
pub const COLS: usize = 22;
pub const KEY_ROWS: usize = 6;

/// (name, row, col)
pub const KEYS: &[(&str, u8, u8)] = &[
    // Row 0
    ("esc", 0, 1),
    ("f1", 0, 3),
    ("f2", 0, 4),
    ("f3", 0, 5),
    ("f4", 0, 6),
    ("f5", 0, 7),
    ("f6", 0, 8),
    ("f7", 0, 9),
    ("f8", 0, 10),
    ("f9", 0, 11),
    ("f10", 0, 12),
    ("f11", 0, 13),
    ("f12", 0, 14),
    ("printscreen", 0, 15),
    ("scrolllock", 0, 16),
    ("pause", 0, 17),
    ("media_prev", 0, 18),
    ("media_play", 0, 19),
    ("media_next", 0, 20),
    ("media_mute", 0, 21),
    // Row 1
    ("grave", 1, 1),
    ("1", 1, 2),
    ("2", 1, 3),
    ("3", 1, 4),
    ("4", 1, 5),
    ("5", 1, 6),
    ("6", 1, 7),
    ("7", 1, 8),
    ("8", 1, 9),
    ("9", 1, 10),
    ("0", 1, 11),
    ("minus", 1, 12),
    ("equals", 1, 13),
    ("backspace", 1, 14),
    ("insert", 1, 15),
    ("home", 1, 16),
    ("pageup", 1, 17),
    ("numlock", 1, 18),
    ("kp_divide", 1, 19),
    ("kp_multiply", 1, 20),
    ("kp_minus", 1, 21),
    // Row 2
    ("tab", 2, 1),
    ("q", 2, 2),
    ("w", 2, 3),
    ("e", 2, 4),
    ("r", 2, 5),
    ("t", 2, 6),
    ("y", 2, 7),
    ("u", 2, 8),
    ("i", 2, 9),
    ("o", 2, 10),
    ("p", 2, 11),
    ("lbracket", 2, 12),
    ("rbracket", 2, 13),
    ("backslash", 2, 14),
    ("delete", 2, 15),
    ("end", 2, 16),
    ("pagedown", 2, 17),
    ("kp_7", 2, 18),
    ("kp_8", 2, 19),
    ("kp_9", 2, 20),
    ("kp_plus", 2, 21),
    // Row 3
    ("capslock", 3, 1),
    ("a", 3, 2),
    ("s", 3, 3),
    ("d", 3, 4),
    ("f", 3, 5),
    ("g", 3, 6),
    ("h", 3, 7),
    ("j", 3, 8),
    ("k", 3, 9),
    ("l", 3, 10),
    ("semicolon", 3, 11),
    ("quote", 3, 12),
    ("iso_hash", 3, 13),
    ("enter", 3, 14),
    ("kp_4", 3, 18),
    ("kp_5", 3, 19),
    ("kp_6", 3, 20),
    // Row 4
    ("lshift", 4, 1),
    ("iso_backslash", 4, 2),
    ("z", 4, 3),
    ("x", 4, 4),
    ("c", 4, 5),
    ("v", 4, 6),
    ("b", 4, 7),
    ("n", 4, 8),
    ("m", 4, 9),
    ("comma", 4, 10),
    ("period", 4, 11),
    ("slash", 4, 12),
    ("rshift", 4, 14),
    ("up", 4, 16),
    ("kp_1", 4, 18),
    ("kp_2", 4, 19),
    ("kp_3", 4, 20),
    ("kp_enter", 4, 21),
    // Row 5
    ("lctrl", 5, 1),
    ("lwin", 5, 2),
    ("lalt", 5, 3),
    ("space", 5, 7),
    ("ralt", 5, 11),
    ("fn", 5, 12),
    ("menu", 5, 13),
    ("rctrl", 5, 14),
    ("left", 5, 15),
    ("down", 5, 16),
    ("right", 5, 17),
    ("kp_0", 5, 19),
    ("kp_period", 5, 20),
];

/// Look up a key by name (case-insensitive). Also accepts "r<row>c<col>".
pub fn position(name: &str) -> Option<(usize, usize)> {
    let n = name.trim().to_ascii_lowercase();
    if let Some(rest) = n.strip_prefix('r')
        && let Some((r, c)) = rest.split_once('c')
        && let (Ok(r), Ok(c)) = (r.parse::<usize>(), c.parse::<usize>())
        && r < ROWS
        && c < COLS
    {
        return Some((r, c));
    }
    KEYS.iter()
        .find(|(k, _, _)| *k == n)
        .map(|&(_, r, c)| (r as usize, c as usize))
}

/// Groups usable in configs, e.g. `wasd = "#ff0000"`.
pub fn group(name: &str) -> Option<&'static [&'static str]> {
    match name.trim().to_ascii_lowercase().as_str() {
        "wasd" => Some(&["w", "a", "s", "d"]),
        "arrows" => Some(&["up", "down", "left", "right"]),
        "fkeys" => Some(&[
            "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
        ]),
        "numbers" => Some(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]),
        "media" => Some(&["media_prev", "media_play", "media_next", "media_mute"]),
        "numpad" => Some(&[
            "numlock",
            "kp_divide",
            "kp_multiply",
            "kp_minus",
            "kp_7",
            "kp_8",
            "kp_9",
            "kp_plus",
            "kp_4",
            "kp_5",
            "kp_6",
            "kp_1",
            "kp_2",
            "kp_3",
            "kp_enter",
            "kp_0",
            "kp_period",
        ]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_unique_and_in_range() {
        let mut seen = std::collections::HashSet::new();
        for &(name, r, c) in KEYS {
            assert!((r as usize) < KEY_ROWS && (c as usize) < COLS, "{name}");
            assert!(seen.insert((r, c)), "duplicate position for {name}");
        }
    }

    #[test]
    fn lookups() {
        assert_eq!(position("ESC"), Some((0, 1)));
        assert_eq!(position("r7c3"), Some((7, 3)));
        assert_eq!(position("r9c0"), None);
        assert!(group("wasd").unwrap().iter().all(|k| position(k).is_some()));
        assert!(
            group("numpad")
                .unwrap()
                .iter()
                .all(|k| position(k).is_some())
        );
    }
}
