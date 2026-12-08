//! Moteur de copie : téléphone → disque, fichier par fichier.
//!
//! Chaque fichier est écrit dans `nom.part`, puis renommé, puis daté comme sur le téléphone :
//! un fichier au nom final est toujours complet.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use filetime::FileTime;
use serde::Serialize;

use super::appledouble;
use super::checks::dest_error_code;
use super::names::{MAX_NAME_BYTES, truncate_keep_ext};
use super::plan::{CopyJob, CopyPlan};
use crate::adb::AdbError;
use crate::adb::device::Device;

/// Tentatives ratées d'affilée, pour un même fichier, avant de l'abandonner. Une tentative
/// qui va plus loin que toutes les précédentes remet le compte à un : seul un fichier qui
/// coupe la liaison sans jamais avancer (lecture qui plante toujours au même endroit) est
/// abandonné, pas une grosse vidéo copiée avec un câble qui lâche de temps en temps.
const MAX_TRIES: u32 = 3;
const EMIT_EVERY: Duration = Duration::from_millis(250);
const RATE_WINDOW: Duration = Duration::from_secs(3);
const STORAGE_POLL: Duration = if cfg!(test) { Duration::from_millis(1) } else { Duration::from_millis(500) };

#[derive(Default)]
pub struct CopyControl {
    pub cancel: AtomicBool,
}

/// Attente du retour du téléphone après un débranchement.
pub trait Reconnect: Send + Sync {
    /// `true` quand le téléphone est de retour ; `false` si `cancel` passe à vrai.
    fn wait_ready(&self, serial: &str, cancel: &AtomicBool) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u64,
    pub files_total: u64,
    pub current_file: String,
    pub bytes_per_sec: u64,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EngineEvent {
    Progress(Progress),
    Paused,
    Resumed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedFile {
    pub remote: String,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyReport {
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub already_present: u64,
    pub failed: Vec<FailedFile>,
    pub cancelled: bool,
    /// Copie arrêtée à cause de la destination : `"dest-full"`, `"dest-unavailable"`…
    pub stopped: Option<&'static str>,
    pub phone_root: PathBuf,
}

/// Pourquoi l'écriture dans le fichier local s'est arrêtée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SinkFailure {
    Cancelled,
    Local(&'static str),
}

/// Fichier local qui garde la trace de ses propres erreurs : sans lui, un disque plein
/// ressemblerait à une erreur de lecture du téléphone (les deux arrivent en `AdbError::Io`).
/// Vérifie aussi l'annulation avant chaque bloc.
pub(crate) struct Sink<'a, W: Write> {
    inner: W,
    cancel: &'a AtomicBool,
    failure: Option<SinkFailure>,
    error: Option<io::Error>,
}

impl<'a, W: Write> Sink<'a, W> {
    pub(crate) fn new(inner: W, cancel: &'a AtomicBool) -> Self {
        Self { inner, cancel, failure: None, error: None }
    }

    pub(crate) fn failure(&self) -> Option<SinkFailure> {
        self.failure
    }

    fn record(&mut self, e: io::Error) -> io::Error {
        self.failure = Some(SinkFailure::Local(dest_error_code(&e)));
        let copy = io::Error::new(e.kind(), e.to_string());
        self.error = Some(e);
        copy
    }
}

impl<W: Write> Write for Sink<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            self.failure = Some(SinkFailure::Cancelled);
            return Err(io::Error::other("copie annulée"));
        }
        self.inner.write(buf).map_err(|e| self.record(e))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().map_err(|e| self.record(e))
    }
}

/// Avancement : octets traités (copiés, ou comptés comme faits pour un fichier en échec).
struct Meter {
    bytes_total: u64,
    files_total: u64,
    bytes_done: u64,
    files_done: u64,
    file_bytes: u64,
    current: String,
    last_emit: Option<Instant>,
    samples: VecDeque<(Instant, u64)>,
}

impl Meter {
    fn new(bytes_total: u64, files_total: u64) -> Self {
        Self {
            bytes_total,
            files_total,
            bytes_done: 0,
            files_done: 0,
            file_bytes: 0,
            current: String::new(),
            last_emit: None,
            samples: VecDeque::new(),
        }
    }

    fn start_file(&mut self, remote: &str) {
        self.current = remote.to_string();
        self.file_bytes = 0;
    }

    fn add(&mut self, n: u64, emit: &mut dyn FnMut(EngineEvent)) {
        self.bytes_done += n;
        self.file_bytes += n;
        self.tick(false, emit);
    }

