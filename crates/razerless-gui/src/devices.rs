//! Device thread for the settings window: applies settings live and reports status.

use razer_core::config::{self, Profile};
use razer_core::device::{self, Model};
use razer_core::{Battery, HidApi, Kind};
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Request {
    /// Apply the parts of `profile` for these device kinds.
    Apply {
        profile: Profile,
        kinds: Vec<Kind>,
    },
    Refresh,
}

#[derive(Default, Clone)]
pub struct DeviceStatus {
    pub connected: Vec<Model>,
    pub firmware: BTreeMap<Model, String>,
    pub battery: Option<Battery>,
    pub busy: bool,
    /// Errors from the last apply, if any.
    pub last_errors: Vec<String>,
    pub hid_error: Option<String>,
}

impl DeviceStatus {
    pub fn has(&self, kind: Kind) -> bool {
        self.connected.iter().any(|m| m.kind() == kind)
    }
    pub fn describe(&self, kind: Kind) -> String {
        let found: Vec<String> = self
            .connected
            .iter()
            .filter(|m| m.kind() == kind)
            .map(|m| match self.firmware.get(m) {
                Some(fw) => format!("{} (firmware {fw})", m.name()),
                None => m.name().to_string(),
            })
            .collect();
        if found.is_empty() {
            "Not connected".into()
        } else {
            found.join(", ")
        }
    }
}

pub type Shared = Arc<Mutex<DeviceStatus>>;

pub fn spawn(repaint: impl Fn() + Send + 'static) -> (Sender<Request>, Shared) {
    let (tx, rx) = std::sync::mpsc::channel();
    let shared: Shared = Arc::default();
    let s = shared.clone();
    std::thread::Builder::new()
        .name("devices".into())
        .spawn(move || run(rx, s, repaint))
        .expect("spawn device thread");
    (tx, shared)
}

fn run(rx: Receiver<Request>, shared: Shared, repaint: impl Fn()) {
    let mut api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            shared.lock().unwrap().hid_error = Some(e.to_string());
            repaint();
            return;
        }
    };
    let mut last_scan = Instant::now() - Duration::from_secs(60);
    loop {
        let req = match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(r) => Some(r),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Coalesce: when the user drags a slider many requests queue up; keep the
        // latest per device kind only.
        let mut pending: Vec<(Profile, Vec<Kind>)> = Vec::new();
        let mut refresh = false;
        for r in req.into_iter().chain(rx.try_iter()) {
            match r {
                Request::Refresh => refresh = true,
                Request::Apply { profile, kinds } => {
                    for (_, ks) in pending.iter_mut() {
                        ks.retain(|k| !kinds.contains(k));
                    }
                    pending.retain(|(_, ks)| !ks.is_empty());
                    pending.push((profile, kinds));
                }
            }
        }

        if !pending.is_empty() {
            set(&shared, &repaint, |s| s.busy = true);
            let mut errors = Vec::new();
            for (profile, kinds) in pending {
                let models: Vec<Model> = device::connected_models(&mut api)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|m| {
                        kinds.contains(&m.kind())
                            || (kinds.contains(&Kind::Dock) && *m == Model::ViperUltimateWireless)
                    })
                    .collect();
                // Dock charging colour travels through the mouse dongle: only send the
                // dock part to the dongle when the dock section is what changed.
                let mut p = profile.clone();
                if !kinds.contains(&Kind::Keyboard) {
                    p.keyboard = None;
                }
                if !kinds.contains(&Kind::Mouse) {
                    p.mouse = None;
                }
                if !kinds.contains(&Kind::Dock) {
                    p.dock = None;
                }
                for o in config::apply_profile(&mut api, &p, Some(&models)) {
                    if let Err(e) = o.result {
                        errors.push(format!("{} – {}: {e}", o.model.name(), o.setting));
                    }
                }
            }
            set(&shared, &repaint, |s| {
                s.busy = false;
                s.last_errors = errors;
            });
        }

        if refresh || last_scan.elapsed() > Duration::from_secs(10) {
            last_scan = Instant::now();
            scan(&mut api, &shared, &repaint);
        }
    }
}

fn set(shared: &Shared, repaint: &impl Fn(), f: impl FnOnce(&mut DeviceStatus)) {
    f(&mut shared.lock().unwrap());
    repaint();
}

fn scan(api: &mut HidApi, shared: &Shared, repaint: &impl Fn()) {
    let connected = device::connected_models(api).unwrap_or_default();
    let mut firmware = BTreeMap::new();
    let mut battery = None;
    for &m in &connected {
        if let Ok(mut d) = device::open(api, m) {
            if let Ok(fw) = d.firmware() {
                firmware.insert(m, fw);
            }
            if m.kind() == Kind::Mouse && battery.is_none() {
                battery = d.battery().ok();
            }
        }
    }
    set(shared, repaint, |s| {
        s.connected = connected;
        s.firmware = firmware;
        s.battery = battery;
    });
}
