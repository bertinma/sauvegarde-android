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

use super::checks::dest_error_code;
use super::names::{MAX_NAME_BYTES, truncate_keep_ext};
use super::plan::{CopyJob, CopyPlan};
use crate::adb::AdbError;
use crate::adb::device::Device;

/// Tentatives pour un même fichier quand le téléphone se débranche.
const MAX_TRIES: u32 = 3;
const EMIT_EVERY: Duration = Duration::from_millis(250);
const RATE_WINDOW: Duration = Duration::from_secs(3);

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
    /// Le disque refuse ce nom de fichier : seul ce fichier est en échec.
    BadName,
    Remote(AdbError),
}

fn local_failure(e: io::Error, what: &str, path: &Path) -> Failure {
    log::warn!("{what} {} : {e}", path.display());
    if e.kind() == io::ErrorKind::InvalidFilename { Failure::BadName } else { Failure::Local(dest_error_code(&e)) }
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
    cancel: &AtomicBool,
    meter: &mut Meter,
    emit: &mut dyn FnMut(EngineEvent),
) -> Result<Copied, Failure> {
    if let Some(parent) = job.local.parent() {
        fs::create_dir_all(parent).map_err(|e| local_failure(e, "création du dossier", parent))?;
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
        loop {
            let fail = |report: &mut CopyReport, meter: &mut Meter, emit: &mut dyn FnMut(EngineEvent), reason| {
                report.failed.push(FailedFile { remote: job.remote.clone(), reason });
                meter.finish_file(job.size, emit);
                meter.reset_rate();
            };
            match copy_one(dev, job, &ctl.cancel, &mut meter, emit) {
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
                    report.stopped = Some(code);
                    break 'jobs;
                }
                Err(Failure::BadName) => {
                    fail(&mut report, &mut meter, emit, "bad-name");
                    break;
                }
                Err(Failure::Remote(e)) if e.is_disconnect() => {
                    meter.rewind_file();
                    tries += 1;
                    if tries >= MAX_TRIES {
                        fail(&mut report, &mut meter, emit, "device-gone");
                        break;
                    }
                    emit(EngineEvent::Paused);
                    if !reconnect.wait_ready(&plan.serial, &ctl.cancel) {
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

    /// Téléphone qui se débranche à chaque lecture.
    struct FlakyDevice;
    impl Device for FlakyDevice {
        fn serial(&self) -> &str {
            "S"
        }
        fn list(&self, _: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            Ok(vec![])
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
