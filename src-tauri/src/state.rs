//! État partagé de l'application (géré par Tauri).

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use crate::adb::info::DeviceInfo;
use crate::adb::server::AdbServer;
use crate::backup::engine::{CopyControl, CopyReport};
use crate::backup::plan::CopyPlan;
use crate::error::AppError;
use crate::thumbs::Limiter;
use crate::watch::{DeviceSnapshot, Presence};

#[derive(Default)]
pub struct AppState {
    /// Créé au premier `start_watch`, une fois l'outil de Google installé.
    pub server: OnceLock<Arc<AdbServer>>,
    pub presence: Arc<Presence>,
    /// Dernière liste envoyée à l'interface.
    pub snapshots: Mutex<Vec<DeviceSnapshot>>,
    /// Drapeau d'annulation de l'analyse des catégories en cours.
    pub scan_cancel: Mutex<Arc<AtomicBool>>,
    /// Plan préparé par `prepare_backup`, en attente de `start_backup`.
    pub plan: Mutex<Option<CopyPlan>>,
    /// Copie en cours (pour l'annuler).
    pub copy: Mutex<Option<Arc<CopyControl>>>,
    /// Rapport de la dernière copie (pour « Réessayer les échecs »).
    pub last_report: Mutex<Option<CopyReport>>,
    /// Aperçus en cours de calcul (deux au plus).
    pub previews: Limiter,
}

impl AppState {
    pub fn server(&self) -> Result<Arc<AdbServer>, AppError> {
        self.server.get().cloned().ok_or_else(|| AppError::new("adb-start", "suivi non démarré"))
    }

    pub fn device_info(&self, serial: &str) -> Option<DeviceInfo> {
        self.snapshots.lock().unwrap().iter().find(|s| s.serial == serial).and_then(|s| s.info.clone())
    }

    pub fn sd_cards(&self, serial: &str) -> Vec<String> {
        self.device_info(serial).map(|i| i.sd_cards).unwrap_or_default()
    }
}
