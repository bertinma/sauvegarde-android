//! Suivi des téléphones branchés : état partagé et événements pour l'interface.
//!
//! Deux fils :
//! - le suivi (`host:track-devices`) met à jour `Presence` ;
//! - la publication lit les infos des téléphones prêts (avec nouvel essai chaque seconde)
//!   et émet `devices-changed` quand la liste vue par l'interface change.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::adb::device::AdbDevice;
use crate::adb::info::{DeviceInfo, read_device_info};
use crate::adb::server::AdbServer;
use crate::adb::types::{DeviceEntry, DeviceState};
use crate::backup::engine::Reconnect;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSnapshot {
    pub serial: String,
    pub state: DeviceState,
    pub info: Option<DeviceInfo>,
}

#[derive(Default)]
struct PresenceInner {
    generation: u64,
    entries: Vec<DeviceEntry>,
}

/// Dernière liste des appareils connue, partagée entre le suivi et la copie.
#[derive(Default)]
pub struct Presence {
    inner: Mutex<PresenceInner>,
    changed: Condvar,
}

impl Presence {
    pub fn update(&self, entries: &[DeviceEntry]) {
        let mut inner = self.inner.lock().unwrap();
        inner.entries = entries.to_vec();
        inner.generation += 1;
        self.changed.notify_all();
    }

    #[cfg_attr(not(test), allow(dead_code))] // interface du plan, utilisée par les tests
    pub fn is_ready(&self, serial: &str) -> bool {
        Self::ready_in(&self.inner.lock().unwrap(), serial)
    }

    fn ready_in(inner: &PresenceInner, serial: &str) -> bool {
        inner.entries.iter().any(|e| e.serial == serial && e.state == DeviceState::Device)
    }

    /// Attend que le téléphone soit de nouveau prêt ; `false` si `cancel` passe à vrai.
    pub fn wait_ready(&self, serial: &str, cancel: &AtomicBool) -> bool {
        let mut inner = self.inner.lock().unwrap();
        loop {
            if Self::ready_in(&inner, serial) {
                return true;
            }
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            inner = self.changed.wait_timeout(inner, Duration::from_millis(500)).unwrap().0;
        }
    }

    pub fn entries(&self) -> (u64, Vec<DeviceEntry>) {
        let inner = self.inner.lock().unwrap();
        (inner.generation, inner.entries.clone())
    }

    /// Attend un changement après `generation`, au plus `timeout`.
    pub fn wait_change(&self, generation: u64, timeout: Duration) {
        let inner = self.inner.lock().unwrap();
        if inner.generation == generation {
            let _ = self.changed.wait_timeout(inner, timeout);
        }
    }
}

/// Pour le moteur de copie. Juste après un débranchement, le suivi peut encore voir le
/// téléphone prêt : on lui laisse une seconde avant d'attendre son retour.
impl Reconnect for Presence {
    fn wait_ready(&self, serial: &str, cancel: &AtomicBool) -> bool {
        for _ in 0..10 {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Presence::wait_ready(self, serial, cancel)
    }
}

pub fn spawn_watcher(app: AppHandle, server: Arc<AdbServer>, presence: Arc<Presence>) {
    {
        let (app, server, presence) = (app.clone(), server.clone(), presence.clone());
        std::thread::spawn(move || track_loop(app, server, presence));
    }
    std::thread::spawn(move || publish_loop(app, server, presence));
}

fn track_loop(app: AppHandle, server: Arc<AdbServer>, presence: Arc<Presence>) {
    let mut failures = 0u32;
    loop {
        if let Err(e) = server.ensure_started() {
            failures += 1;
            if failures == 3 {
                let _ = app.emit("watch-error", AppError::new("adb-start", e.to_string()));
            }
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let result = server.track_devices(&mut |entries| {
            failures = 0;
            presence.update(&entries);
            true
        });
        if let Err(e) = result {
            log::warn!("suivi des appareils interrompu : {e}");
        }
        presence.update(&[]);
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn publish_loop(app: AppHandle, server: Arc<AdbServer>, presence: Arc<Presence>) {
    let mut infos: HashMap<String, DeviceInfo> = HashMap::new();
    let mut last: Option<Vec<DeviceSnapshot>> = None;
    loop {
        let (generation, entries) = presence.entries();
        infos.retain(|serial, _| entries.iter().any(|e| &e.serial == serial && e.state == DeviceState::Device));
        let mut missing_info = false;
        let snapshots: Vec<DeviceSnapshot> = entries
            .iter()
            .map(|e| {
                let mut info = infos.get(&e.serial).cloned();
                if info.is_none() && e.state == DeviceState::Device {
                    match AdbDevice::connect(server.clone(), &e.serial).and_then(|d| read_device_info(&d)) {
                        Ok(i) => {
                            infos.insert(e.serial.clone(), i.clone());
                            info = Some(i);
                        }
                        Err(err) => {
                            log::info!("infos de {} pas encore lisibles : {err}", e.serial);
                            missing_info = true;
                        }
                    }
                }
                DeviceSnapshot { serial: e.serial.clone(), state: e.state.clone(), info }
            })
            .collect();
        if last.as_ref() != Some(&snapshots) {
            *app.state::<AppState>().snapshots.lock().unwrap() = snapshots.clone();
            let _ = app.emit("devices-changed", &snapshots);
            last = Some(snapshots);
        }
        let wait = if missing_info { Duration::from_secs(1) } else { Duration::from_secs(30) };
        presence.wait_change(generation, wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::{DeviceEntry, DeviceState};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    fn entry(serial: &str, state: DeviceState) -> DeviceEntry {
        DeviceEntry { serial: serial.into(), state }
    }

    #[test]
    fn presence_tracks_ready_devices() {
        let p = Presence::default();
        assert!(!p.is_ready("A"));
        p.update(&[entry("A", DeviceState::Unauthorized)]);
        assert!(!p.is_ready("A"));
        p.update(&[entry("A", DeviceState::Device)]);
        assert!(p.is_ready("A"));
        p.update(&[]);
        assert!(!p.is_ready("A"));
    }

    #[test]
    fn wait_ready_returns_when_device_comes_back() {
        let p = Arc::new(Presence::default());
        let p2 = p.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            p2.update(&[entry("A", DeviceState::Device)]);
        });
        assert!(p.wait_ready("A", &AtomicBool::new(false)));
        t.join().unwrap();
    }

    #[test]
    fn wait_ready_gives_up_on_cancel() {
        let p = Presence::default();
        assert!(!p.wait_ready("A", &AtomicBool::new(true)));
    }

    #[test]
    fn entries_change_generation() {
        let p = Presence::default();
        let (g0, _) = p.entries();
        p.update(&[entry("A", DeviceState::Device)]);
        let (g1, list) = p.entries();
        assert!(g1 > g0);
        assert_eq!(list, [entry("A", DeviceState::Device)]);
    }
}
