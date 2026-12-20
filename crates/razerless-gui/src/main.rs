//! razerless settings window.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod devices;
mod theme;
mod widgets;

use devices::{DeviceStatus, Request};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke, vec2};
use razer_core::config::{
    self, Config, DockSettings, DpiValue, KeyboardSettings, MouseSettings, Profile,
};
use razer_core::{Effect, Kind, Model, Rgb};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use theme::{ACCENT, DANGER, DIM, FAINT, Glyph, TEXT, WARN};

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Device(Kind),
    Tray,
}

struct App {
    path: PathBuf,
    config: Config,
    saved: Config,
    selected: String,
    page: Page,
    live: bool,
    dirty: Vec<Kind>,
    dirty_since: Option<Instant>,
    new_profile: Option<String>,
    brush: Rgb,
    message: Option<(String, bool)>,
    tx: Sender<Request>,
    status: devices::Shared,
}

const DEBOUNCE: Duration = Duration::from_millis(250);
const ALL: [Kind; 3] = [Kind::Keyboard, Kind::Mouse, Kind::Dock];

impl App {
    fn new(cc: &eframe::CreationContext<'_>, path: PathBuf) -> Self {
        theme::install(&cc.egui_ctx);
        let (config, message) = match Config::load(&path) {
            Ok(c) => (c, None),
            Err(e) if path.exists() => (
                Config::parse(config::EXAMPLE).expect("example config is valid"),
                Some((
                    format!("Could not read your config, showing the example instead: {e}"),
                    true,
                )),
            ),
            Err(_) => (
                Config::parse(config::EXAMPLE).expect("example config is valid"),
                Some((
                    "No config file yet: this is the example. Save to create it.".into(),
                    false,
                )),
            ),
        };
        let ctx = cc.egui_ctx.clone();
        let (tx, status) = devices::spawn(move || ctx.request_repaint());
        let _ = tx.send(Request::Refresh);
        let selected = last_profile(&path)
            .filter(|p| config.profiles.contains_key(p))
            .unwrap_or_else(|| config.active_profile.clone());
        App {
            path,
            saved: config.clone(),
            config,
            selected,
            page: Page::Device(Kind::Keyboard),
            live: true,
            dirty: Vec::new(),
            dirty_since: None,
            new_profile: None,
            brush: Rgb::new(255, 0, 0),
            message,
            tx,
            status,
        }
    }

    fn profile_mut(&mut self) -> &mut Profile {
        self.config
            .profiles
            .entry(self.selected.clone())
            .or_default()
    }

    fn mark(&mut self, kind: Kind) {
        if !self.dirty.contains(&kind) {
            self.dirty.push(kind);
        }
        self.dirty_since = Some(Instant::now());
    }

    fn apply(&mut self, kinds: Vec<Kind>) {
        if let Some(p) = self.config.profile(&self.selected) {
            let _ = self.tx.send(Request::Apply {
                profile: p.clone(),
                kinds,
            });
        }
    }

    fn select_profile(&mut self, name: String) {
        if name != self.selected {
            self.selected = name;
            if self.live {
                self.apply(ALL.to_vec());
            }
        }
    }

    fn save(&mut self) {
        match self.config.save(&self.path) {
            Ok(()) => {
                self.saved = self.config.clone();
                self.message = Some((
                    "Saved. The tray app picks the changes up by itself.".into(),
                    false,
                ));
            }
            Err(e) => self.message = Some((format!("Not saved: {e}"), true)),
        }
    }

    // ------------------------------------------------------------- sidebar

