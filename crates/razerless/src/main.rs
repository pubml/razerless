//! razerless: tray app that keeps your Razer devices configured, offline, without Synapse.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod autostart;
mod icon;
mod worker;

use anyhow::{Context, Result};
use razer_core::config;
use std::sync::mpsc;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{TrayIcon, TrayIconBuilder};
use worker::{Command, Status, Worker};

enum UserEvent {
    Menu(MenuEvent),
    Status(Status),
}

pub fn notify(summary: &str, body: &str) {
    if let Err(e) = notify_rust::Notification::new()
        .appname("razerless")
        .summary(summary)
        .body(body)
        .show()
    {
        log::warn!("notification failed: {e}");
    }
}

struct Ui {
    tray: TrayIcon,
    battery_item: MenuItem,
    profiles_menu: Submenu,
    profile_items: Vec<(String, CheckMenuItem)>,
    settings: MenuItem,
    reapply: MenuItem,
    reload: MenuItem,
    edit: MenuItem,
    autostart: CheckMenuItem,
    quit: MenuItem,
    active: String,
    battery: Option<razer_core::Battery>,
}

impl Ui {
    fn build() -> Result<Ui> {
        let battery_item = MenuItem::new("Mouse: not connected", false, None);
        let profiles_menu = Submenu::new("Profile", true);
        let settings = MenuItem::new("Settings…", true, None);
        let reapply = MenuItem::new("Re-apply settings", true, None);
        let reload = MenuItem::new("Reload config", true, None);
        let edit = MenuItem::new("Edit config…", true, None);
        let autostart = CheckMenuItem::new(autostart::LABEL, true, autostart::is_enabled(), None);
        let quit = MenuItem::new("Quit", true, None);

        let menu = Menu::new();
        menu.append(&battery_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&settings)?;
        menu.append(&profiles_menu)?;
        menu.append(&reapply)?;
        menu.append(&reload)?;
        menu.append(&edit)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&autostart)?;
        menu.append(&quit)?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("razerless")
            .with_icon(icon::icon(None))
            .build()
            .context("cannot create the tray icon")?;

        Ok(Ui {
            tray,
            battery_item,
            profiles_menu,
            profile_items: Vec::new(),
            settings,
            reapply,
            reload,
            edit,
            autostart,
            quit,
            active: String::new(),
            battery: None,
        })
    }

    fn refresh_tooltip(&self) {
        let battery = match self.battery {
            Some(b) => format!(
                "Mouse {}%{}",
                b.percent,
                if b.charging { " (charging)" } else { "" }
            ),
            None => "Mouse not reachable".into(),
        };
        let _ = self
            .tray
            .set_tooltip(Some(format!("razerless: {}\n{battery}", self.active)));
    }

    fn on_status(&mut self, s: Status) {
        match s {
            Status::Profiles { names, active } => {
                for (_, item) in self.profile_items.drain(..) {
                    let _ = self.profiles_menu.remove(&item);
                }
                for name in names {
                    let item = CheckMenuItem::new(&name, true, name == active, None);
                    let _ = self.profiles_menu.append(&item);
                    self.profile_items.push((name, item));
                }
                self.active = active;
                self.refresh_tooltip();
            }
            Status::Battery(b) => {
                self.battery = b;
                self.battery_item.set_text(match b {
                    Some(b) if b.charging => format!("Mouse: {}% (charging)", b.percent),
                    Some(b) => format!("Mouse: {}%", b.percent),
                    None => "Mouse: not reachable".into(),
                });
                let _ = self.tray.set_icon(Some(icon::icon(b)));
                self.refresh_tooltip();
            }
            Status::Problem(msg) => notify("razerless", &msg),
        }
    }

    /// Returns false when the app should quit.
    fn on_menu(
        &mut self,
        ev: MenuEvent,
        tx: &mpsc::Sender<Command>,
        config_path: &std::path::Path,
    ) -> bool {
        let id = ev.id();
        if id == self.quit.id() {
            let _ = tx.send(Command::Quit);
            return false;
        } else if id == self.settings.id() {
            if let Err(e) = open_settings(config_path) {
                notify(
                    "razerless",
                    &format!("Cannot open the settings window: {e}"),
                );
            }
        } else if id == self.reapply.id() {
            let _ = tx.send(Command::Reapply);
        } else if id == self.reload.id() {
            let _ = tx.send(Command::ReloadConfig);
        } else if id == self.edit.id() {
            if let Err(e) = autostart::open_in_editor(config_path) {
                notify("razerless", &format!("Cannot open the config: {e}"));
            }
        } else if id == self.autostart.id() {
            let want = self.autostart.is_checked();
            if let Err(e) = autostart::set(want) {
                notify("razerless", &format!("Cannot change start-up setting: {e}"));
            }
            self.autostart.set_checked(autostart::is_enabled());
        } else if let Some((name, _)) = self.profile_items.iter().find(|(_, item)| item.id() == id)
        {
            let name = name.clone();
            // Keep the radio-like behaviour; the worker confirms with a Profiles status.
            for (n, item) in &self.profile_items {
                item.set_checked(*n == name);
            }
            let _ = tx.send(Command::SwitchProfile(name));
        }
        true
    }
}

