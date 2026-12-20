//! Look and feel: palette, fonts, and small custom widgets (toggle, pills, cards, nav items).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x0e, 0x0f, 0x13);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x13, 0x14, 0x19);
pub const PANEL: Color32 = Color32::from_rgb(0x18, 0x19, 0x1f);
pub const CARD: Color32 = Color32::from_rgb(0x1f, 0x21, 0x29);
pub const CARD_HI: Color32 = Color32::from_rgb(0x27, 0x2a, 0x33);
pub const BORDER: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x39);
pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xea, 0xee);
pub const DIM: Color32 = Color32::from_rgb(0x9b, 0x9f, 0xab);
pub const FAINT: Color32 = Color32::from_rgb(0x6a, 0x6e, 0x7a);
pub const ACCENT: Color32 = Color32::from_rgb(0x36, 0xd3, 0x99);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x0b, 0x2b, 0x21);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const BLUE: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut fonts,
        "inter",
        include_bytes!("../assets/Inter-Regular.ttf"),
    );
    add(
        &mut fonts,
        "inter-semibold",
        include_bytes!("../assets/Inter-SemiBold.ttf"),
    );
    add(
        &mut fonts,
        "inter-bold",
        include_bytes!("../assets/Inter-Bold.ttf"),
    );
    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    for (family, font) in [("semibold", "inter-semibold"), ("bold", "inter-bold")] {
        let mut list = vec![font.to_string()];
        list.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name(family.into()), list);
    }
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, regular(14.0));
        s.text_styles.insert(Button, regular(14.0));
        s.text_styles.insert(Small, regular(12.0));
        s.text_styles.insert(Heading, bold(22.0));
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size = vec2(40.0, 28.0);
        s.spacing.slider_width = 220.0;
        s.spacing.combo_width = 160.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(0x12, 0x13, 0x18);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT.linear_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, DIM);
        w.noninteractive.corner_radius = r;
        for (state, fill) in [
            (&mut w.inactive, CARD_HI),
            (&mut w.hovered, Color32::from_rgb(0x30, 0x34, 0x3f)),
            (&mut w.active, Color32::from_rgb(0x38, 0x3c, 0x48)),
            (&mut w.open, CARD_HI),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.corner_radius = r;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.5_f32, TEXT);
            state.expansion = 0.0;
        }
        w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x3d, 0x42, 0x4f));
    });
}

/// iOS / Discord style switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let off_col = if resp.hovered() {
        Color32::from_rgb(0x4a, 0x4e, 0x5a)
    } else {
        Color32::from_rgb(0x3a, 0x3e, 0x49)
    };
    let bg = lerp(off_col, ACCENT, t);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(11), bg);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    p.circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Small rounded label, e.g. "● Connected".
pub fn pill(ui: &mut Ui, text: &str, fg: Color32, dot: Option<Color32>) {
    let font = semibold(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let dot_w = if dot.is_some() { 14.0 } else { 0.0 };
    let size = vec2(galley.size().x + 20.0 + dot_w, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), CARD_HI);
    let mut x = rect.left() + 10.0;
    if let Some(d) = dot {
        p.circle_filled(pos2(x + 4.0, rect.center().y), 4.0, d);
        x += dot_w;
    }
    p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
}

/// Battery pill with a little gauge.
pub fn battery_pill(ui: &mut Ui, percent: u8, charging: bool) {
    let colour = if charging {
        BLUE
    } else if percent > 50 {
        ACCENT
    } else if percent > 15 {
        WARN
    } else {
        DANGER
    };
    let text = format!("{percent}%{}", if charging { "  charging" } else { "" });
    let galley = ui.painter().layout_no_wrap(text, semibold(12.0), TEXT);
    let size = vec2(galley.size().x + 52.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), CARD_HI);
    // gauge
    let g = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.center().y - 5.0),
        vec2(22.0, 10.0),
    );
    p.rect_stroke(
        g,
        CornerRadius::same(2),
        Stroke::new(1.2_f32, DIM),
        StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(pos2(g.right(), g.center().y - 2.0), vec2(2.0, 4.0)),
        CornerRadius::ZERO,
        DIM,
    );
    let fill = Rect::from_min_size(
        g.min + vec2(2.0, 2.0),
        vec2(18.0 * percent.min(100) as f32 / 100.0, 6.0),
    );
    p.rect_filled(fill, CornerRadius::same(1), colour);
    p.galley(
        pos2(g.right() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
}

/// A card with a title; content inside.
pub fn card<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(20, 18))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(semibold(16.0)).color(TEXT));
            if let Some(s) = subtitle {
                ui.add_space(-6.0);
                ui.label(RichText::new(s).color(DIM).size(13.0));
            }
            ui.add_space(4.0);
            add(ui)
        })
        .inner
}

/// A settings row: title and description on the left, `right` on the right.
pub fn row(ui: &mut Ui, title: &str, desc: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).font(semibold(14.0)));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).color(DIM).size(12.5));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, BORDER);
}

/// Selectable chip (effects, polling rates...).
pub fn chip(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let font = semibold(13.0);
    let fg = if selected { ACCENT_DARK } else { TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = vec2(galley.size().x + 26.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if selected {
        ACCENT
    } else if resp.hovered() {
        Color32::from_rgb(0x32, 0x36, 0x41)
    } else {
        CARD_HI
    };
    ui.painter().rect_filled(rect, CornerRadius::same(16), bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Primary (filled accent) button.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(semibold(14.0)).color(ACCENT_DARK))
            .fill(ACCENT)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 34.0)),
    )
}

