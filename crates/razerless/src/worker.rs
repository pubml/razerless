//! Background thread that owns all device access.

use razer_core::config::{self, Config, Profile};
use razer_core::device::{self, Model};
use razer_core::{Battery, HidApi, Kind};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

pub enum Command {
    SwitchProfile(String),
    Reapply,
    ReloadConfig,
    Quit,
}

#[derive(Debug, Clone)]
pub enum Status {
    /// Profiles available and the active one.
    Profiles { names: Vec<String>, active: String },
    /// `None` when no mouse is reachable (unplugged or asleep).
    Battery(Option<Battery>),
    /// Something the user should see (config error, failed setting).
    Problem(String),
}

pub struct Worker {
    config_path: PathBuf,
    state_path: PathBuf,
    config: Option<Config>,
    active: String,
    api: HidApi,
    known: BTreeSet<Model>,
    battery: Option<Battery>,
    battery_warned: bool,
    battery_checked: bool,
    /// Modification times of the config and last_profile files, to notice edits
    /// made by the settings window or a text editor.
    seen_mtimes: (Option<SystemTime>, Option<SystemTime>),
    send: Box<dyn Fn(Status) + Send>,
}

const BATTERY_EVERY: Duration = Duration::from_secs(60);
const SETTLE: Duration = Duration::from_millis(800);

impl Worker {
    pub fn new(config_path: PathBuf, send: Box<dyn Fn(Status) + Send>) -> anyhow::Result<Self> {
        let state_path = config_path.with_file_name("last_profile");
        Ok(Worker {
            config_path,
            state_path,
            config: None,
            active: String::new(),
            api: HidApi::new()?,
            known: BTreeSet::new(),
            battery: None,
            battery_warned: false,
            battery_checked: false,
            seen_mtimes: (None, None),
            send,
        })
    }

    pub fn run(mut self, rx: Receiver<Command>) {
        self.load_config();
        let mut last_wall = SystemTime::now();
        let mut last_battery = Instant::now() - BATTERY_EVERY;
        loop {
            let tick = Duration::from_secs(
                self.config
                    .as_ref()
                    .map_or(5, |c| c.app.poll_seconds.clamp(1, 600)),
            );
            match rx.recv_timeout(tick) {
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Command::SwitchProfile(name)) => {
                    self.active = name;
                    let _ = std::fs::write(&self.state_path, &self.active);
                    self.seen_mtimes = self.mtimes();
                    self.publish_profiles();
                    self.apply(None);
                    continue;
                }
                Ok(Command::Reapply) => {
                    self.apply(None);
                    continue;
                }
                Ok(Command::ReloadConfig) => {
                    self.load_config();
                    self.apply(None);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }

            if self.mtimes() != self.seen_mtimes {
                log::info!("config or profile choice changed on disk, reloading");
                self.load_config();
                self.apply(None);
            }

            // The wall clock jumping far ahead of our tick means the PC slept.
            let now = SystemTime::now();
            let gap = now.duration_since(last_wall).unwrap_or_default();
            last_wall = now;
            let resumed = gap > tick * 3 + Duration::from_secs(20);
            if resumed {
                log::info!("resume detected ({}s gap), re-applying", gap.as_secs());
                std::thread::sleep(SETTLE * 3);
            }

            let connected: BTreeSet<Model> = match device::connected_models(&mut self.api) {
                Ok(m) => m.into_iter().collect(),
                Err(e) => {
                    log::warn!("enumeration failed: {e}");
                    continue;
                }
            };
            let fresh: Vec<Model> = if resumed {
                connected.iter().copied().collect()
            } else {
                connected.difference(&self.known).copied().collect()
            };
            if !fresh.is_empty() {
                log::info!("new or reconnected: {fresh:?}");
                std::thread::sleep(SETTLE);
                self.apply(Some(&fresh));
                last_battery = Instant::now() - BATTERY_EVERY;
            }
            self.known = connected;

            if last_battery.elapsed() >= BATTERY_EVERY {
                last_battery = Instant::now();
                self.update_battery();
            }
        }
        log::info!("worker stopped");
    }

