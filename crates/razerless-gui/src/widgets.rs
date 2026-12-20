//! Reusable editors: optional settings, colours, effects, the keyboard map.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Sense, Stroke, Ui, vec2};
use razer_core::config::DpiValue;
use razer_core::device::{self, Model};
use razer_core::{Effect, Rgb, WaveDirection, layout};
use std::collections::BTreeMap;

pub fn to_c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Colour button. Returns true when changed.
pub fn colour(ui: &mut Ui, c: &mut Rgb) -> bool {
    let mut arr = c.bytes();
    let changed = egui::color_picker::color_edit_button_srgb(ui, &mut arr).changed();
    if changed {
        *c = Rgb::new(arr[0], arr[1], arr[2]);
    }
    changed
}

/// A setting that may be left alone ("not managed") or set.
/// Shows a checkbox; when ticked, shows the editor.
pub fn optional<T: Clone>(
    ui: &mut Ui,
    label: &str,
    value: &mut Option<T>,
    default: T,
    edit: impl FnOnce(&mut Ui, &mut T) -> bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut on = value.is_some();
        if ui
            .checkbox(&mut on, label)
            .on_hover_text("Unticked: razerless leaves this setting as it is on the device.")
            .changed()
        {
            *value = if on {
                Some(value.clone().unwrap_or(default))
            } else {
                None
            };
            changed = true;
        }
        if let Some(v) = value.as_mut() {
            changed |= edit(ui, v);
        }
    });
    changed
}

pub fn percent(ui: &mut Ui, v: &mut u8) -> bool {
    ui.add(egui::Slider::new(v, 0..=100).suffix(" %")).changed()
}

const EFFECTS: &[&str] = &[
    "off",
    "static",
    "breathing",
    "spectrum",
    "wave",
    "reactive",
    "starlight",
    "custom",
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
            colors.first().copied().unwrap_or(Rgb::new(0, 255, 0))
        }
        Effect::Custom { base, .. } => *base,
        _ => Rgb::new(0, 255, 0),
    }
}

/// 0-2 colours: none = random.
fn colour_list(ui: &mut Ui, colors: &mut Vec<Rgb>) -> bool {
    let mut changed = false;
    let mut kind = colors.len().min(2);
    egui::ComboBox::from_id_salt(ui.next_auto_id())
        .width(90.0)
        .selected_text(["Random", "One colour", "Two colours"][kind])
        .show_ui(ui, |ui| {
            for (i, t) in ["Random", "One colour", "Two colours"].iter().enumerate() {
                changed |= ui.selectable_value(&mut kind, i, *t).changed();
            }
        });
    if changed {
        colors.resize(kind, colors.first().copied().unwrap_or(Rgb::new(0, 255, 0)));
        if kind == 2 && colors[0] == colors[1] {
            colors[1] = Rgb::new(0, 120, 255);
        }
    }
    for c in colors.iter_mut() {
        changed |= colour(ui, c);
    }
    changed
}

/// Effect picker + parameters. `paint` is the brush colour for the keyboard map.
pub fn effect(ui: &mut Ui, model: Model, e: &mut Effect, paint: &mut Rgb) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let current = e.name();
        egui::ComboBox::from_id_salt(("effect", model))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for &name in EFFECTS {
                    let candidate = default_effect(name, main_colour(e));
                    if !model.supports(&candidate) {
                        continue;
                    }
                    if ui.selectable_label(current == name, name).clicked() && current != name {
                        *e = candidate;
                        changed = true;
                    }
                }
            });
        match e {
            Effect::Off | Effect::Spectrum | Effect::Custom { .. } => {}
            Effect::Static { color } => changed |= colour(ui, color),
            Effect::Breathing { colors } => changed |= colour_list(ui, colors),
            Effect::Wave { direction } => {
                changed |= ui
                    .selectable_value(direction, WaveDirection::LeftToRight, "left to right")
                    .changed();
                changed |= ui
                    .selectable_value(direction, WaveDirection::RightToLeft, "right to left")
                    .changed();
            }
            Effect::Reactive { color, speed } => {
                changed |= colour(ui, color);
                ui.label("afterglow");
                changed |= ui.add(egui::Slider::new(speed, 1..=4)).changed();
            }
            Effect::Starlight { colors, speed } => {
                changed |= colour_list(ui, colors);
                ui.label("speed (1 fast, 3 slow)");
                changed |= ui.add(egui::Slider::new(speed, 1..=3)).changed();
            }
        }
    });
    if let Effect::Custom {
        base,
        underglow,
        keys,
    } = e
    {
        changed |= custom_editor(ui, base, underglow, keys, paint);
    }
    changed
}

const CELL: f32 = 34.0;
const GAP: f32 = 3.0;

