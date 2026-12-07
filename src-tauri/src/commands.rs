//! Commandes Tauri : fines, elles délèguent aux modules.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::adb::device::AdbDevice;
use crate::adb::server::AdbServer;
use crate::catalog::{self, CategorySize};
use crate::error::AppError;
use crate::setup::{self, SetupPhase};
use crate::state::AppState;
use crate::watch::{DeviceSnapshot, spawn_watcher};

pub(crate) fn data_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path().app_data_dir().map_err(AppError::internal)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    installed: bool,
}

#[tauri::command]
pub fn setup_status(app: AppHandle) -> Result<SetupStatus, AppError> {
    Ok(SetupStatus { installed: setup::is_installed(&data_dir(&app)?) })
}

/// Télécharge l'outil de Google, seulement si l'utilisateur a accepté ses conditions.
#[tauri::command]
pub async fn install_tools(app: AppHandle, accept_terms: bool) -> Result<(), AppError> {
    if !accept_terms {
        return Err(AppError::new("terms-not-accepted", "case non cochée"));
    }
    let dir = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut last: Option<(Instant, SetupPhase)> = None;
        setup::install(&dir, &mut |p| {
            // Au plus un événement toutes les 100 ms, sauf changement de phase.
            let now = Instant::now();
            let due = match last {
                Some((at, phase)) => phase != p.phase || now - at >= Duration::from_millis(100),
                None => true,
            };
            if due {
                last = Some((now, p.phase));
                let _ = app.emit("setup-progress", &p);
            }
        })
    })
    .await
    .map_err(AppError::internal)??;
    Ok(())
}

#[tauri::command]
pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

// ── Suivi des téléphones et catégories ────────────────────────────────────────

pub(crate) fn connect(state: &AppState, serial: &str) -> Result<AdbDevice, AppError> {
    Ok(AdbDevice::connect(state.server()?, serial)?)
}

/// Démarre le serveur adb et le suivi des téléphones ; sans effet s'il tourne déjà.
#[tauri::command]
pub fn start_watch(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    let dir = data_dir(&app)?;
    if !setup::is_installed(&dir) {
        return Err(AppError::new("adb-start", "outil non installé"));
    }
    let mut started = false;
    let server = state.server.get_or_init(|| {
        started = true;
        Arc::new(AdbServer::new(setup::adb_path(&dir)))
    });
    if started {
        spawn_watcher(app.clone(), server.clone(), state.presence.clone());
    }
    Ok(())
}

#[tauri::command]
pub fn current_devices(state: State<'_, AppState>) -> Vec<DeviceSnapshot> {
    state.snapshots.lock().unwrap().clone()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanEvent {
    serial: String,
    #[serde(flatten)]
    size: CategorySize,
}

/// Analyse les catégories du téléphone ; annule l'analyse précédente.
/// Émet `scan-progress` au fur et à mesure.
#[tauri::command]
pub async fn scan_categories(app: AppHandle, state: State<'_, AppState>, serial: String) -> Result<(), AppError> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut current = state.scan_cancel.lock().unwrap();
        current.store(true, Ordering::Relaxed);
        *current = cancel.clone();
    }
    let dev = connect(&state, &serial)?;
    let sd_cards = state.sd_cards(&serial);
    tauri::async_runtime::spawn_blocking(move || {
        catalog::scan_categories(&dev, &sd_cards, &cancel, &mut |size| {
            let _ = app.emit("scan-progress", ScanEvent { serial: serial.clone(), size });
        })
    })
    .await
    .map_err(AppError::internal)??;
    Ok(())
}