/// Start the settings window, which lives next to this executable.
fn open_settings(config_path: &std::path::Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let gui = exe.with_file_name(if cfg!(windows) {
        "razerless-gui.exe"
    } else {
        "razerless-gui"
    });
    if !gui.exists() {
        return Err(std::io::Error::other(format!(
            "{} not found",
            gui.display()
        )));
    }
    std::process::Command::new(gui)
        .arg("--config")
        .arg(config_path)
        .spawn()
        .map(|_| ())
}

fn init_logging(config_path: &std::path::Path) {
    let mut builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    builder.format_timestamp_secs();
    if let Some(dir) = config_path.parent() {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(file) = std::fs::File::create(dir.join("razerless.log")) {
            builder.target(env_logger::Target::Pipe(Box::new(file)));
        }
    }
    builder.init();
}

fn main() -> Result<()> {
    let config_path = std::env::args_os()
        .skip_while(|a| a != "--config")
        .nth(1)
        .map(std::path::PathBuf::from)
        .or_else(config::default_path)
        .context("cannot work out where the config lives")?;
    init_logging(&config_path);
    log::info!(
        "razerless {} starting, config {}",
        env!("CARGO_PKG_VERSION"),
        config_path.display()
    );

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |e| {
        let _ = proxy.send_event(UserEvent::Menu(e));
    }));

    let (tx, rx) = mpsc::channel::<Command>();
    let proxy = event_loop.create_proxy();
    let worker = Worker::new(
        config_path.clone(),
        Box::new(move |s| {
            let _ = proxy.send_event(UserEvent::Status(s));
        }),
    )?;
    let worker_thread = std::thread::Builder::new()
        .name("devices".into())
        .spawn(move || worker.run(rx))?;
    let mut worker_thread = Some(worker_thread);

    let mut ui: Option<Ui> = None;
    // Status updates can arrive before the tray exists; keep them until then.
    let mut pending: Vec<Status> = Vec::new();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match Ui::build() {
                Ok(mut u) => {
                    for s in pending.drain(..) {
                        u.on_status(s);
                    }
                    ui = Some(u);
                }
                Err(e) => {
                    log::error!("{e:#}");
                    notify("razerless", &format!("{e:#}"));
                    let _ = tx.send(Command::Quit);
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::UserEvent(UserEvent::Status(s)) => match ui.as_mut() {
                Some(u) => u.on_status(s),
                None => pending.push(s),
            },
            Event::UserEvent(UserEvent::Menu(m)) => {
                if let Some(u) = ui.as_mut()
                    && !u.on_menu(m, &tx, &config_path)
                {
                    if let Some(t) = worker_thread.take() {
                        let _ = t.join();
                    }
                    ui = None; // drops the tray icon so it disappears immediately
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    })
}