    /// Le fichier en cours va être relu depuis le début.
    fn rewind_file(&mut self) {
        self.bytes_done -= self.file_bytes;
        self.file_bytes = 0;
    }

    /// Fichier terminé (copié ou en échec) : il compte pour sa taille prévue.
    fn finish_file(&mut self, size: u64, emit: &mut dyn FnMut(EngineEvent)) {
        self.bytes_done = self.bytes_done - self.file_bytes + size;
        self.file_bytes = 0;
        self.files_done += 1;
        self.tick(false, emit);
    }

    /// Après une pause ou un saut, le débit repart de zéro.
    fn reset_rate(&mut self) {
        self.samples.clear();
    }

    fn tick(&mut self, force: bool, emit: &mut dyn FnMut(EngineEvent)) {
        let now = Instant::now();
        if !force && self.last_emit.is_some_and(|t| now.duration_since(t) < EMIT_EVERY) {
            return;
        }
        self.last_emit = Some(now);
        while self.samples.front().is_some_and(|&(t, _)| now.duration_since(t) > RATE_WINDOW) {
            self.samples.pop_front();
        }
        self.samples.push_back((now, self.bytes_done));
        emit(EngineEvent::Progress(self.progress(now)));
    }

    fn progress(&self, now: Instant) -> Progress {
        let bytes_per_sec = match self.samples.front() {
            Some(&(t, bytes)) if now.duration_since(t) >= Duration::from_millis(500) => {
                (self.bytes_done.saturating_sub(bytes) as f64 / now.duration_since(t).as_secs_f64()) as u64
            }
            _ => 0,
        };
        let remaining = self.bytes_total.saturating_sub(self.bytes_done);
        let eta_secs = if remaining == 0 {
            Some(0)
        } else if bytes_per_sec > 0 {
            Some(remaining.div_ceil(bytes_per_sec))
        } else {
            None
        };
        Progress {
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
            files_done: self.files_done,
            files_total: self.files_total,
            current_file: self.current.clone(),
            bytes_per_sec,
            eta_secs,
        }
    }
}

enum Copied {
    Done(u64),
    /// Un fichier du même nom est apparu entre la préparation et la copie : on n'écrase pas.
    AlreadyThere,
}

enum Failure {
    Cancelled,
    /// La destination ne répond plus : toute la copie s'arrête.
    Local(&'static str),
    /// Le disque refuse ce fichier-là (nom interdit, 4 Go ou plus sur FAT32) : seul ce fichier
    /// est en échec, avec cette raison.
    Refused(&'static str),
    Remote(AdbError),
}

fn local_failure(e: io::Error, what: &str, path: &Path) -> Failure {
    log::warn!("{what} {} : {e}", path.display());
    match e.kind() {
        io::ErrorKind::InvalidFilename => Failure::Refused("bad-name"),
        // Le contrôle d'avant la copie écarte ces fichiers, sauf quand Android 10 ou plus
        // ancien donne une taille tronquée à 32 bits : FAT32 les refuse alors en cours d'écriture.
        io::ErrorKind::FileTooLarge => Failure::Refused("too-big-for-fat"),
        _ => Failure::Local(dest_error_code(&e)),
    }
}

/// Racine du stockage qui contient `remote` : la mémoire du téléphone ou une carte SD.
fn storage_root(remote: &str) -> &str {
    match remote.strip_prefix("/storage/").and_then(|rest| rest.find('/')) {
        Some(end) => &remote[.."/storage/".len() + end],
        None => "/sdcard",
    }
}

/// Après un redémarrage, adb revoit le téléphone avant que son stockage soit monté (ou,
/// sur un vrai téléphone, déverrouillé) : tout y semble alors introuvable. On attend que
/// la racine liste quelque chose ; `false` si `cancel` passe à vrai.
fn wait_storage(dev: &dyn Device, remote: &str, cancel: &AtomicBool) -> bool {
    let root = storage_root(remote);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if matches!(dev.list(root), Ok(entries) if !entries.is_empty()) {
            return true;
        }
        std::thread::sleep(STORAGE_POLL);
    }
}

/// Le dossier choisi (celui qui contient le dossier du téléphone) a disparu : disque débranché.
/// Sur Mac, recréer `/Volumes/DISQUE` est refusé, ce qui ressemblerait à un disque en lecture seule.
fn destination_gone(plan: &CopyPlan) -> bool {
    plan.phone_root.parent().is_some_and(|dest| !dest.exists())
}

/// Crée `dir` et ses parents ; renvoie ceux qui n'existaient pas, du plus haut au plus bas.
fn create_dirs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut missing: Vec<PathBuf> = dir.ancestors().take_while(|d| !d.exists()).map(Path::to_path_buf).collect();
    missing.reverse();
    fs::create_dir_all(dir)?;
    Ok(missing)
}

