//! Editors for settings: optional rows, colours, effects, the keyboard map, DPI stages.

use crate::theme::{self, ACCENT, BORDER, DIM, FAINT, TEXT};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use razer_core::config::DpiValue;
use razer_core::device::{self, Model};
use razer_core::{Effect, Rgb, WaveDirection, layout};
use std::collections::BTreeMap;

pub fn to_c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Colour button with picker. Returns true when changed.
pub fn colour(ui: &mut Ui, c: &mut Rgb) -> bool {
    let mut arr = c.bytes();
    ui.spacing_mut().interact_size = vec2(44.0, 28.0);
    let changed = egui::color_picker::color_edit_button_srgb(ui, &mut arr).changed();
    if changed {
        *c = Rgb::new(arr[0], arr[1], arr[2]);
    }
    changed
}

const PALETTE: &[(u8, u8, u8)] = &[
    (255, 0, 0),
    (255, 110, 0),
    (255, 210, 0),
    (0, 255, 70),
    (0, 230, 255),
    (0, 90, 255),
    (150, 0, 255),
    (255, 0, 170),
    (255, 255, 255),
    (0, 0, 0),
];

/// Row of quick colours. Returns true when one was picked.
pub fn swatches(ui: &mut Ui, c: &mut Rgb) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for &(r, g, b) in PALETTE {
            let col = Rgb::new(r, g, b);
            let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
            let p = ui.painter();
            p.circle_filled(rect.center(), 10.0, to_c32(col));
            let ring = if *c == col {
                Stroke::new(2.0_f32, TEXT)
            } else if resp.hovered() {
                Stroke::new(1.5_f32, DIM)
            } else {
                Stroke::new(1.0_f32, BORDER)
            };
            p.circle_stroke(rect.center(), 11.0, ring);
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *c = col;
                changed = true;
            }
        }
    });
    changed
}

/// A setting that this profile may set or leave alone: a row with a switch,
/// and the editor underneath when switched on.
pub fn setting<T: Clone>(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut Option<T>,
    default: T,
    edit: impl FnOnce(&mut Ui, &mut T) -> bool,
) -> bool {
    let mut changed = false;
    let mut on = value.is_some();
    theme::row(ui, title, desc, |ui| {
        if theme::toggle(ui, &mut on)
            .on_hover_text("Off: this profile leaves the setting as it is on the device.")
            .changed()
        {
            *value = if on {
                Some(value.clone().unwrap_or(default.clone()))
            } else {
                None
            };
            changed = true;
        }
    });
    if let Some(v) = value.as_mut() {
        ui.add_space(2.0);
        changed |= edit(ui, v);
    }
    changed
}

pub fn percent(ui: &mut Ui, v: &mut u8) -> bool {
    ui.add(egui::Slider::new(v, 0..=100).suffix(" %")).changed()
}

const EFFECTS: &[(&str, &str)] = &[
    ("off", "Off"),
    ("static", "Static"),
    ("breathing", "Breathing"),
    ("spectrum", "Spectrum"),
    ("wave", "Wave"),
    ("reactive", "Reactive"),
    ("starlight", "Starlight"),
    ("custom", "Per-key"),
];

fn default_effect(name: &str, keep: Rgb) -> Effect {
    match name {
        "off" => Effect::Off,
        "breathing" => Effect::Breathing { colors: vec![keep] },
        "spectrum" => Effect::Spectrum,
        "wave" => Effect::Wave {
            direction: WaveDirection::LeftToRight,
        },
        "reactive" => Effect::Reactive {
            color: keep,
            speed: 2,
        },
        "starlight" => Effect::Starlight {
            colors: vec![keep],
            speed: 2,
        },
        "custom" => Effect::Custom {
            base: keep,
            underglow: None,
            keys: BTreeMap::new(),
        },
        _ => Effect::Static { color: keep },
    }
}

fn main_colour(e: &Effect) -> Rgb {
    match e {
        Effect::Static { color } | Effect::Reactive { color, .. } => *color,
        Effect::Breathing { colors } | Effect::Starlight { colors, .. } => {
            colors.first().copied().unwrap_or(Rgb::new(0, 255, 70))
        }
        Effect::Custom { base, .. } => *base,
        _ => Rgb::new(0, 255, 70),
    }
}

