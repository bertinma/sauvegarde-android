//! Commandes Tauri : fines, elles délèguent aux modules.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppError;
use crate::setup::{self, SetupPhase};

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