#[allow(clippy::needless_range_loop)]
/// Visual 9 x 22 editor. Left click / drag paints, right click resets a key to the base colour.
fn custom_editor(
    ui: &mut Ui,
    base: &mut Rgb,
    underglow: &mut Option<Rgb>,
    keys: &mut BTreeMap<String, Rgb>,
    paint: &mut Rgb,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("All keys");
        changed |= colour(ui, base);
        ui.separator();
        changed |= optional(ui, "Underglow", underglow, Rgb::BLACK, colour);
        ui.separator();
        ui.label("Brush");
        colour(ui, paint);
        if ui.button("Clear painted keys").clicked() && !keys.is_empty() {
            keys.clear();
            changed = true;
        }
    });
    ui.label(
        egui::RichText::new("Left-click or drag to paint keys, right-click to reset one.").weak(),
    );

    // Expand groups ("wasd") into single keys so the map reflects what is sent.
    let frame = device::build_frame(*base, *underglow, keys)
        .unwrap_or_else(|_| vec![vec![*base; layout::COLS]; layout::ROWS]);

    let width = layout::COLS as f32 * (CELL + GAP);
    let height = layout::ROWS as f32 * (CELL + GAP) + 10.0;
    egui::ScrollArea::horizontal().show(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let cell_rect = |r: usize, c: usize| {
            let y_extra = if r >= layout::KEY_ROWS { 10.0 } else { 0.0 };
            egui::Rect::from_min_size(
                rect.min + vec2(c as f32 * (CELL + GAP), r as f32 * (CELL + GAP) + y_extra),
                vec2(CELL, CELL),
            )
        };
        let names: BTreeMap<(usize, usize), &str> = layout::KEYS
            .iter()
            .map(|&(n, r, c)| ((r as usize, c as usize), n))
            .collect();
        let hover = resp.hover_pos();
        for r in 0..layout::ROWS {
            for c in 0..layout::COLS {
                let named = names.get(&(r, c));
                if r < layout::KEY_ROWS && named.is_none() {
                    continue; // no key at this position
                }
                let cr = cell_rect(r, c);
                let col = to_c32(frame[r][c]);
                let hovered = hover.is_some_and(|p| cr.contains(p));
                painter.rect_filled(cr, CornerRadius::same(4), col);
                painter.rect_stroke(
                    cr,
                    CornerRadius::same(4),
                    Stroke::new(
                        if hovered { 2.0_f32 } else { 1.0_f32 },
                        if hovered {
                            Color32::WHITE
                        } else {
                            Color32::from_gray(60)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                let label = named.map(|n| short(n)).unwrap_or_default();
                if !label.is_empty() {
                    let lum =
                        0.299 * col.r() as f32 + 0.587 * col.g() as f32 + 0.114 * col.b() as f32;
                    let fg = if lum > 140.0 {
                        Color32::BLACK
                    } else {
                        Color32::WHITE
                    };
                    painter.text(
                        cr.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(9.5),
                        fg,
                    );
                }
            }
        }
        painter.text(
            cell_rect(layout::KEY_ROWS, 0).left_top() - vec2(0.0, 2.0),
            Align2::LEFT_BOTTOM,
            "underglow",
            FontId::proportional(10.0),
            ui.visuals().weak_text_color(),
        );

        if let Some(p) = resp.interact_pointer_pos() {
            let painting = resp.clicked()
                || (resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()));
            let erasing = resp.secondary_clicked();
            if painting || erasing {
                'find: for r in 0..layout::ROWS {
                    for c in 0..layout::COLS {
                        if cell_rect(r, c).contains(p) {
                            let key = names
                                .get(&(r, c))
                                .map(|n| n.to_string())
                                .unwrap_or(format!("r{r}c{c}"));
                            if r < layout::KEY_ROWS && !names.contains_key(&(r, c)) {
                                break 'find;
                            }
                            if painting && keys.get(&key) != Some(paint) {
                                keys.insert(key, *paint);
                                changed = true;
                            } else if erasing && keys.remove(&key).is_some() {
                                changed = true;
                            }
                            break 'find;
                        }
                    }
                }
            }
        }
    });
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
        "up" => "Up",
        "down" => "Dn",
        "left" => "Lt",
        "right" => "Rt",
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
    egui::Grid::new("dpi")
        .num_columns(5)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("Active");
            ui.label("Stage");
            ui.label("DPI");
            ui.label("Separate Y");
            ui.end_row();
            for (i, s) in stages.iter_mut().enumerate() {
                changed |= ui.radio_value(active, i as u8 + 1, "").changed();
                ui.label(format!("{}", i + 1));
                let (mut x, mut y) = s.xy();
                let mut split = matches!(s, DpiValue::Xy(..));
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut x)
                                .range(100..=20000)
                                .speed(25)
                                .prefix("X "),
                        )
                        .changed();
                    if split {
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut y)
                                    .range(100..=20000)
                                    .speed(25)
                                    .prefix("Y "),
                            )
                            .changed();
                    }
                });
                if ui.checkbox(&mut split, "").changed() {
                    changed = true;
                }
                if !split {
                    y = x;
                }
                *s = if split {
                    DpiValue::Xy(x, y.max(100))
                } else {
                    DpiValue::Same(x)
                };
                if ui.add_enabled(n > 1, egui::Button::new("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove
        && stages.len() > 1
    {
        stages.remove(i);
        *active = (*active).min(stages.len() as u8).max(1);
        changed = true;
    }
    if stages.len() < 5 && ui.button("Add stage").clicked() {
        let next = stages
            .last()
            .map_or(800, |s| (s.xy().0.saturating_mul(2)).min(20000));
        stages.push(DpiValue::Same(next));
        changed = true;
    }
    changed
}