fn param(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(110.0, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(110.0);
                ui.label(RichText::new(label).color(DIM));
            },
        );
        add(ui);
    });
}

/// 0-2 colours: none = random.
fn colour_list(ui: &mut Ui, colors: &mut Vec<Rgb>) -> bool {
    let mut changed = false;
    let mut kind = colors.len().min(2);
    param(ui, "Colours", |ui| {
        for (i, t) in ["Random", "One", "Two"].iter().enumerate() {
            if theme::chip(ui, kind == i, t).clicked() && kind != i {
                kind = i;
                changed = true;
            }
        }
        if changed {
            colors.resize(
                kind,
                colors.first().copied().unwrap_or(Rgb::new(0, 255, 70)),
            );
            if kind == 2 && colors[0] == colors[1] {
                colors[1] = Rgb::new(0, 90, 255);
            }
        }
        for c in colors.iter_mut() {
            changed |= colour(ui, c);
        }
    });
    changed
}

/// Effect chips plus the selected effect's parameters.
pub fn effect(ui: &mut Ui, model: Model, e: &mut Effect, brush: &mut Rgb) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let current = e.name();
        for &(name, label) in EFFECTS {
            let candidate = default_effect(name, main_colour(e));
            if !model.supports(&candidate) {
                continue;
            }
            if theme::chip(ui, current == name, label).clicked() && current != name {
                *e = candidate;
                changed = true;
            }
        }
    });
    ui.add_space(4.0);
    match e {
        Effect::Off | Effect::Spectrum => {}
        Effect::Static { color } => param(ui, "Colour", |ui| {
            changed |= colour(ui, color);
            changed |= swatches(ui, color);
        }),
        Effect::Breathing { colors } => changed |= colour_list(ui, colors),
        Effect::Wave { direction } => param(ui, "Direction", |ui| {
            for (d, label) in [
                (WaveDirection::LeftToRight, "Left → right"),
                (WaveDirection::RightToLeft, "Right → left"),
            ] {
                if theme::chip(ui, *direction == d, label).clicked() && *direction != d {
                    *direction = d;
                    changed = true;
                }
            }
        }),
        Effect::Reactive { color, speed } => {
            param(ui, "Colour", |ui| {
                changed |= colour(ui, color);
                changed |= swatches(ui, color);
            });
            param(ui, "Afterglow", |ui| {
                for (v, label) in [(1u8, "Short"), (2, "Medium"), (3, "Long"), (4, "Longest")] {
                    if theme::chip(ui, *speed == v, label).clicked() && *speed != v {
                        *speed = v;
                        changed = true;
                    }
                }
            });
        }
        Effect::Starlight { colors, speed } => {
            changed |= colour_list(ui, colors);
            param(ui, "Speed", |ui| {
                for (v, label) in [(1u8, "Fast"), (2, "Medium"), (3, "Slow")] {
                    if theme::chip(ui, *speed == v, label).clicked() && *speed != v {
                        *speed = v;
                        changed = true;
                    }
                }
            });
        }
        Effect::Custom {
            base,
            underglow,
            keys,
        } => {
            changed |= custom_editor(ui, base, underglow, keys, brush);
        }
    }
    changed
}