/// `nom.part` à côté du fichier final, raccourci si besoin pour rester sous 255 octets.
pub(crate) fn part_path(local: &Path) -> PathBuf {
    let name = local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let part = format!("{}.part", truncate_keep_ext(&name, MAX_NAME_BYTES - ".part".len()));
    local.with_file_name(part)
}

fn copy_one(
    dev: &dyn Device,
    job: &CopyJob,
    tidy: bool,
    cancel: &AtomicBool,
    meter: &mut Meter,
    emit: &mut dyn FnMut(EngineEvent),
) -> Result<Copied, Failure> {
    if let Some(parent) = job.local.parent() {
        let created = create_dirs(parent).map_err(|e| local_failure(e, "création du dossier", parent))?;
        if tidy {
            created.iter().for_each(|d| appledouble::remove_for(d));
        }
    }
    let part = part_path(&job.local);
    let file = File::create(&part).map_err(|e| local_failure(e, "création de", &part))?;
    let mut sink = Sink::new(file, cancel);
    let pulled = dev.pull(&job.remote, &mut sink, &mut |n| meter.add(n, emit));
    let failure = sink.failure();
    let Sink { inner: file, error, .. } = sink;
    let n = match pulled {
        Ok(n) => n,
        Err(e) => {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err(match (failure, error) {
                (Some(SinkFailure::Cancelled), _) => Failure::Cancelled,
                (Some(SinkFailure::Local(_)), Some(err)) => local_failure(err, "écriture de", &part),
                (Some(SinkFailure::Local(code)), None) => Failure::Local(code),
                (None, _) => Failure::Remote(e),
            });
        }
    };
    let finish = (|| -> io::Result<bool> {
        file.sync_all()?;
        drop(file);
        if job.local.exists() {
            fs::remove_file(&part)?;
            return Ok(false);
        }
        fs::rename(&part, &job.local)?;
        Ok(true)
    })();
    match finish {
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(local_failure(e, "finalisation de", &job.local))
        }
        Ok(false) => Ok(Copied::AlreadyThere),
        Ok(true) => {
            if let Err(e) = filetime::set_file_mtime(&job.local, FileTime::from_unix_time(job.mtime, 0)) {
                log::warn!("date non réglée sur {} : {e}", job.local.display());
            }
            if tidy {
                appledouble::remove_for(&job.local);
            }
            Ok(Copied::Done(n))
        }
    }
}