/// Secondary (subtle) button.
pub fn ghost(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(semibold(13.0)))
            .fill(CARD_HI)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 30.0)),
    )
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(bold(11.0)).color(FAINT));
}

#[derive(Clone, Copy)]
pub enum Glyph {
    Keyboard,
    Mouse,
    Dock,
    Tray,
    Profile,
    Plus,
}

fn draw_glyph(p: &egui::Painter, g: Glyph, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6_f32, col);
    match g {
        Glyph::Keyboard => {
            let r = Rect::from_center_size(c, vec2(22.0, 13.0));
            p.rect_stroke(r, CornerRadius::same(3), s, StrokeKind::Middle);
            for row in 0..2 {
                for k in 0..4 {
                    let kc = pos2(
                        r.left() + 4.5 + k as f32 * 4.3,
                        r.top() + 4.0 + row as f32 * 3.5,
                    );
                    p.rect_filled(
                        Rect::from_center_size(kc, vec2(2.0, 1.6)),
                        CornerRadius::ZERO,
                        col,
                    );
                }
            }
            p.line_segment(
                [
                    pos2(r.left() + 6.0, r.bottom() - 3.0),
                    pos2(r.right() - 6.0, r.bottom() - 3.0),
                ],
                s,
            );
        }
        Glyph::Mouse => {
            let r = Rect::from_center_size(c, vec2(13.0, 20.0));
            p.rect_stroke(r, CornerRadius::same(6), s, StrokeKind::Middle);
            p.line_segment([pos2(c.x, r.top() + 2.0), pos2(c.x, r.top() + 7.0)], s);
        }
        Glyph::Dock => {
            let base = Rect::from_center_size(c + vec2(0.0, 5.0), vec2(22.0, 6.0));
            p.rect_stroke(base, CornerRadius::same(3), s, StrokeKind::Middle);
            p.circle_stroke(c + vec2(0.0, -4.0), 5.0, s);
        }
        Glyph::Tray => {
            p.circle_stroke(c, 7.5, s);
            p.circle_filled(c, 2.5, col);
        }
        Glyph::Profile => {
            p.circle_stroke(c + vec2(0.0, -3.0), 4.0, s);
            p.line_segment([c + vec2(-7.0, 8.0), c + vec2(7.0, 8.0)], s);
            p.line_segment([c + vec2(-7.0, 8.0), c + vec2(-4.0, 3.0)], s);
            p.line_segment([c + vec2(7.0, 8.0), c + vec2(4.0, 3.0)], s);
        }
        Glyph::Plus => {
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], s);
            p.line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], s);
        }
    }
}

/// Sidebar entry (Discord-style): icon, title, status line, selection bar.
pub fn nav_item(
    ui: &mut Ui,
    selected: bool,
    glyph: Glyph,
    title: &str,
    status: &str,
    status_col: Color32,
    badge: Option<&str>,
) -> Response {
    let height = if status.is_empty() { 38.0 } else { 50.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    if selected || resp.hovered() {
        p.rect_filled(
            rect,
            CornerRadius::same(8),
            if selected { CARD_HI } else { CARD },
        );
    }
    if selected {
        let bar = Rect::from_min_size(
            pos2(rect.left() - 10.0, rect.center().y - 12.0),
            vec2(4.0, 24.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), ACCENT);
    }
    let icon_c = pos2(rect.left() + 24.0, rect.center().y);
    let icon_bg = Rect::from_center_size(
        icon_c,
        Vec2::splat(if status.is_empty() { 28.0 } else { 34.0 }),
    );
    p.rect_filled(
        icon_bg,
        CornerRadius::same(8),
        if selected { ACCENT_DARK } else { CARD_HI },
    );
    draw_glyph(p, glyph, icon_c, if selected { ACCENT } else { DIM });

    let x = rect.left() + 50.0;
    let title_col = if selected {
        TEXT
    } else {
        Color32::from_rgb(0xc9, 0xcb, 0xd2)
    };
    if status.is_empty() {
        p.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            semibold(14.0),
            title_col,
        );
    } else {
        p.text(
            pos2(x, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            title,
            semibold(14.0),
            title_col,
        );
        p.text(
            pos2(x, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            status,
            regular(12.0),
            status_col,
        );
    }
    if let Some(b) = badge {
        let galley = p.layout_no_wrap(b.to_string(), bold(10.5), ACCENT_DARK);
        let br = Rect::from_center_size(
            pos2(rect.right() - 12.0 - galley.size().x / 2.0, rect.center().y),
            vec2(galley.size().x + 10.0, 18.0),
        );
        p.rect_filled(br, CornerRadius::same(9), ACCENT);
        p.galley(br.center() - galley.size() / 2.0, galley, ACCENT_DARK);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The app's own little logo for the sidebar header.
pub fn logo(ui: &mut Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), ACCENT);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "r",
            bold(19.0),
            ACCENT_DARK,
        );
        ui.add_space(2.0);
        ui.label(RichText::new("razerless").font(bold(18.0)));
    });
}