/// Visual keyboard editor. Left click / drag paints, right click resets a key.
#[allow(clippy::needless_range_loop)]
fn custom_editor(
    ui: &mut Ui,
    base: &mut Rgb,
    underglow: &mut Option<Rgb>,
    keys: &mut BTreeMap<String, Rgb>,
    brush: &mut Rgb,
) -> bool {
    let mut changed = false;
    param(ui, "Other keys", |ui| changed |= colour(ui, base));
    param(ui, "Underglow", |ui| {
        let mut on = underglow.is_some();
        if theme::toggle(ui, &mut on).changed() {
            *underglow = if on { Some(Rgb::BLACK) } else { None };
            changed = true;
        }
        match underglow {
            Some(u) => changed |= colour(ui, u),
            None => {
                ui.label(RichText::new("same as other keys").color(FAINT));
            }
        }
    });
    param(ui, "Brush", |ui| {
        colour(ui, brush);
        swatches(ui, brush);
        ui.add_space(8.0);
        if theme::ghost(ui, "Clear painted keys").clicked() && !keys.is_empty() {
            keys.clear();
            changed = true;
        }
    });
    ui.label(
        RichText::new("Click or drag over keys to paint them. Right-click resets a key.")
            .color(FAINT)
            .size(12.5),
    );
    ui.add_space(4.0);

    let frame = device::build_frame(*base, *underglow, keys)
        .unwrap_or_else(|_| vec![vec![*base; layout::COLS]; layout::ROWS]);

    // Size keys to the space available.
    let gap = 4.0;
    let pad = 12.0;
    let avail = ui.available_width() - pad * 2.0;
    let cell =
        ((avail - gap * (layout::COLS as f32 - 1.0)) / layout::COLS as f32).clamp(24.0, 46.0);
    let width = layout::COLS as f32 * (cell + gap) - gap + pad * 2.0;
    let glow_gap = 18.0;
    let glow_h = cell * 0.55;
    let height = layout::KEY_ROWS as f32 * (cell + gap)
        + (layout::ROWS - layout::KEY_ROWS) as f32 * (glow_h + gap)
        - gap
        + glow_gap
        + pad * 2.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        CornerRadius::same(12),
        Color32::from_rgb(0x0c, 0x0d, 0x10),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, BORDER),
        StrokeKind::Inside,
    );
    let origin = rect.min + vec2(pad, pad);
    let cell_rect = |r: usize, c: usize| {
        let x = c as f32 * (cell + gap);
        if r < layout::KEY_ROWS {
            egui::Rect::from_min_size(origin + vec2(x, r as f32 * (cell + gap)), vec2(cell, cell))
        } else {
            let y = layout::KEY_ROWS as f32 * (cell + gap)
                + glow_gap
                + (r - layout::KEY_ROWS) as f32 * (glow_h + gap);
            egui::Rect::from_min_size(origin + vec2(x, y), vec2(cell, glow_h))
        }
    };
    let names: BTreeMap<(usize, usize), &str> = layout::KEYS
        .iter()
        .map(|&(n, r, c)| ((r as usize, c as usize), n))
        .collect();
    let hover = resp.hover_pos();
    let font = theme::semibold((cell * 0.27).clamp(8.5, 12.0));
    for r in 0..layout::ROWS {
        for c in 0..layout::COLS {
            let named = names.get(&(r, c));
            if r < layout::KEY_ROWS && named.is_none() {
                continue;
            }
            let cr = cell_rect(r, c);
            let col = to_c32(frame[r][c]);
            let hovered = hover.is_some_and(|p| cr.contains(p));
            // Key cap: lit colour inside a darker rim, like a backlit key.
            painter.rect_filled(
                cr,
                CornerRadius::same(6),
                Color32::from_rgb(0x1b, 0x1d, 0x23),
            );
            painter.rect_filled(cr.shrink(2.0), CornerRadius::same(5), col);
            if hovered {
                painter.rect_stroke(
                    cr,
                    CornerRadius::same(6),
                    Stroke::new(2.0_f32, TEXT),
                    StrokeKind::Outside,
                );
            }
            if let Some(n) = named {
                let lum = 0.299 * col.r() as f32 + 0.587 * col.g() as f32 + 0.114 * col.b() as f32;
                let fg = if lum > 150.0 {
                    Color32::from_rgb(20, 20, 24)
                } else {
                    Color32::from_rgb(235, 236, 240)
                };
                painter.text(
                    cr.center(),
                    Align2::CENTER_CENTER,
                    short(n),
                    font.clone(),
                    fg,
                );
            }
        }
    }
    painter.text(
        pos2(origin.x, cell_rect(layout::KEY_ROWS, 0).top() - 4.0),
        Align2::LEFT_BOTTOM,
        "UNDERGLOW",
        theme::bold(9.5),
        FAINT,
    );

    if let Some(p) = resp.interact_pointer_pos() {
        let painting = resp.clicked()
            || (resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()));
        let erasing = resp.secondary_clicked();
        if painting || erasing {
            'find: for r in 0..layout::ROWS {
                for c in 0..layout::COLS {
                    if !cell_rect(r, c).contains(p) {
                        continue;
                    }
                    if r < layout::KEY_ROWS && !names.contains_key(&(r, c)) {
                        break 'find;
                    }
                    let key = names
                        .get(&(r, c))
                        .map(|n| n.to_string())
                        .unwrap_or(format!("r{r}c{c}"));
                    if painting && keys.get(&key) != Some(brush) {
                        keys.insert(key, *brush);
                        changed = true;
                    } else if erasing && keys.remove(&key).is_some() {
                        changed = true;
                    }
                    break 'find;
                }
            }
        }
    }
    changed
}

