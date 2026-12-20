//! razerless settings window.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod devices;
mod widgets;

use devices::{DeviceStatus, Request};
use eframe::egui::{self, RichText};
use razer_core::config::{
    self, Config, DockSettings, DpiValue, KeyboardSettings, MouseSettings, Profile,
};
use razer_core::{Effect, Kind, Model, Rgb};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Keyboard,
    Mouse,
    Dock,
    App,
}

struct App {
    path: PathBuf,
    config: Config,
    saved: Config,
    selected: String,
    tab: Tab,
    live: bool,
    /// Device kinds edited since the last live apply, and when.
    dirty: Vec<Kind>,
    dirty_since: Option<Instant>,
    new_name: String,
    brush: Rgb,
    message: Option<(String, bool)>,
    tx: Sender<Request>,
    status: devices::Shared,
}

const DEBOUNCE: Duration = Duration::from_millis(250);

impl App {
    fn new(cc: &eframe::CreationContext<'_>, path: PathBuf) -> Self {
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
                    "No config yet: this is the example. Save to create it.".into(),
                    false,
                )),
            ),
        };
        style(&cc.egui_ctx);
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
            tab: Tab::Keyboard,
            live: true,
            dirty: Vec::new(),
            dirty_since: None,
            new_name: String::new(),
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

    fn save(&mut self) {
        match self.config.save(&self.path) {
            Ok(()) => {
                self.saved = self.config.clone();
                self.message = Some((format!("Saved to {}", self.path.display()), false));
            }
            Err(e) => self.message = Some((format!("Not saved: {e}"), true)),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Profile");
            let before = self.selected.clone();
            egui::ComboBox::from_id_salt("profile").selected_text(&self.selected).show_ui(ui, |ui| {
                for name in self.config.profiles.keys() {
                    ui.selectable_value(&mut self.selected, name.clone(), name);
                }
            });
            if self.selected != before && self.live {
                self.apply(vec![Kind::Keyboard, Kind::Mouse, Kind::Dock]);
            }

            let mut startup = self.config.active_profile == self.selected;
            if ui
                .checkbox(&mut startup, "Start-up profile")
                .on_hover_text("Profile the tray app uses when it starts, unless you picked another one from its menu.")
                .changed()
                && startup
            {
                self.config.active_profile = self.selected.clone();
            }
            if ui
                .button("Use in tray")
                .on_hover_text("Tell the tray app to switch to this profile now (after saving).")
                .clicked()
            {
                match std::fs::write(self.path.with_file_name("last_profile"), &self.selected) {
                    Ok(()) => self.message = Some((format!("Tray app will use '{}'.", self.selected), false)),
                    Err(e) => self.message = Some((format!("Could not tell the tray app: {e}"), true)),
                }
            }

            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("new profile name").desired_width(130.0));
            let name = self.new_name.trim().to_string();
            let valid = !name.is_empty() && !self.config.profiles.contains_key(&name);
            if ui.add_enabled(valid, egui::Button::new("Copy as new")).clicked() {
                let copy = self.config.profiles.get(&self.selected).cloned().unwrap_or_default();
                self.config.profiles.insert(name.clone(), copy);
                self.selected = name;
                self.new_name.clear();
            }
            let can_delete = self.config.profiles.len() > 1 && self.config.active_profile != self.selected;
            if ui
                .add_enabled(can_delete, egui::Button::new("Delete"))
                .on_disabled_hover_text("You cannot delete the last profile or the start-up profile.")
                .clicked()
            {
                self.config.profiles.remove(&self.selected);
                self.selected = self.config.active_profile.clone();
            }
        });
    }

    fn keyboard_tab(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        device_line(ui, st, Kind::Keyboard);
        let mut brush = self.brush;
        let p = self.profile_mut();
        let k = p.keyboard.get_or_insert_with(KeyboardSettings::default);
        let mut changed = false;
        section(ui, "Lighting", |ui| {
            changed |= widgets::optional(
                ui,
                "Effect",
                &mut k.lighting,
                Effect::Static {
                    color: Rgb::new(0, 255, 0),
                },
                |ui, e| {
                    ui.vertical(|ui| widgets::effect(ui, Model::HuntsmanElite, e, &mut brush))
                        .inner
                },
            );
            changed |= widgets::optional(ui, "Brightness", &mut k.brightness, 80, widgets::percent);
        });
        ui.add_space(8.0);
        section(ui, "Game mode", |ui| {
            changed |= widgets::optional(ui, "Game mode", &mut k.game_mode, false, |ui, v| {
                ui.checkbox(v, "on (disables the Windows key)").changed()
            });
        });
        self.brush = brush;
        if changed {
            self.mark(Kind::Keyboard);
        }
    }

    fn mouse_tab(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        device_line(ui, st, Kind::Mouse);
        if let Some(b) = st.battery {
            ui.label(format!(
                "Battery: {}%{}",
                b.percent,
                if b.charging { " (charging)" } else { "" }
            ));
        }
        ui.add_space(6.0);
        let mut brush = self.brush;
        let p = self.profile_mut();
        let m = p.mouse.get_or_insert_with(MouseSettings::default);
        let mut changed = false;

        section(ui, "Sensitivity", |ui| {
            let mut has_stages = m.dpi_stages.is_some();
            if ui.checkbox(&mut has_stages, "DPI stages").changed() {
                if has_stages {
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
            if let Some(stages) = m.dpi_stages.as_mut() {
                let active = m.active_stage.get_or_insert(1);
                ui.indent("dpi", |ui| {
                    changed |= widgets::dpi_stages(ui, stages, active)
                });
            }
            ui.add_space(6.0);
            changed |=
                widgets::optional(ui, "Polling rate", &mut m.polling_rate, 1000, |ui, hz| {
                    let mut c = false;
                    for v in [125u16, 500, 1000] {
                        c |= ui.selectable_value(hz, v, format!("{v} Hz")).changed();
                    }
                    c
                });
        });
        ui.add_space(8.0);
        section(ui, "Power", |ui| {
            changed |= widgets::optional(ui, "Sleep after", &mut m.sleep_after, 300, |ui, s| {
                ui.add(egui::Slider::new(s, 60..=900).suffix(" s").step_by(30.0))
                    .changed()
            });
            changed |= widgets::optional(
                ui,
                "Low battery warning",
                &mut m.low_battery_warning,
                10,
                |ui, v| ui.add(egui::Slider::new(v, 5..=25).suffix(" %")).changed(),
            );
        });
        ui.add_space(8.0);
        section(ui, "Lighting", |ui| {
            changed |= widgets::optional(
                ui,
                "Effect",
                &mut m.lighting,
                Effect::Static {
                    color: Rgb::new(0, 255, 0),
                },
                |ui, e| widgets::effect(ui, Model::ViperUltimateWired, e, &mut brush),
            );
            changed |= widgets::optional(ui, "Brightness", &mut m.brightness, 50, widgets::percent);
        });
        if changed {
            self.mark(Kind::Mouse);
        }
    }

    fn dock_tab(&mut self, ui: &mut egui::Ui, st: &DeviceStatus) {
        device_line(ui, st, Kind::Dock);
        if !st.has(Kind::Dock) && st.connected.contains(&Model::ViperUltimateWireless) {
            ui.label(
                RichText::new(
                    "No separate dock device found. If your dock is the one bundled with the mouse, \
                     only the charging colour below can be set (through the dongle).",
                )
                .weak(),
            );
        }
        let mut brush = self.brush;
        let p = self.profile_mut();
        let d = p.dock.get_or_insert_with(DockSettings::default);
        let mut changed = false;
        section(ui, "Lighting", |ui| {
            changed |= widgets::optional(
                ui,
                "Effect",
                &mut d.lighting,
                Effect::Static {
                    color: Rgb::new(0, 255, 0),
                },
                |ui, e| widgets::effect(ui, Model::MouseDock, e, &mut brush),
            );
            changed |= widgets::optional(ui, "Brightness", &mut d.brightness, 50, widgets::percent);
        });
        ui.add_space(8.0);
        section(ui, "While charging", |ui| {
            changed |= widgets::optional(
                ui,
                "Fixed colour",
                &mut d.charging_color,
                Rgb::new(0, 255, 0),
                widgets::colour,
            );
            ui.label(
                RichText::new("Set through the mouse dongle. Unticked: left as it is. Some dongles refuse this command.").weak(),
            );
        });
        if changed {
            self.mark(Kind::Dock);
        }
    }

    fn app_tab(&mut self, ui: &mut egui::Ui) {
        ui.label("These settings are for the tray app and apply to all profiles.");
        ui.add_space(6.0);
        let a = &mut self.config.app;
        ui.horizontal(|ui| {
            ui.label("Low-battery notification at");
            ui.add(egui::Slider::new(&mut a.battery_notify_percent, 0..=50).suffix(" %"));
            ui.label(RichText::new("(0 = never)").weak());
        });
        ui.horizontal(|ui| {
            ui.label("Check for reconnected devices every");
            ui.add(egui::Slider::new(&mut a.poll_seconds, 1..=60).suffix(" s"));
        });
        ui.add_space(12.0);
        ui.label(format!("Config file: {}", self.path.display()));
    }
}

/// A titled card.
fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(12))
        .corner_radius(egui::CornerRadius::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).heading().size(16.0));
            ui.add_space(6.0);
            add(ui)
        })
        .inner
}

