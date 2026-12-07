//! Commandes Tauri : fines, elles délèguent aux modules.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::adb::device::AdbDevice;
use crate::adb::server::AdbServer;
use crate::adb::types::RemoteEntry;
use crate::backup::appledouble;
use crate::backup::checks::{self, FsKind, Preflight};
use crate::backup::engine::{CopyControl, run_copy};
use crate::backup::plan::{self, Rejected};
use crate::backup::registry;
use crate::catalog::{self, CategoryId, CategorySize};
use crate::error::AppError;
use crate::setup::{self, SetupPhase};
use crate::state::AppState;
use crate::thumbs;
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

// ── Parcourir ─────────────────────────────────────────────────────────────────

/// Contenu d'un dossier du téléphone, prêt à afficher.
#[tauri::command]
pub async fn list_dir(state: State<'_, AppState>, serial: String, path: String) -> Result<Vec<RemoteEntry>, AppError> {
    let dev = connect(&state, &serial)?;
    // Comme pour la copie : les données des applications restent cachées.
    let skip = catalog::skip_prefixes(CategoryId::SdCard, &state.sd_cards(&serial));
    tauri::async_runtime::spawn_blocking(move || {
        catalog::list_visible(&dev, &path, &skip).map_err(|e| {
            if e.is_disconnect() { e.into() } else { AppError::new("dir-unreadable", format!("{path} : {e}")) }
        })
    })
    .await
    .map_err(AppError::internal)?
}

/// Aperçu d'une image du téléphone, en `data:image/jpeg;base64,…`. Deux au plus en même temps.
#[tauri::command]
pub async fn get_thumbnail(
    app: AppHandle,
    state: State<'_, AppState>,
    serial: String,
    entry: RemoteEntry,
) -> Result<String, AppError> {
    if !thumbs::is_previewable(&entry.name) {
        return Err(AppError::new("read-failed", format!("pas une image : {}", entry.name)));
    }
    let dev = connect(&state, &serial)?;
    let cache_dir = app.path().app_cache_dir().map_err(AppError::internal)?.join("thumbs");
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _permit = state.previews.acquire();
        thumbs::thumbnail(&dev, &entry, &cache_dir)
    })
    .await
    .map_err(AppError::internal)??;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)))
}

// ── Préparation d'une sauvegarde ──────────────────────────────────────────────

fn dest_error(e: std::io::Error) -> AppError {
    AppError::new(checks::dest_error_code(&e), e.to_string())
}