fn short(name: &str) -> String {
    let s = match name {
        "printscreen" => "PrtSc",
        "scrolllock" => "ScrL",
        "pause" => "Paus",
        "media_prev" => "Prev",
        "media_play" => "Play",
        "media_next" => "Next",
        "media_mute" => "Mute",
        "grave" => "`",
        "minus" => "-",
        "equals" => "=",
        "backspace" => "Bksp",
        "insert" => "Ins",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PgUp",
        "pagedown" => "PgDn",
        "delete" => "Del",
        "numlock" => "Num",
        "kp_divide" => "/",
        "kp_multiply" => "*",
        "kp_minus" => "-",
        "kp_plus" => "+",
        "kp_enter" => "Ent",
        "kp_period" => ".",
        "lbracket" => "[",
        "rbracket" => "]",
        "backslash" => "\\",
        "capslock" => "Caps",
        "semicolon" => ";",
        "quote" => "'",
        "iso_hash" => "#",
        "enter" => "Enter",
        "lshift" | "rshift" => "Shift",
        "iso_backslash" => "\\",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        "lctrl" | "rctrl" => "Ctrl",
        "lwin" => "Win",
        "lalt" => "Alt",
        "ralt" => "AltGr",
        "space" => "Space",
        "menu" => "Menu",
        "fn" => "Fn",
        "tab" => "Tab",
        "esc" => "Esc",
        other => return other.strip_prefix("kp_").unwrap_or(other).to_uppercase(),
    };
    s.to_string()
}

/// DPI stages editor. Returns true when changed.
pub fn dpi_stages(ui: &mut Ui, stages: &mut Vec<DpiValue>, active: &mut u8) -> bool {
    let mut changed = false;
    let mut remove = None;
    let n = stages.len();
    for (i, s) in stages.iter_mut().enumerate() {
        let selected = *active as usize == i + 1;
        egui::Frame::new()
            .fill(if selected {
                theme::ACCENT_DARK
            } else {
                theme::SIDEBAR
            })
            .stroke(Stroke::new(
                1.0_f32,
                if selected {
                    ACCENT
                } else {
                    Color32::TRANSPARENT
                },
            ))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let label =
                        RichText::new(format!("Stage {}", i + 1)).font(theme::semibold(14.0));
                    ui.add_sized(vec2(64.0, 28.0), egui::Label::new(label));
                    let (mut x, mut y) = s.xy();
                    let mut split = matches!(s, DpiValue::Xy(..));
                    ui.spacing_mut().slider_width = if split { 120.0 } else { 220.0 };
                    let unit = if split { " X" } else { " DPI" };
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut x, 100..=20000)
                                .step_by(50.0)
                                .suffix(unit),
                        )
                        .changed();
                    if split {
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut y, 100..=20000)
                                    .step_by(50.0)
                                    .suffix(" Y"),
                            )
                            .changed();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                n > 1,
                                egui::Button::new(RichText::new("Remove").color(DIM).size(12.5))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            remove = Some(i);
                        }
                        if selected {
                            ui.label(
                                RichText::new("ACTIVE")
                                    .font(theme::bold(11.0))
                                    .color(ACCENT),
                            );
                        } else if theme::ghost(ui, "Make active").clicked() {
                            *active = i as u8 + 1;
                            changed = true;
                        }
                        if ui.checkbox(&mut split, "Separate X/Y").changed() {
                            changed = true;
                        }
                    });
                    if !split {
                        y = x;
                    }
                    *s = if split {
                        DpiValue::Xy(x, y)
                    } else {
                        DpiValue::Same(x)
                    };
                });
            });
    }
    if let Some(i) = remove
        && stages.len() > 1
    {
        stages.remove(i);
        *active = (*active).min(stages.len() as u8).max(1);
        changed = true;
    }
    if stages.len() < 5 && theme::ghost(ui, "+  Add stage").clicked() {
        let next = stages
            .last()
            .map_or(800, |s| s.xy().0.saturating_mul(2).min(20000));
        stages.push(DpiValue::Same(next));
        changed = true;
    }
    changed
}