fn style(ctx: &egui::Context) {
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        for (t, f) in s.text_styles.iter_mut() {
            if *t == egui::TextStyle::Body || *t == egui::TextStyle::Button {
                f.size = 14.5;
            }
        }
    });
}

fn device_line(ui: &mut egui::Ui, st: &DeviceStatus, kind: Kind) {
    let text = st.describe(kind);
    let colour = if st.has(kind) {
        ui.visuals().text_color()
    } else {
        ui.visuals().warn_fg_color
    };
    ui.label(RichText::new(text).color(colour).strong());
    ui.add_space(6.0);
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
                if self.live {
                    let kinds = std::mem::take(&mut self.dirty);
                    self.apply(kinds);
                } else {
                    self.dirty.clear();
                }
                self.dirty_since = None;
            } else {
                ctx.request_repaint_after(DEBOUNCE);
            }
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                for (t, label) in [
                    (Tab::Keyboard, "Keyboard"),
                    (Tab::Mouse, "Mouse"),
                    (Tab::Dock, "Dock"),
                    (Tab::App, "Tray app"),
                ] {
                    ui.selectable_value(&mut self.tab, t, RichText::new(label).size(15.5));
                }
            });
            ui.label(
                RichText::new("Ticked settings are set by this profile; unticked ones are left as they are on the device.")
                    .weak()
                    .small(),
            );
            ui.add_space(2.0);
        });

        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let modified = self.config != self.saved;
                if ui.add_enabled(modified, egui::Button::new("Save")).clicked() {
                    self.save();
                }
                if ui.add_enabled(modified, egui::Button::new("Revert")).clicked() {
                    self.config = self.saved.clone();
                    if !self.config.profiles.contains_key(&self.selected) {
                        self.selected = self.config.active_profile.clone();
                    }
                    self.apply(vec![Kind::Keyboard, Kind::Mouse, Kind::Dock]);
                }
                ui.checkbox(&mut self.live, "Live preview")
                    .on_hover_text("Send each change to the devices straight away. Nothing is stored until you save.");
                if ui.button("Apply to devices").clicked() {
                    self.apply(vec![Kind::Keyboard, Kind::Mouse, Kind::Dock]);
                }
                if ui.button("Rescan").clicked() {
                    let _ = self.tx.send(Request::Refresh);
                }
                if st.busy {
                    ui.spinner();
                }
                if modified {
                    ui.label(RichText::new("unsaved changes").italics());
                }
            });
            if let Some(e) = &st.hid_error {
                ui.colored_label(ui.visuals().error_fg_color, format!("Cannot access HID devices: {e}"));
            }
            for e in &st.last_errors {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            if let Some((m, is_err)) = &self.message {
                let c = if *is_err { ui.visuals().error_fg_color } else { ui.visuals().weak_text_color() };
                ui.colored_label(c, m);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                    Tab::Keyboard => self.keyboard_tab(ui, &st),
                    Tab::Mouse => self.mouse_tab(ui, &st),
                    Tab::Dock => self.dock_tab(ui, &st),
                    Tab::App => self.app_tab(ui),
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
            .with_title("razerless settings")
            .with_inner_size([960.0, 720.0])
            .with_min_inner_size([700.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "razerless settings",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, path)))),
    )
}