    fn sidebar(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        ui.add_space(14.0);
        theme::logo(ui);
        ui.add_space(14.0);

        theme::section_label(ui, "DEVICES");
        for (kind, glyph, name) in [
            (Kind::Keyboard, Glyph::Keyboard, "Huntsman Elite"),
            (Kind::Mouse, Glyph::Mouse, "Viper Ultimate"),
            (Kind::Dock, Glyph::Dock, "Mouse Dock"),
        ] {
            let (status, col) = match (st.has(kind), kind) {
                (true, Kind::Mouse) => match st.battery {
                    Some(b) => (
                        format!(
                            "Connected · {}%{}",
                            b.percent,
                            if b.charging { ", charging" } else { "" }
                        ),
                        ACCENT,
                    ),
                    None => ("Connected · asleep".to_string(), ACCENT),
                },
                (true, _) => ("Connected".to_string(), ACCENT),
                (false, _) => ("Not connected".to_string(), FAINT),
            };
            if theme::nav_item(
                ui,
                self.page == Page::Device(kind),
                glyph,
                name,
                &status,
                col,
                None,
            )
            .clicked()
            {
                self.page = Page::Device(kind);
            }
        }

        ui.add_space(10.0);
        theme::section_label(ui, "PROFILES");
        let names: Vec<String> = self.config.profiles.keys().cloned().collect();
        for name in names {
            let badge = (name == self.config.active_profile).then_some("START-UP");
            if theme::nav_item(
                ui,
                name == self.selected,
                Glyph::Profile,
                &name,
                "",
                DIM,
                badge,
            )
            .clicked()
            {
                self.select_profile(name);
            }
        }
        match self.new_profile.as_mut() {
            None => {
                if theme::nav_item(ui, false, Glyph::Plus, "New profile", "", DIM, None).clicked() {
                    self.new_profile = Some(String::new());
                }
            }
            Some(name) => {
                let resp = ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Name, then Enter")
                        .desired_width(f32::INFINITY)
                        .margin(vec2(10.0, 8.0)),
                );
                resp.request_focus();
                let trimmed = name.trim().to_string();
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.new_profile = None;
                } else if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if !trimmed.is_empty() && !self.config.profiles.contains_key(&trimmed) {
                        let copy = self
                            .config
                            .profiles
                            .get(&self.selected)
                            .cloned()
                            .unwrap_or_default();
                        self.config.profiles.insert(trimmed.clone(), copy);
                        self.selected = trimmed;
                    }
                    self.new_profile = None;
                }
                ui.label(
                    RichText::new("Starts as a copy of the current profile.")
                        .color(FAINT)
                        .size(11.5),
                );
            }
        }

        ui.add_space(10.0);
        theme::section_label(ui, "APP");
        if theme::nav_item(
            ui,
            self.page == Page::Tray,
            Glyph::Tray,
            "Tray app",
            "",
            DIM,
            None,
        )
        .clicked()
        {
            self.page = Page::Tray;
        }
    }

    // -------------------------------------------------------------- header

    fn header(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        let (title, kind) = match self.page {
            Page::Device(Kind::Keyboard) => ("Razer Huntsman Elite", Some(Kind::Keyboard)),
            Page::Device(Kind::Mouse) => ("Razer Viper Ultimate", Some(Kind::Mouse)),
            Page::Device(Kind::Dock) => ("Razer Mouse Dock", Some(Kind::Dock)),
            Page::Tray => ("Tray app", None),
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(theme::bold(26.0)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if let Some(kind) = kind {
                        if st.has(kind) {
                            theme::pill(ui, "Connected", TEXT, Some(ACCENT));
                            let fw = st.connected.iter().filter(|m| m.kind() == kind).find_map(|m| st.firmware.get(m));
                            if let Some(fw) = fw {
                                theme::pill(ui, &format!("Firmware {fw}"), DIM, None);
                            }
                            if kind == Kind::Mouse {
                                let wireless = st.connected.contains(&Model::ViperUltimateWireless);
                                let wired = st.connected.contains(&Model::ViperUltimateWired);
                                let link = if wired { "Cable" } else if wireless { "Wireless" } else { "" };
                                if !link.is_empty() {
                                    theme::pill(ui, link, DIM, None);
                                }
                                if let Some(b) = st.battery {
                                    theme::battery_pill(ui, b.percent, b.charging);
                                }
                            }
                        } else {
                            theme::pill(ui, "Not connected", DIM, Some(theme::FAINT));
                        }
                    } else {
                        theme::pill(ui, "Applies to every profile", DIM, None);
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::ghost(ui, "Rescan").on_hover_text("Look for devices again").clicked() {
                    let _ = self.tx.send(Request::Refresh);
                }
                if theme::ghost(ui, "Apply now").on_hover_text("Send the whole profile to the devices").clicked() {
                    self.apply(ALL.to_vec());
                }
                ui.add_space(6.0);
                theme::toggle(ui, &mut self.live).on_hover_text(
                    "Send each change to the devices as you make it. Nothing is stored until you save.",
                );
                ui.label(RichText::new("Live preview").color(DIM));
                if st.busy {
                    ui.spinner();
                }
            });
        });

        if matches!(self.page, Page::Device(_)) {
            ui.add_space(6.0);
            self.profile_strip(ui);
        }
    }

    fn profile_strip(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(theme::SIDEBAR)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Editing profile").color(DIM));
                    ui.label(
                        RichText::new(&self.selected)
                            .font(theme::semibold(14.0))
                            .color(ACCENT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_delete = self.config.profiles.len() > 1
                            && self.config.active_profile != self.selected;
                        if ui
                            .add_enabled(
                                can_delete,
                                egui::Button::new(RichText::new("Delete").color(DANGER))
                                    .frame(false),
                            )
                            .on_disabled_hover_text(
                                "The start-up profile and the last profile cannot be deleted.",
                            )
                            .clicked()
                        {
                            self.config.profiles.remove(&self.selected);
                            let next = self.config.active_profile.clone();
                            self.select_profile(next);
                        }
                        if theme::ghost(ui, "Use in tray now")
                            .on_hover_text("Tell the running tray app to switch to this profile.")
                            .clicked()
                        {
                            match std::fs::write(
                                self.path.with_file_name("last_profile"),
                                &self.selected,
                            ) {
                                Ok(()) => {
                                    self.message = Some((
                                        format!("The tray app now uses '{}'.", self.selected),
                                        false,
                                    ))
                                }
                                Err(e) => {
                                    self.message =
                                        Some((format!("Could not tell the tray app: {e}"), true))
                                }
                            }
                        }
                        if self.config.active_profile != self.selected
                            && theme::ghost(ui, "Make start-up profile").clicked()
                        {
                            self.config.active_profile = self.selected.clone();
                        }
                    });
                });
            });
    }

    // --------------------------------------------------------------- pages

    fn keyboard_page(&mut self, ui: &mut egui::Ui) {
        let mut brush = self.brush;
        let k = self
            .profile_mut()
            .keyboard
            .get_or_insert_with(KeyboardSettings::default);
        let mut changed = false;
        theme::card(
            ui,
            "Lighting",
            Some("Effects run on the keyboard itself, even when nothing is running."),
            |ui| {
                changed |= widgets::setting(
                    ui,
                    "Effect",
                    "",
                    &mut k.lighting,
                    Effect::Static {
                        color: Rgb::new(0, 255, 70),
                    },
                    |ui, e| widgets::effect(ui, Model::HuntsmanElite, e, &mut brush),
                );
                theme::separator(ui);
                changed |= widgets::setting(
                    ui,
                    "Brightness",
                    "",
                    &mut k.brightness,
                    80,
                    widgets::percent,
                );
            },
        );
        ui.add_space(12.0);
        theme::card(ui, "Gaming", None, |ui| {
            changed |= widgets::setting(
                ui,
                "Game mode",
                "Disables the Windows key so it cannot pull you out of a game.",
                &mut k.game_mode,
                false,
                |ui, v| {
                    ui.horizontal(|ui| {
                        let c = theme::chip(ui, !*v, "Off").clicked() && *v;
                        let d = theme::chip(ui, *v, "On").clicked() && !*v;
                        if c || d {
                            *v = !*v;
                        }
                        c || d
                    })
                    .inner
                },
            );
        });
        self.brush = brush;
        if changed {
            self.mark(Kind::Keyboard);
        }
    }

    fn mouse_page(&mut self, ui: &mut egui::Ui) {
        let mut brush = self.brush;
        let m = self
            .profile_mut()
            .mouse
            .get_or_insert_with(MouseSettings::default);
        let mut changed = false;

        theme::card(
            ui,
            "Sensitivity",
            Some("The DPI button under the wheel cycles through these stages."),
            |ui| {
                let mut on = m.dpi_stages.is_some();
                theme::row(ui, "DPI stages", "", |ui| {
                    if theme::toggle(ui, &mut on).changed() {
                        if on {
                            m.dpi_stages = Some(vec![
                                DpiValue::Same(800),
                                DpiValue::Same(1600),
                                DpiValue::Same(3200),
                            ]);
                            m.active_stage = Some(1);
                        } else {
                            m.dpi_stages = None;
                            m.active_stage = None;
                        }
                        changed = true;
                    }
                });
                if let Some(stages) = m.dpi_stages.as_mut() {
                    let active = m.active_stage.get_or_insert(1);
                    changed |= widgets::dpi_stages(ui, stages, active);
                }
                theme::separator(ui);
                changed |= widgets::setting(
                    ui,
                    "Polling rate",
                    "How often the mouse reports its position.",
                    &mut m.polling_rate,
                    1000,
                    |ui, hz| {
                        ui.horizontal(|ui| {
                            let mut c = false;
                            for v in [125u16, 500, 1000] {
                                if theme::chip(ui, *hz == v, &format!("{v} Hz")).clicked()
                                    && *hz != v
                                {
                                    *hz = v;
                                    c = true;
                                }
                            }
                            c
                        })
                        .inner
                    },
                );
            },
        );
        ui.add_space(12.0);
        theme::card(ui, "Power", None, |ui| {
            changed |= widgets::setting(
                ui,
                "Sleep after",
                "Idle time before the mouse goes to sleep.",
                &mut m.sleep_after,
                300,
                |ui, s| {
                    let mut minutes = *s as f32 / 60.0;
                    let r = ui.add(
                        egui::Slider::new(&mut minutes, 1.0..=15.0)
                            .step_by(0.5)
                            .suffix(" min"),
                    );
                    if r.changed() {
                        *s = (minutes * 60.0).round() as u16;
                    }
                    r.changed()
                },
            );
            theme::separator(ui);
            changed |= widgets::setting(
                ui,
                "Low battery warning",
                "The mouse flashes when the battery drops below this.",
                &mut m.low_battery_warning,
                10,
                |ui, v| ui.add(egui::Slider::new(v, 5..=25).suffix(" %")).changed(),
            );
        });
        ui.add_space(12.0);
        theme::card(ui, "Lighting", None, |ui| {
            changed |= widgets::setting(
                ui,
                "Logo effect",
                "",
                &mut m.lighting,
                Effect::Static {
                    color: Rgb::new(0, 255, 70),
                },
                |ui, e| widgets::effect(ui, Model::ViperUltimateWired, e, &mut brush),
            );
            theme::separator(ui);
            changed |= widgets::setting(
                ui,
                "Brightness",
                "",
                &mut m.brightness,
                50,
                widgets::percent,
            );
        });
        if changed {
            self.mark(Kind::Mouse);
        }
    }

    fn dock_page(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        if !st.has(Kind::Dock) && st.connected.contains(&Model::ViperUltimateWireless) {
            notice(
                ui,
                WARN,
                "No separate dock device found. If your dock is the one bundled with the mouse, \
                 only the charging colour can be set, through the dongle.",
            );
            ui.add_space(12.0);
        }
        let mut brush = self.brush;
        let d = self
            .profile_mut()
            .dock
            .get_or_insert_with(DockSettings::default);
        let mut changed = false;
        theme::card(ui, "Lighting", None, |ui| {
            changed |= widgets::setting(
                ui,
                "Effect",
                "",
                &mut d.lighting,
                Effect::Static {
                    color: Rgb::new(0, 255, 70),
                },
                |ui, e| widgets::effect(ui, Model::MouseDock, e, &mut brush),
            );
            theme::separator(ui);
            changed |= widgets::setting(
                ui,
                "Brightness",
                "",
                &mut d.brightness,
                50,
                widgets::percent,
            );
        });
        ui.add_space(12.0);
        theme::card(ui, "While charging", None, |ui| {
            changed |= widgets::setting(
                ui,
                "Fixed colour",
                "Set through the mouse dongle. Some dongles refuse this.",
                &mut d.charging_color,
                Rgb::new(0, 255, 70),
                |ui, c| {
                    ui.horizontal(|ui| {
                        let a = widgets::colour(ui, c);
                        let b = widgets::swatches(ui, c);
                        a || b
                    })
                    .inner
                },
            );
        });
        if changed {
            self.mark(Kind::Dock);
        }
    }

    fn tray_page(&mut self, ui: &mut egui::Ui) {
        let a = &mut self.config.app;
        theme::card(ui, "Notifications", None, |ui| {
            theme::row(
                ui,
                "Low battery notification",
                "Windows notification when the mouse gets this low.",
                |ui| {
                    ltr(ui, |ui| {
                        ui.add(
                            egui::Slider::new(&mut a.battery_notify_percent, 0..=50).suffix(" %"),
                        );
                    });
                },
            );
            ui.label(
                RichText::new("0 % turns the notification off.")
                    .color(FAINT)
                    .size(12.5),
            );
        });
        ui.add_space(12.0);
        theme::card(ui, "Devices", None, |ui| {
            theme::row(
                ui,
                "Check every",
                "How often to look for reconnected devices and read the battery.",
                |ui| {
                    ltr(ui, |ui| {
                        ui.add(egui::Slider::new(&mut a.poll_seconds, 1..=60).suffix(" s"));
                    });
                },
            );
        });
        ui.add_space(12.0);
        theme::card(ui, "Files", None, |ui| {
            ui.label(RichText::new("Config file").color(DIM));
            ui.label(RichText::new(self.path.display().to_string()).monospace());
        });
    }
}