    fn mtimes(&self) -> (Option<SystemTime>, Option<SystemTime>) {
        let m = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        (m(&self.config_path), m(&self.state_path))
    }

    fn load_config(&mut self) {
        self.seen_mtimes = self.mtimes();
        if !self.config_path.exists() {
            if let Some(dir) = self.config_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(&self.config_path, config::EXAMPLE) {
                (self.send)(Status::Problem(format!("cannot create config: {e}")));
            } else {
                log::info!("created {}", self.config_path.display());
            }
        }
        match Config::load(&self.config_path) {
            Ok(cfg) => {
                let remembered = std::fs::read_to_string(&self.state_path)
                    .ok()
                    .map(|s| s.trim().to_string());
                self.active = [
                    remembered,
                    Some(self.active.clone()),
                    Some(cfg.active_profile.clone()),
                ]
                .into_iter()
                .flatten()
                .find(|n| cfg.profiles.contains_key(n))
                .unwrap_or_else(|| cfg.active_profile.clone());
                self.config = Some(cfg);
                self.seen_mtimes = self.mtimes();
                self.publish_profiles();
            }
            Err(e) => {
                self.seen_mtimes = self.mtimes();
                log::error!("config: {e}");
                (self.send)(Status::Problem(format!(
                    "Config error, keeping previous settings.\n{e}"
                )));
            }
        }
    }

    fn publish_profiles(&self) {
        if let Some(cfg) = &self.config {
            (self.send)(Status::Profiles {
                names: cfg.profiles.keys().cloned().collect(),
                active: self.active.clone(),
            });
        }
    }

    fn profile(&self) -> Option<&Profile> {
        self.config.as_ref()?.profile(&self.active)
    }

    fn apply(&mut self, only: Option<&[Model]>) {
        let Some(profile) = self.profile().cloned() else {
            return;
        };
        let outcomes = config::apply_profile(&mut self.api, &profile, only);
        let failures: Vec<String> = outcomes
            .iter()
            .filter_map(|o| {
                o.result
                    .as_ref()
                    .err()
                    .map(|e| format!("{}: {} ({e})", o.model.name(), o.setting))
            })
            .collect();
        for o in &outcomes {
            match &o.result {
                Ok(()) => log::info!("{} {}: ok", o.model.name(), o.setting),
                Err(e) => log::warn!("{} {}: {e}", o.model.name(), o.setting),
            }
        }
        if !failures.is_empty() {
            (self.send)(Status::Problem(failures.join("\n")));
        }
    }

    fn read_battery(&mut self) -> Option<Battery> {
        // Prefer the cable: the reading over the dongle fails while the mouse sleeps.
        for model in [Model::ViperUltimateWired, Model::ViperUltimateWireless] {
            if !self.known.contains(&model) {
                continue;
            }
            match device::open(&mut self.api, model).and_then(|mut d| d.battery()) {
                Ok(b) => return Some(b),
                Err(e) => log::debug!("battery via {}: {e}", model.name()),
            }
        }
        None
    }

    fn update_battery(&mut self) {
        let before = self.battery;
        let now = self.read_battery();
        self.battery = now;
        (self.send)(Status::Battery(now));

        // Mouse came back (woke up or reconnected through the dongle): settings that
        // live in RAM such as lighting may have been reset.
        let first_reading = !std::mem::replace(&mut self.battery_checked, true);
        if !first_reading && before.is_none() && now.is_some() {
            let mice: Vec<Model> = self
                .known
                .iter()
                .copied()
                .filter(|m| m.kind() == Kind::Mouse)
                .collect();
            self.apply(Some(&mice));
        }

        let threshold = self
            .config
            .as_ref()
            .map_or(0, |c| c.app.battery_notify_percent);
        match now {
            Some(b)
                if threshold > 0
                    && !b.charging
                    && b.percent <= threshold
                    && !self.battery_warned =>
            {
                self.battery_warned = true;
                crate::notify(
                    "Mouse battery low",
                    &format!("Viper Ultimate at {}%.", b.percent),
                );
            }
            Some(b) if b.charging || b.percent > threshold.saturating_add(5) => {
                self.battery_warned = false
            }
            _ => {}
        }
    }
}