fn existing_dir(dest: &str) -> Result<PathBuf, AppError> {
    let dest = PathBuf::from(dest);
    if dest.is_dir() { Ok(dest) } else { Err(AppError::new("dest-unavailable", "dossier introuvable")) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationInfo {
    free: u64,
    fs_kind: FsKind,
    /// Dossier déjà attribué à ce téléphone dans cette destination.
    phone_folder: Option<String>,
    /// Faux sur un disque en lecture seule (NTFS sur Mac) ou un dossier protégé.
    writable: bool,
}

#[tauri::command]
pub fn destination_info(dest: String, serial: String) -> Result<DestinationInfo, AppError> {
    let dest = existing_dir(&dest)?;
    let free = checks::free_space(&dest).map_err(dest_error)?;
    let reg = registry::load(&dest);
    Ok(DestinationInfo {
        free,
        fs_kind: checks::fs_kind(&dest),
        phone_folder: registry::folder_for(&reg, &serial),
        writable: checks::check_writable(&dest).is_ok(),
    })
}

/// Donne un nom (le dossier) au téléphone dans cette destination ; renvoie le nom retenu.
#[tauri::command]
pub fn set_phone_name(dest: String, serial: String, name: String) -> Result<String, AppError> {
    let dest = existing_dir(&dest)?;
    let mut reg = registry::load(&dest);
    let folder = registry::assign(&mut reg, &serial, &name);
    registry::save(&dest, &reg).map_err(dest_error)?;
    Ok(folder)
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Selection {
    Categories { ids: Vec<CategoryId> },
    Paths { paths: Vec<String> },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedBackup {
    to_copy_files: u64,
    to_copy_bytes: u64,
    skipped_files: u64,
    skipped_bytes: u64,
    rejected: Vec<Rejected>,
    preflight: Preflight,
    phone_folder: String,
}

fn files_for(dev: &AdbDevice, selection: Selection, sd_cards: &[String]) -> Result<Vec<RemoteEntry>, AppError> {
    let cancel = AtomicBool::new(false);
    Ok(match selection {
        Selection::Categories { ids } => catalog::collect(dev, &ids, sd_cards, &cancel)?,
        Selection::Paths { paths } => {
            // Les données des applications restent exclues, même choisies à la main.
            let skip = catalog::skip_prefixes(CategoryId::SdCard, sd_cards);
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for path in paths {
                catalog::walk(dev, &path, &skip, &cancel, &mut |e| {
                    if seen.insert(e.path.clone()) {
                        out.push(e.clone());
                    }
                })?;
            }
            out
        }
    })
}

/// Liste les fichiers choisis, construit le plan de copie et vérifie la destination.
/// Le plan est gardé pour `start_backup`.
#[tauri::command]
pub async fn prepare_backup(
    state: State<'_, AppState>,
    serial: String,
    dest: String,
    selection: Selection,
) -> Result<PreparedBackup, AppError> {
    prepare_and_keep(&state, serial, dest, selection).await
}

async fn prepare_and_keep(
    state: &AppState,
    serial: String,
    dest: String,
    selection: Selection,
) -> Result<PreparedBackup, AppError> {
    let dest = existing_dir(&dest)?;
    let dev = connect(state, &serial)?;
    let sd_cards = state.sd_cards(&serial);
    let fallback_name = state.device_info(&serial).map(|i| i.display_name).unwrap_or_default();
    let (plan, prepared) = tauri::async_runtime::spawn_blocking(move || {
        prepare(&dev, &serial, &dest, selection, &sd_cards, &fallback_name)
    })
    .await
    .map_err(AppError::internal)??;
    *state.plan.lock().unwrap() = Some(plan);
    Ok(prepared)
}

fn prepare(
    dev: &AdbDevice,
    serial: &str,
    dest: &Path,
    selection: Selection,
    sd_cards: &[String],
    fallback_name: &str,
) -> Result<(plan::CopyPlan, PreparedBackup), AppError> {
    let files = files_for(dev, selection, sd_cards)?;
    let kind = checks::fs_kind(dest);
    let tidy = appledouble::needs_cleanup(&kind);
    let mut reg = registry::load(dest);
    let folder = match registry::folder_for(&reg, serial) {
        Some(folder) => folder,
        None => {
            let folder = registry::assign(&mut reg, serial, fallback_name);
            registry::save(dest, &reg).map_err(dest_error)?;
            if tidy {
                appledouble::remove_for(&dest.join(registry::REGISTRY_FILE));
            }
            folder
        }
    };
    let today = chrono::Local::now().date_naive();
    let mut plan = plan::plan_copy(serial, &files, &dest.join(&folder), sd_cards, &plan::RealFs, today);
    plan.tidy_apple_double = tidy;
    checks::apply_fat_limit(&mut plan, &kind);
    let available = checks::free_space(dest).map_err(dest_error)?;
    let prepared = PreparedBackup {
        to_copy_files: plan.jobs.len() as u64,
        to_copy_bytes: plan.total_bytes,
        skipped_files: plan.skipped_files,
        skipped_bytes: plan.skipped_bytes,
        rejected: plan.rejected.clone(),
        preflight: checks::preflight(&plan, available, &kind),
        phone_folder: folder,
    };
    Ok((plan, prepared))
}

// ── Copie ─────────────────────────────────────────────────────────────────────

/// Lance la copie du plan préparé. Émet `copy-event` pendant la copie, puis `copy-finished`.
#[tauri::command]
pub fn start_backup(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    let mut running = state.copy.lock().unwrap();
    if running.is_some() {
        return Err(AppError::internal("copie déjà en cours"));
    }
    let serial = state.plan.lock().unwrap().as_ref().map(|p| p.serial.clone());
    let serial = serial.ok_or_else(|| AppError::internal("aucune sauvegarde préparée"))?;
    let dev = connect(&state, &serial)?;
    let Some(plan) = state.plan.lock().unwrap().take() else {
        return Err(AppError::internal("aucune sauvegarde préparée"));
    };
    // L'analyse des catégories n'a plus d'intérêt et ralentirait la copie.
    state.scan_cancel.lock().unwrap().store(true, Ordering::Relaxed);
    let ctl = Arc::new(CopyControl::default());
    *running = Some(ctl.clone());
    let presence = state.presence.clone();
    std::thread::spawn(move || {
        // L'ordinateur ne se met pas en veille tant que ce garde existe.
        let _awake = keepawake::Builder::default()
            .idle(true)
            .reason("Sauvegarde en cours")
            .app_name("Sauvegarde Android")
            .app_reverse_domain("fr.sauvegardeandroid.desktop")
            .create()
            .map_err(|e| log::warn!("mise en veille non bloquée : {e}"))
            .ok();
        let report = run_copy(&dev, &plan, &ctl, presence.as_ref(), &mut |event| {
            let _ = app.emit("copy-event", event);
        });
        let state = app.state::<AppState>();
        *state.copy.lock().unwrap() = None;
        *state.last_report.lock().unwrap() = Some(report.clone());
        let _ = app.emit("copy-finished", report);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_backup(state: State<'_, AppState>) {
    if let Some(ctl) = state.copy.lock().unwrap().as_ref() {
        ctl.cancel.store(true, Ordering::Relaxed);
    }
}

/// Prépare une nouvelle copie des seuls fichiers en échec lors de la dernière copie.
#[tauri::command]
pub async fn retry_failed(
    state: State<'_, AppState>,
    serial: String,
    dest: String,
) -> Result<PreparedBackup, AppError> {
    let paths: Vec<String> = state
        .last_report
        .lock()
        .unwrap()
        .as_ref()
        .map(|r| r.failed.iter().map(|f| f.remote.clone()).collect())
        .unwrap_or_default();
    if paths.is_empty() {
        return Err(AppError::internal("aucun échec à réessayer"));
    }
    prepare_and_keep(&state, serial, dest, Selection::Paths { paths }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Avec l'émulateur rempli (scripts/seed-emulator.sh) :
    /// `ADB_PATH=… ADB_SERIAL=emulator-5554 [ADB_DEST=/Volumes/FATTEST] cargo test -- --ignored live_`
    #[test]
    #[ignore]
    fn live_prepare_backup_plans_every_file() {
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let tmp = tempfile::tempdir().unwrap();
        let dest = std::env::var("ADB_DEST").map(PathBuf::from).unwrap_or_else(|_| tmp.path().to_path_buf());
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let dev = AdbDevice::connect(server, &serial).unwrap();
        let all = Selection::Categories { ids: catalog::SCAN_ORDER.to_vec() };
        let (plan, prepared) = prepare(&dev, &serial, &dest, all, &[], "Google Pixel").unwrap();
        let kind = checks::fs_kind(&dest);
        eprintln!(
            "{kind:?} : {} à copier ({} octets), {} déjà là, rejetés {:?}, place {:?}",
            prepared.to_copy_files,
            prepared.to_copy_bytes,
            prepared.skipped_files,
            prepared.rejected,
            prepared.preflight
        );
        assert_eq!(
            registry::folder_for(&registry::load(&dest), &serial).as_deref(),
            Some(prepared.phone_folder.as_str())
        );
        assert!(plan.jobs.iter().all(|j| j.local.starts_with(dest.join(&prepared.phone_folder))));
        assert!(plan.jobs.iter().all(|j| !j.remote.contains("/Android/data/") && !j.remote.contains(".trashed-")));
        let planned = prepared.to_copy_files + prepared.skipped_files + prepared.rejected.len() as u64;
        assert_eq!(planned, 68);
        if kind == FsKind::Fat {
            assert!(
                prepared.rejected.iter().any(|r| r.remote.ends_with("Movies/grosse-video.mp4")),
                "{:?}",
                prepared.rejected
            );
        }
    }

    /// « Parcourir » sur l'émulateur : liste de DCIM/Camera, trois aperçus, puis copie de ces trois fichiers.
    #[test]
    #[ignore]
    fn live_browse_previews_then_copy_selection() {
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let dev = AdbDevice::connect(server, &serial).unwrap();
        let skip = catalog::skip_prefixes(CategoryId::SdCard, &[]);

        let root = catalog::list_visible(&dev, "/sdcard", &skip).unwrap();
        let names: Vec<&str> = root.iter().map(|e| e.name.as_str()).collect();
        eprintln!("/sdcard : {names:?}");
        assert!(names.contains(&"DCIM") && !names.iter().any(|n| n.starts_with('.')));
        let android = catalog::list_visible(&dev, "/sdcard/Android", &skip).unwrap();
        assert!(android.iter().all(|e| e.name != "data" && e.name != "obb"), "{android:?}");

        let camera = catalog::list_visible(&dev, "/sdcard/DCIM/Camera", &skip).unwrap();
        let picked: Vec<_> = camera.iter().filter(|e| thumbs::is_previewable(&e.name)).take(3).cloned().collect();
        assert_eq!(picked.len(), 3, "{camera:?}");
        let cache = tempfile::tempdir().unwrap();
        for e in &picked {
            let started = Instant::now();
            let jpeg = thumbs::thumbnail(&dev, e, cache.path()).unwrap();
            let img = image::load_from_memory(&jpeg).unwrap();
            eprintln!("{} : {}×{} en {:?}", e.name, img.width(), img.height(), started.elapsed());
            assert!(img.width() <= 256 && img.height() <= 256);
        }
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 3);

        let tmp = tempfile::tempdir().unwrap();
        let paths = picked.iter().map(|e| e.path.clone()).collect();
        let (plan, prepared) = prepare(&dev, &serial, tmp.path(), Selection::Paths { paths }, &[], "Test").unwrap();
        assert_eq!(prepared.to_copy_files, 3);
        let report = run_copy(&dev, &plan, &CopyControl::default(), &NoReconnect, &mut |_| {});
        assert_eq!(report.copied_files, 3, "{report:?}");
        for e in &picked {
            let local = tmp.path().join(&prepared.phone_folder).join("DCIM/Camera").join(&e.name);
            assert_eq!(std::fs::metadata(&local).unwrap().len(), e.size, "{}", local.display());
        }
    }

    struct NoReconnect;
    impl crate::backup::engine::Reconnect for NoReconnect {
        fn wait_ready(&self, _: &str, _: &AtomicBool) -> bool {
            false
        }
    }

    /// Copie réelle depuis l'émulateur (sans les photos : la vidéo de 4,7 Go), puis
    /// deuxième préparation : tout est déjà là.
    #[test]
    #[ignore]
    fn live_copy_then_nothing_left() {
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let tmp = tempfile::tempdir().unwrap();
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let dev = AdbDevice::connect(server, &serial).unwrap();
        let ids = vec![
            CategoryId::Whatsapp,
            CategoryId::Documents,
            CategoryId::Downloads,
            CategoryId::Music,
            CategoryId::Other,
        ];
        let (plan, prepared) =
            prepare(&dev, &serial, tmp.path(), Selection::Categories { ids: ids.clone() }, &[], "Test").unwrap();
        assert!(prepared.to_copy_files > 0);
        let ctl = CopyControl::default();
        let mut events = 0;
        let report = run_copy(&dev, &plan, &ctl, &NoReconnect, &mut |_| events += 1);
        eprintln!("{report:?} ({events} événements)");
        assert_eq!(report.copied_files, prepared.to_copy_files);
        assert!(report.failed.is_empty() && report.stopped.is_none() && !report.cancelled);
        for job in &plan.jobs {
            let meta = std::fs::metadata(&job.local).unwrap_or_else(|e| panic!("{} : {e}", job.local.display()));
            assert_eq!(meta.len(), job.size, "{}", job.remote);
            assert_eq!(
                filetime::FileTime::from_last_modification_time(&meta).unix_seconds(),
                job.mtime,
                "{}",
                job.remote
            );
            assert!(!crate::backup::engine::part_path(&job.local).exists());
        }
        let (_, again) = prepare(&dev, &serial, tmp.path(), Selection::Categories { ids }, &[], "Test").unwrap();
        assert_eq!(again.to_copy_files, 0);
        assert_eq!(again.skipped_files, prepared.to_copy_files);
    }

    /// Sur un disque FAT32 ou exFAT vide (`ADB_DEST`, sur Mac), la copie ne laisse aucun
    /// fichier caché `._nom` à côté de ce qu'elle crée.
    #[test]
    #[ignore]
    fn live_fat_disk_gets_no_apple_double_files() {
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let dest = PathBuf::from(std::env::var("ADB_DEST").expect("ADB_DEST"));
        assert!(appledouble::needs_cleanup(&checks::fs_kind(&dest)), "ADB_DEST : un disque FAT32 ou exFAT, sur Mac");
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let dev = AdbDevice::connect(server, &serial).unwrap();
        let paths = vec!["/sdcard/Documents".to_string(), "/sdcard/Music".to_string()];
        let (plan, prepared) = prepare(&dev, &serial, &dest, Selection::Paths { paths }, &[], "Test").unwrap();
        assert!(prepared.to_copy_files > 0);
        let report = run_copy(&dev, &plan, &CopyControl::default(), &NoReconnect, &mut |_| {});
        assert_eq!(report.copied_files, prepared.to_copy_files);
        let mut left = Vec::new();
        let mut stack = vec![dest.clone()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("._") {
                    left.push(e.path());
                } else if e.path().is_dir() && name != ".fseventsd" {
                    stack.push(e.path());
                }
            }
        }
        assert!(left.is_empty(), "{left:#?}");
    }

    /// Note chaque échec de lecture, pour voir ce que renvoie l'émulateur pendant une coupure.
    struct LoggingDevice<'a>(&'a AdbDevice, std::time::Instant);
    impl crate::adb::device::Device for LoggingDevice<'_> {
        fn serial(&self) -> &str {
            self.0.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<crate::adb::types::RemoteEntry>, crate::adb::AdbError> {
            let r = self.0.list(dir);
            if let Err(e) = &r {
                eprintln!("{:>6.1}s list {dir} : {e:?}", self.1.elapsed().as_secs_f32());
            }
            r
        }
        fn stat(&self, path: &str) -> Result<Option<crate::adb::types::RemoteStat>, crate::adb::AdbError> {
            self.0.stat(path)
        }
        fn pull(
            &self,
            path: &str,
            sink: &mut dyn std::io::Write,
            on_bytes: &mut dyn FnMut(u64),
        ) -> Result<u64, crate::adb::AdbError> {
            eprintln!("{:>6.1}s pull {path}", self.1.elapsed().as_secs_f32());
            let r = self.0.pull(path, sink, on_bytes);
            if let Err(e) = &r {
                eprintln!(
                    "{:>6.1}s   échec : {e:?} (déconnexion : {})",
                    self.1.elapsed().as_secs_f32(),
                    e.is_disconnect()
                );
            }
            r
        }
        fn shell(&self, cmd: crate::adb::device::ReadOnlyCmd) -> Result<String, crate::adb::AdbError> {
            self.0.shell(cmd)
        }
    }

    /// Comme `Presence`, mais en interrogeant le serveur (pas de fil de suivi dans un test).
    struct PollReconnect(Arc<AdbServer>, std::time::Instant);
    impl crate::backup::engine::Reconnect for PollReconnect {
        fn wait_ready(&self, serial: &str, cancel: &std::sync::atomic::AtomicBool) -> bool {
            std::thread::sleep(std::time::Duration::from_secs(1));
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return false;
                }
                let list = self.0.devices().unwrap_or_default();
                if list.iter().any(|d| d.serial == serial && d.state == crate::adb::types::DeviceState::Device) {
                    eprintln!("{:>6.1}s téléphone de nouveau prêt", self.1.elapsed().as_secs_f32());
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }

    /// Coupe l'émulateur pendant la copie de la vidéo de 4,7 Go, puis le relance : la copie
    /// doit se mettre en pause, reprendre et aller au bout, sans échec. Arrête et relance
    /// vraiment l'émulateur (scripts/start-emulator.sh) ; demande ~10 Go libres.
    #[test]
    #[ignore]
    fn live_copy_survives_emulator_restart() {
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let tmp = tempfile::tempdir().unwrap();
        let server = Arc::new(AdbServer::new(adb.clone().into()));
        server.ensure_started().unwrap();
        let adb_dev = AdbDevice::connect(server.clone(), &serial).unwrap();
        let t0 = std::time::Instant::now();
        let dev = LoggingDevice(&adb_dev, t0);
        let paths = vec!["/sdcard/Movies/grosse-video.mp4".to_string(), "/sdcard/Music".to_string()];
        let (plan, prepared) = prepare(&adb_dev, &serial, tmp.path(), Selection::Paths { paths }, &[], "Test").unwrap();
        assert!(prepared.to_copy_files >= 2);

        // Coupure quand 400 Mo de la vidéo sont arrivés, puis relance de l'émulateur.
        let video = plan.jobs.iter().find(|j| j.remote.ends_with("grosse-video.mp4")).unwrap().local.clone();
        let part = crate::backup::engine::part_path(&video);
        let (adb2, serial2) = (adb.clone(), serial.clone());
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/start-emulator.sh");
        let killer = std::thread::spawn(move || {
            while std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) < 400_000_000 {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            eprintln!("{:>6.1}s coupure de l'émulateur", t0.elapsed().as_secs_f32());
            std::process::Command::new(&adb2).args(["-s", &serial2, "emu", "kill"]).status().unwrap();
            std::thread::sleep(std::time::Duration::from_secs(20));
            eprintln!("{:>6.1}s relance de l'émulateur", t0.elapsed().as_secs_f32());
            assert!(std::process::Command::new(script).status().unwrap().success());
            eprintln!("{:>6.1}s émulateur démarré", t0.elapsed().as_secs_f32());
        });

        let ctl = CopyControl::default();
        let report = run_copy(&dev, &plan, &ctl, &PollReconnect(server, t0), &mut |e| {
            if !matches!(e, crate::backup::engine::EngineEvent::Progress(_)) {
                eprintln!("{:>6.1}s {e:?}", t0.elapsed().as_secs_f32());
            }
        });
        killer.join().unwrap();
        eprintln!("{report:?}");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.copied_files, prepared.to_copy_files);
        assert_eq!(std::fs::metadata(&video).unwrap().len(), 4_718_592_000);
    }
}