/// Copie tout le plan, dans l'ordre. Ne s'arrête avant la fin que sur annulation
/// ou si la destination ne répond plus.
pub fn run_copy(
    dev: &dyn Device,
    plan: &CopyPlan,
    ctl: &CopyControl,
    reconnect: &dyn Reconnect,
    emit: &mut dyn FnMut(EngineEvent),
) -> CopyReport {
    let mut report = CopyReport {
        copied_files: 0,
        copied_bytes: 0,
        already_present: plan.skipped_files,
        failed: plan.rejected.iter().map(|r| FailedFile { remote: r.remote.clone(), reason: r.reason }).collect(),
        cancelled: false,
        stopped: None,
        phone_root: plan.phone_root.clone(),
    };
    let mut meter = Meter::new(plan.total_bytes, plan.jobs.len() as u64);

    'jobs: for job in &plan.jobs {
        if ctl.cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        meter.start_file(&job.remote);
        let mut tries = 0;
        let mut furthest = 0;
        loop {
            let fail = |report: &mut CopyReport, meter: &mut Meter, emit: &mut dyn FnMut(EngineEvent), reason| {
                report.failed.push(FailedFile { remote: job.remote.clone(), reason });
                meter.finish_file(job.size, emit);
                meter.reset_rate();
            };
            match copy_one(dev, job, plan.tidy_apple_double, &ctl.cancel, &mut meter, emit) {
                Ok(Copied::Done(n)) => {
                    report.copied_files += 1;
                    report.copied_bytes += n;
                    meter.finish_file(job.size, emit);
                    break;
                }
                Ok(Copied::AlreadyThere) => {
                    report.already_present += 1;
                    meter.finish_file(job.size, emit);
                    break;
                }
                Err(Failure::Cancelled) => {
                    report.cancelled = true;
                    break 'jobs;
                }
                Err(Failure::Local(code)) => {
                    report.stopped = Some(if destination_gone(plan) { "dest-unavailable" } else { code });
                    break 'jobs;
                }
                Err(Failure::Refused(reason)) => {
                    fail(&mut report, &mut meter, emit, reason);
                    break;
                }
                Err(Failure::Remote(e)) if e.is_disconnect() => {
                    if meter.file_bytes > furthest {
                        furthest = meter.file_bytes;
                        tries = 0;
                    }
                    meter.rewind_file();
                    tries += 1;
                    if tries >= MAX_TRIES {
                        fail(&mut report, &mut meter, emit, "device-gone");
                        break;
                    }
                    emit(EngineEvent::Paused);
                    if !reconnect.wait_ready(&plan.serial, &ctl.cancel) || !wait_storage(dev, &job.remote, &ctl.cancel)
                    {
                        report.cancelled = true;
                        break 'jobs;
                    }
                    emit(EngineEvent::Resumed);
                    meter.reset_rate();
                }
                Err(Failure::Remote(e)) => {
                    log::warn!("lecture de {} : {e}", job.remote);
                    fail(&mut report, &mut meter, emit, "read-failed");
                    break;
                }
            }
        }
    }
    meter.tick(true, emit);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::AdbError;
    use crate::adb::device::{Device, ReadOnlyCmd};
    use crate::adb::mem::MemDevice;
    use crate::adb::types::{EntryKind, RemoteEntry, RemoteStat};
    use crate::backup::plan::{CopyPlan, RealFs, Rejected, plan_copy};
    use chrono::NaiveDate;
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const MTIME: i64 = 1_600_000_000;

    struct FakeReconnect {
        answer: bool,
        calls: AtomicUsize,
    }
    impl FakeReconnect {
        fn new(answer: bool) -> Self {
            Self { answer, calls: AtomicUsize::new(0) }
        }
    }
    impl Reconnect for FakeReconnect {
        fn wait_ready(&self, _serial: &str, _cancel: &AtomicBool) -> bool {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer
        }
    }

    /// Téléphone qui se débranche à chaque lecture (son stockage, lui, répond).
    struct FlakyDevice;
    impl Device for FlakyDevice {
        fn serial(&self) -> &str {
            "S"
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            Ok(vec![entry(&format!("{dir}/DCIM"), 0)])
        }
        fn stat(&self, _: &str) -> Result<Option<RemoteStat>, AdbError> {
            Ok(None)
        }
        fn pull(&self, _: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            sink.write_all(b"ab")?;
            on_bytes(2);
            Err(AdbError::Io(std::io::ErrorKind::ConnectionReset.into()))
        }
        fn shell(&self, _: ReadOnlyCmd) -> Result<String, AdbError> {
            Ok(String::new())
        }
    }

    /// Téléphone qui redémarre pendant la copie : la première lecture est coupée, puis adb
    /// le revoit avant que son stockage soit monté. Pendant `not_ready` opérations, tout
    /// semble vide ou introuvable (ce qu'on observe sur l'émulateur pendant ~7 s).
    struct RebootingDevice {
        inner: MemDevice,
        cut: AtomicBool,
        not_ready: AtomicUsize,
    }
    impl RebootingDevice {
        fn booting(&self) -> bool {
            self.not_ready.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok()
        }
    }
    impl Device for RebootingDevice {
        fn serial(&self) -> &str {
            self.inner.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            if self.booting() { Ok(vec![]) } else { self.inner.list(dir) }
        }
        fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
            if self.booting() { Ok(None) } else { self.inner.stat(path) }
        }
        fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            if !self.cut.swap(true, Ordering::SeqCst) {
                let result = self.inner.pull(path, sink, on_bytes);
                self.not_ready.store(3, Ordering::SeqCst);
                return result;
            }
            if self.booting() {
                return Err(AdbError::Fail("No such file or directory".into()));
            }
            self.inner.pull(path, sink, on_bytes)
        }
        fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
            self.inner.shell(cmd)
        }
    }

    /// Câble qui lâche plusieurs fois pendant un même fichier : chaque lecture est coupée
    /// après le nombre d'octets suivant de `cuts`, puis les lectures passent.
    struct LooseCable {
        inner: MemDevice,
        cuts: std::sync::Mutex<VecDeque<u64>>,
    }
    impl LooseCable {
        fn new(inner: MemDevice, cuts: &[u64]) -> Self {
            Self { inner, cuts: std::sync::Mutex::new(cuts.iter().copied().collect()) }
        }
    }
    impl Device for LooseCable {
        fn serial(&self) -> &str {
            self.inner.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            self.inner.list(dir)
        }
        fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
            self.inner.stat(path)
        }
        fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            if let Some(at) = self.cuts.lock().unwrap().pop_front() {
                self.inner.fail_next_pull(path, at);
            }
            self.inner.pull(path, sink, on_bytes)
        }
        fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
            self.inner.shell(cmd)
        }
    }

    fn entry(path: &str, size: u64) -> RemoteEntry {
        let name = path.rsplit('/').next().unwrap().to_string();
        RemoteEntry { path: path.into(), name, kind: EntryKind::File, size, mtime: MTIME }
    }

    fn plan_for(root: &Path, files: &[RemoteEntry]) -> CopyPlan {
        plan_copy("S", files, root, &[], &RealFs, NaiveDate::from_ymd_opt(2026, 12, 7).unwrap())
    }

    fn run(dev: &dyn Device, plan: &CopyPlan, reconnect: &dyn Reconnect) -> (CopyReport, Vec<EngineEvent>) {
        let ctl = CopyControl::default();
        let mut events = Vec::new();
        let report = run_copy(dev, plan, &ctl, reconnect, &mut |e| events.push(e));
        (report, events)
    }

    fn part_files(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.to_string_lossy().ends_with(".part") {
                    out.push(p.to_string_lossy().into_owned());
                }
            }
        }
        out
    }

    #[test]
    fn copies_file_with_part_then_rename_and_mtime() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"hello", MTIME);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/DCIM/a.jpg", 5)]);
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        let local = tmp.path().join("DCIM/a.jpg");
        assert_eq!(std::fs::read(&local).unwrap(), b"hello");
        let meta = std::fs::metadata(&local).unwrap();
        assert_eq!(filetime::FileTime::from_last_modification_time(&meta).unix_seconds(), MTIME);
        assert_eq!((report.copied_files, report.copied_bytes), (1, 5));
        assert!(report.failed.is_empty() && !report.cancelled && report.stopped.is_none());
        assert_eq!(report.phone_root, tmp.path());
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn disconnect_mid_file_pauses_then_resumes() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"0123456789", MTIME);
        dev.fail_next_pull("/sdcard/DCIM/a.jpg", 3);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/DCIM/a.jpg", 10)]);
        let reconnect = FakeReconnect::new(true);
        let (report, events) = run(&dev, &plan, &reconnect);
        let paused = events.iter().position(|e| *e == EngineEvent::Paused).expect("Paused");
        let resumed = events.iter().position(|e| *e == EngineEvent::Resumed).expect("Resumed");
        assert!(paused < resumed);
        assert_eq!(reconnect.calls.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read(tmp.path().join("DCIM/a.jpg")).unwrap(), b"0123456789");
        assert_eq!(report.copied_files, 1);
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn after_a_reboot_waits_for_storage_before_resuming() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = MemDevice::new("S").with_file("/sdcard/Movies/a.mp4", b"0123456789", MTIME).with_file(
            "/sdcard/Music/b.mp3",
            b"xyz",
            MTIME,
        );
        inner.fail_next_pull("/sdcard/Movies/a.mp4", 3);
        let dev = RebootingDevice { inner, cut: AtomicBool::new(false), not_ready: AtomicUsize::new(0) };
        let plan = plan_for(tmp.path(), &[entry("/sdcard/Movies/a.mp4", 10), entry("/sdcard/Music/b.mp3", 3)]);
        let (report, events) = run(&dev, &plan, &FakeReconnect::new(true));
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.copied_files, 2);
        assert_eq!(std::fs::read(tmp.path().join("Movies/a.mp4")).unwrap(), b"0123456789");
        assert!(events.contains(&EngineEvent::Resumed));
        assert!(part_files(tmp.path()).is_empty());
    }

    /// Sur FAT32/exFAT, macOS crée `._nom` à côté de chaque fichier et dossier que l'app crée.
    /// Le disque de test est en APFS : on pose ces fichiers à la main.
    fn fat_disk_with_sidecars() -> (tempfile::TempDir, MemDevice, CopyPlan) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("DCIM")).unwrap();
        for f in ["._DCIM", "._Music", "DCIM/._a.jpg", "DCIM/._autre.jpg"] {
            std::fs::write(root.join(f), b"AppleDouble").unwrap();
        }
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"a", MTIME).with_file(
            "/sdcard/Music/b.mp3",
            b"b",
            MTIME,
        );
        let plan = plan_for(root, &[entry("/sdcard/DCIM/a.jpg", 1), entry("/sdcard/Music/b.mp3", 1)]);
        (tmp, dev, plan)
    }

    #[test]
    fn on_fat_disks_the_sidecars_of_what_the_copy_creates_are_removed() {
        let (tmp, dev, mut plan) = fat_disk_with_sidecars();
        plan.tidy_apple_double = true;
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        assert_eq!(report.copied_files, 2);
        let root = tmp.path();
        // Celui du fichier copié et celui du dossier créé partent…
        assert!(!root.join("DCIM/._a.jpg").exists());
        assert!(!root.join("._Music").exists());
        // … pas ceux d'un dossier qui existait déjà ni d'un autre fichier.
        assert!(root.join("._DCIM").exists());
        assert!(root.join("DCIM/._autre.jpg").exists());
        assert_eq!(std::fs::read(root.join("DCIM/a.jpg")).unwrap(), b"a");
    }

    #[test]
    fn sidecars_are_left_alone_unless_the_plan_asks() {
        let (tmp, dev, plan) = fat_disk_with_sidecars();
        assert!(!plan.tidy_apple_double);
        run(&dev, &plan, &FakeReconnect::new(true));
        for f in ["._DCIM", "._Music", "DCIM/._a.jpg", "DCIM/._autre.jpg"] {
            assert!(tmp.path().join(f).exists(), "{f}");
        }
    }

    #[test]
    fn create_dirs_lists_the_folders_it_made_from_the_top() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join("Tel/DCIM/Camera");
        assert_eq!(create_dirs(&deep).unwrap(), [tmp.path().join("Tel"), tmp.path().join("Tel/DCIM"), deep.clone()]);
        assert!(deep.is_dir());
        assert!(create_dirs(&deep).unwrap().is_empty());
    }

    #[test]
    fn storage_root_is_internal_storage_or_the_sd_card() {
        assert_eq!(storage_root("/sdcard/DCIM/Camera/a.jpg"), "/sdcard");
        assert_eq!(storage_root("/storage/1A2B-3C4D/DCIM/a.jpg"), "/storage/1A2B-3C4D");
    }

    #[test]
    fn waiting_for_storage_gives_up_on_cancel() {
        let dev = MemDevice::new("S");
        assert!(!wait_storage(&dev, "/sdcard/a.jpg", &AtomicBool::new(true)));
    }

    #[test]
    fn cancel_while_waiting_reconnect_stops() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"0123456789", MTIME);
        dev.fail_next_pull("/sdcard/DCIM/a.jpg", 3);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/DCIM/a.jpg", 10)]);
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(false));
        assert!(report.cancelled);
        assert_eq!(report.copied_files, 0);
        assert!(!tmp.path().join("DCIM/a.jpg").exists());
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn repeated_disconnects_give_up_on_the_file_after_three_tries() {
        let tmp = tempfile::tempdir().unwrap();
        let plan = plan_for(tmp.path(), &[entry("/sdcard/a", 4), entry("/sdcard/b", 4)]);
        let reconnect = FakeReconnect::new(true);
        let (report, _) = run(&FlakyDevice, &plan, &reconnect);
        assert_eq!(report.failed.len(), 2);
        assert!(report.failed.iter().all(|f| f.reason == "device-gone"));
        assert_eq!(reconnect.calls.load(Ordering::SeqCst), 4);
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn cuts_after_real_progress_do_not_use_up_the_tries() {
        // Ce qu'on a vu sur l'émulateur : coupure, reprise qui va plus loin puis nouvelle
        // coupure, puis une coupure tout de suite après : le fichier doit quand même passer.
        let tmp = tempfile::tempdir().unwrap();
        let inner = MemDevice::new("S").with_file("/sdcard/Movies/v.mp4", b"0123456789", MTIME);
        let dev = LooseCable::new(inner, &[3, 7, 1]);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/Movies/v.mp4", 10)]);
        let reconnect = FakeReconnect::new(true);
        let (report, _) = run(&dev, &plan, &reconnect);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.copied_files, 1);
        assert_eq!(std::fs::read(tmp.path().join("Movies/v.mp4")).unwrap(), b"0123456789");
        assert_eq!(reconnect.calls.load(Ordering::SeqCst), 3);
        assert!(part_files(tmp.path()).is_empty());
    }

    /// Le serveur adb s'arrête entre deux fichiers : la copie se met en pause au lieu de
    /// marquer chaque fichier suivant en échec.
    struct ServerRestarts {
        inner: MemDevice,
        refused: AtomicUsize,
    }
    impl Device for ServerRestarts {
        fn serial(&self) -> &str {
            self.inner.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            self.inner.list(dir)
        }
        fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
            self.inner.stat(path)
        }
        fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            if self.refused.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
                return Err(AdbError::Io(std::io::ErrorKind::ConnectionRefused.into()));
            }
            self.inner.pull(path, sink, on_bytes)
        }
        fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
            self.inner.shell(cmd)
        }
    }

    #[test]
    fn a_stopped_adb_server_pauses_the_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = MemDevice::new("S").with_file("/sdcard/a", b"a", MTIME).with_file("/sdcard/b", b"b", MTIME);
        let dev = ServerRestarts { inner, refused: AtomicUsize::new(1) };
        let plan = plan_for(tmp.path(), &[entry("/sdcard/a", 1), entry("/sdcard/b", 1)]);
        let reconnect = FakeReconnect::new(true);
        let (report, events) = run(&dev, &plan, &reconnect);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.copied_files, 2);
        assert!(events.contains(&EngineEvent::Paused));
        assert_eq!(reconnect.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn cuts_that_never_get_further_give_up_after_three_tries() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = MemDevice::new("S").with_file("/sdcard/Movies/v.mp4", b"0123456789", MTIME);
        let dev = LooseCable::new(inner, &[6, 2, 4]);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/Movies/v.mp4", 10)]);
        let reconnect = FakeReconnect::new(true);
        let (report, _) = run(&dev, &plan, &reconnect);
        assert_eq!(report.failed, [FailedFile { remote: "/sdcard/Movies/v.mp4".into(), reason: "device-gone" }]);
        assert_eq!(reconnect.calls.load(Ordering::SeqCst), 2);
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn read_failure_is_recorded_and_copy_continues() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = MemDevice::new("S").with_file("/sdcard/Music/b.mp3", b"bb", MTIME);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/Music/a.mp3", 3), entry("/sdcard/Music/b.mp3", 2)]);
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        assert_eq!(report.failed, [FailedFile { remote: "/sdcard/Music/a.mp3".into(), reason: "read-failed" }]);
        assert_eq!(report.copied_files, 1);
        assert!(!tmp.path().join("Music/a.mp3").exists());
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn destination_write_error_stops_whole_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let blocked = tmp.path().join("bloque");
        std::fs::write(&blocked, b"je suis un fichier").unwrap();
        let dev = MemDevice::new("S")
            .with_file("/sdcard/DCIM/a.jpg", b"a", MTIME)
            .with_file("/sdcard/DCIM/b.jpg", b"b", MTIME)
            .with_file("/sdcard/DCIM/c.jpg", b"c", MTIME);
        let files = [entry("/sdcard/DCIM/a.jpg", 1), entry("/sdcard/DCIM/b.jpg", 1), entry("/sdcard/DCIM/c.jpg", 1)];
        let plan = plan_for(&blocked, &files);
        assert_eq!(plan.jobs.len(), 3);
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        assert_eq!(report.stopped, Some("dest-unavailable"));
        assert_eq!(report.copied_files, 0);
        assert!(report.failed.is_empty());
    }

    /// Disque débranché entre deux fichiers, sur Mac : recréer `/Volumes/DISQUE` est refusé
    /// (`/Volumes` appartient au système). Ce n'est pas un disque « en lecture seule ».
    #[cfg(unix)]
    #[test]
    fn an_unplugged_disk_is_reported_as_unavailable_not_read_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let volumes = tmp.path().join("Volumes");
        let disk = volumes.join("DISQUE");
        std::fs::create_dir_all(&disk).unwrap();
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"a", MTIME);
        let plan = plan_for(&disk.join("Tel"), &[entry("/sdcard/DCIM/a.jpg", 1)]);
        std::fs::remove_dir(&disk).unwrap();
        std::fs::set_permissions(&volumes, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        std::fs::set_permissions(&volumes, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(report.stopped, Some("dest-unavailable"));
    }

    #[test]
    fn rejected_files_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = MemDevice::new("S");
        let mut plan = plan_for(tmp.path(), &[]);
        plan.rejected.push(Rejected { remote: "/sdcard/Movies/grosse-video.mp4".into(), reason: "too-big-for-fat" });
        let (report, _) = run(&dev, &plan, &FakeReconnect::new(true));
        assert_eq!(
            report.failed,
            [FailedFile { remote: "/sdcard/Movies/grosse-video.mp4".into(), reason: "too-big-for-fat" }]
        );
    }

    #[test]
    fn progress_reaches_total() {
        let tmp = tempfile::tempdir().unwrap();
        let big = vec![7u8; 300_000];
        let dev = MemDevice::new("S").with_file("/sdcard/a", &big, MTIME).with_file("/sdcard/b", b"xyz", MTIME);
        let plan =
            plan_for(tmp.path(), &[entry("/sdcard/a", 300_000), entry("/sdcard/b", 3), entry("/sdcard/gone", 5)]);
        let (_, events) = run(&dev, &plan, &FakeReconnect::new(true));
        let last = events
            .iter()
            .rev()
            .find_map(|e| match e {
                EngineEvent::Progress(p) => Some(p.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(last.bytes_done, plan.total_bytes);
        assert_eq!(last.bytes_total, plan.total_bytes);
        assert_eq!((last.files_done, last.files_total), (3, 3));
        assert_eq!(last.eta_secs, Some(0));
    }

    #[test]
    fn cancel_mid_file_removes_part() {
        let tmp = tempfile::tempdir().unwrap();
        let big = vec![1u8; 300_000];
        let dev = MemDevice::new("S").with_file("/sdcard/a", &big, MTIME);
        let plan = plan_for(tmp.path(), &[entry("/sdcard/a", 300_000)]);
        let ctl = CopyControl::default();
        let report = run_copy(&dev, &plan, &ctl, &FakeReconnect::new(true), &mut |_| {
            ctl.cancel.store(true, Ordering::SeqCst);
        });
        assert!(report.cancelled);
        assert_eq!(report.copied_files, 0);
        assert!(!tmp.path().join("a").exists());
        assert!(part_files(tmp.path()).is_empty());
    }

    #[test]
    fn a_file_the_disk_refuses_fails_alone() {
        let refused = |kind: std::io::ErrorKind| match local_failure(kind.into(), "écriture de", Path::new("/d/a")) {
            Failure::Refused(reason) => Some(reason),
            _ => None,
        };
        assert_eq!(refused(std::io::ErrorKind::InvalidFilename), Some("bad-name"));
        // Une vidéo de plus de 4 Go que le contrôle d'avant la copie n'a pas vue (taille
        // tronquée à 32 bits par Android 10 ou plus ancien) : FAT32 la refuse en cours d'écriture.
        assert_eq!(refused(std::io::ErrorKind::FileTooLarge), Some("too-big-for-fat"));
        assert_eq!(refused(std::io::ErrorKind::StorageFull), None);
        assert_eq!(refused(std::io::ErrorKind::PermissionDenied), None);
    }

    #[test]
    fn sink_keeps_local_write_errors_apart() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let cancel = AtomicBool::new(false);
        let mut sink = Sink::new(Full, &cancel);
        assert!(sink.write_all(b"x").is_err());
        assert_eq!(sink.failure(), Some(SinkFailure::Local("dest-full")));
        let mut sink = Sink::new(Vec::new(), &cancel);
        cancel.store(true, Ordering::SeqCst);
        assert!(sink.write_all(b"x").is_err());
        assert_eq!(sink.failure(), Some(SinkFailure::Cancelled));
    }

    #[test]
    fn engine_events_serialize_with_a_type_tag() {
        assert_eq!(serde_json::to_value(EngineEvent::Paused).unwrap(), serde_json::json!({ "type": "paused" }));
        let p = Progress {
            bytes_done: 1,
            bytes_total: 2,
            files_done: 0,
            files_total: 1,
            current_file: "/sdcard/a".into(),
            bytes_per_sec: 0,
            eta_secs: None,
        };
        let v = serde_json::to_value(EngineEvent::Progress(p)).unwrap();
        assert_eq!(v["type"], "progress");
        assert_eq!(v["bytesDone"], 1);
        assert_eq!(v["currentFile"], "/sdcard/a");
    }

    #[test]
    fn part_name_fits_255_bytes() {
        assert_eq!(part_path(Path::new("/d/a.jpg")), Path::new("/d/a.jpg.part"));
        let long = format!("/d/{}.jpg", "é".repeat(125)); // 254 octets
        let part = part_path(Path::new(&long));
        let name = part.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.len() <= 255 && name.ends_with(".jpg.part"), "{name}");
    }
}