/// Lay out left to right even inside a right-to-left row (keeps slider value on the right).
fn ltr(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(320.0, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        add,
    );
}

fn notice(ui: &mut egui::Ui, colour: egui::Color32, text: &str) {
    egui::Frame::new()
        .fill(colour.linear_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, colour.linear_multiply(0.6)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).color(TEXT));
        });
}

fn last_profile(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path.with_file_name("last_profile"))
        .ok()
        .map(|s| s.trim().to_string())
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let st = self.status.lock().unwrap().clone();

        // Live apply once edits pause.
        if let Some(t) = self.dirty_since {
            if t.elapsed() >= DEBOUNCE {
                let kinds = std::mem::take(&mut self.dirty);
                if self.live {
                    self.apply(kinds);
                }
                self.dirty_since = None;
            } else {
                ctx.request_repaint_after(DEBOUNCE);
            }
        }

        egui::SidePanel::left("sidebar")
            .exact_width(248.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui, &st));
            });

        // Discord-style bar, only when there is something to say.
        let modified = self.config != self.saved;
        let has_problems = st.hid_error.is_some() || !st.last_errors.is_empty();
        if modified || has_problems || self.message.is_some() {
            egui::TopBottomPanel::bottom("bar")
                .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin {
                    left: 28,
                    right: 28,
                    top: 0,
                    bottom: 16,
                }))
                .show_separator_line(false)
                .show(ctx, |ui| {
                    if let Some(e) = &st.hid_error {
                        notice(ui, DANGER, &format!("Cannot access HID devices: {e}"));
                    }
                    for e in &st.last_errors {
                        notice(ui, WARN, e);
                    }
                    if !modified && let Some((m, is_err)) = &self.message {
                        let mut close = false;
                        egui::Frame::new()
                            .fill(theme::BG)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(m).color(if *is_err {
                                        DANGER
                                    } else {
                                        DIM
                                    }));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            close = ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Dismiss").color(DIM),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked();
                                        },
                                    );
                                });
                            });
                        if close {
                            self.message = None;
                        }
                    }
                    if modified {
                        egui::Frame::new()
                            .fill(theme::BG)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(16, 10))
                            .shadow(egui::Shadow {
                                offset: [0, 4],
                                blur: 16,
                                spread: 0,
                                color: egui::Color32::from_black_alpha(120),
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Careful — you have unsaved changes!")
                                            .font(theme::semibold(14.0)),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if theme::primary(ui, "Save changes").clicked() {
                                                self.save();
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Reset").color(TEXT),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                self.config = self.saved.clone();
                                                if !self
                                                    .config
                                                    .profiles
                                                    .contains_key(&self.selected)
                                                {
                                                    self.selected =
                                                        self.config.active_profile.clone();
                                                }
                                                self.apply(ALL.to_vec());
                                            }
                                        },
                                    );
                                });
                            });
                    }
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin {
                left: 28,
                right: 28,
                top: 22,
                bottom: 8,
            }))
            .show(ctx, |ui| {
                self.header(ui, &st);
                ui.add_space(16.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.page {
                            Page::Device(Kind::Keyboard) => self.keyboard_page(ui),
                            Page::Device(Kind::Mouse) => self.mouse_page(ui),
                            Page::Device(Kind::Dock) => self.dock_page(ui, &st),
                            Page::Tray => self.tray_page(ui),
                        }
                        ui.add_space(12.0);
                    });
            });
    }
}

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let path = std::env::args_os()
        .skip_while(|a| a != "--config")
        .nth(1)
        .map(PathBuf::from)
        .or_else(config::default_path)
        .unwrap_or_else(|| PathBuf::from("config.toml"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("razerless")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([980.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "razerless",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, path)))),
    )
}
