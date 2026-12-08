//! Parcours des dossiers du téléphone.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use super::categories::{CategoryId, SCAN_ORDER, is_excluded_name, roots, skip_prefixes};
use crate::adb::AdbError;
use crate::adb::device::Device;
use crate::adb::types::{EntryKind, RemoteEntry};

fn is_skipped(path: &str, skip: &[String]) -> bool {
    skip.iter().any(|p| path == p || (path.starts_with(p.as_str()) && path[p.len()..].starts_with('/')))
}

/// Visite tous les fichiers sous `root`.
/// - racine absente : rien à visiter ;
/// - dossier illisible : ignoré ; téléphone débranché : l'erreur remonte ;
/// - liens symboliques et noms exclus : ignorés ;
/// - `cancel` : arrêt silencieux, l'appelant vérifie lui-même.
pub fn walk(
    dev: &dyn Device,
    root: &str,
    skip: &[String],
    cancel: &AtomicBool,
    visit: &mut dyn FnMut(&RemoteEntry),
) -> Result<(), AdbError> {
    let root = root.trim_end_matches('/');
    if is_skipped(root, skip) {
        return Ok(());
    }
    let Some(mut st) = dev.stat(root)? else { return Ok(()) };
    // En sync v1 (Android 10 ou plus ancien), `STAT` ne suit pas les liens, et `/sdcard` en
    // est un. Avec une barre finale, le téléphone suit le lien jusqu'au dossier.
    if st.kind == EntryKind::Symlink {
        let Some(target) = dev.stat(&format!("{root}/"))? else { return Ok(()) };
        st = target;
    }
    if st.kind == EntryKind::File {
        let name = root.rsplit('/').next().unwrap_or(root).to_string();
        visit(&RemoteEntry { path: root.to_string(), name, kind: st.kind, size: st.size, mtime: st.mtime });
        return Ok(());
    }
    if st.kind != EntryKind::Dir {
        return Ok(());
    }
    let mut stack = vec![root.to_string()];
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let entries = match dev.list(&dir) {
            Ok(entries) => entries,
            Err(e) if e.is_disconnect() => return Err(e),
            Err(_) => continue,
        };
        for e in entries {
            if is_excluded_name(&e.name, &e.kind) || is_skipped(&e.path, skip) {
                continue;
            }
            match e.kind {
                EntryKind::Dir => stack.push(e.path),
                EntryKind::File => visit(&e),
                EntryKind::Symlink | EntryKind::Other => {}
            }
        }
    }
    Ok(())
}

/// Contenu d'un dossier pour « Parcourir » : les dossiers puis les fichiers, triés sans tenir compte
/// de la casse. Sans fichiers cachés, noms exclus, liens ni données des applications (`skip`).
pub fn list_visible(dev: &dyn Device, dir: &str, skip: &[String]) -> Result<Vec<RemoteEntry>, AdbError> {
    let mut entries: Vec<RemoteEntry> = dev
        .list(dir)?
        .into_iter()
        .filter(|e| matches!(e.kind, EntryKind::Dir | EntryKind::File))
        .filter(|e| !e.name.starts_with('.') && !is_excluded_name(&e.name, &e.kind) && !is_skipped(&e.path, skip))
        .collect();
    entries.sort_by_cached_key(|e| (e.kind != EntryKind::Dir, e.name.to_lowercase()));
    Ok(entries)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySize {
    pub id: CategoryId,
    pub files: u64,
    pub bytes: u64,
    pub done: bool,
}

/// Nombre et taille des fichiers de chaque catégorie, au fur et à mesure.
pub fn scan_categories(
    dev: &dyn Device,
    sd_cards: &[String],
    cancel: &AtomicBool,
    on: &mut dyn FnMut(CategorySize),
) -> Result<(), AdbError> {
    for id in SCAN_ORDER {
        if id == CategoryId::SdCard && sd_cards.is_empty() {
            continue;
        }
        let skip = skip_prefixes(id, sd_cards);
        let mut size = CategorySize { id, files: 0, bytes: 0, done: false };
        for root in roots(id, sd_cards) {
            walk(dev, &root, &skip, cancel, &mut |e| {
                size.files += 1;
                size.bytes += e.size;
                if size.files.is_multiple_of(500) {
                    on(size.clone());
                }
            })?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        size.done = true;
        on(size);
    }
    Ok(())
}

/// Tous les fichiers des catégories choisies, sans doublon.
pub fn collect(
    dev: &dyn Device,
    ids: &[CategoryId],
    sd_cards: &[String],
    cancel: &AtomicBool,
) -> Result<Vec<RemoteEntry>, AdbError> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &id in ids {
        let skip = skip_prefixes(id, sd_cards);
        for root in roots(id, sd_cards) {
            walk(dev, &root, &skip, cancel, &mut |e| {
                if seen.insert(e.path.clone()) {
                    out.push(e.clone());
                }
            })?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::AdbError;
    use crate::adb::device::{Device, ReadOnlyCmd};
    use crate::adb::mem::MemDevice;
    use crate::adb::types::{EntryKind, RemoteEntry, RemoteStat};
    use crate::catalog::categories::CategoryId;
    use std::sync::atomic::AtomicBool;

    /// Comme adbd en sync v1 (Android 10 ou plus ancien) : `STAT` est un `lstat`, donc
    /// `/sdcard`, un lien vers `/storage/self/primary`, apparaît comme un lien ; avec une
    /// barre finale, le lien est suivi.
    struct LinkedSdcard(MemDevice);
    impl Device for LinkedSdcard {
        fn serial(&self) -> &str {
            self.0.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            self.0.list(dir)
        }
        fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
            match path {
                "/sdcard" => Ok(Some(RemoteStat { kind: EntryKind::Symlink, size: 21, mtime: 0 })),
                "/sdcard/" => self.0.stat("/sdcard"),
                _ => self.0.stat(path),
            }
        }
        fn pull(&self, path: &str, sink: &mut dyn std::io::Write, on: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            self.0.pull(path, sink, on)
        }
        fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
            self.0.shell(cmd)
        }
    }

    #[test]
    fn a_linked_storage_root_is_followed() {
        let dev = LinkedSdcard(MemDevice::new("S").with_file("/sdcard/Telegram/a.jpg", b"abc", 1));
        let mut seen = Vec::new();
        walk(&dev, "/sdcard", &[], &AtomicBool::new(false), &mut |e| seen.push(e.path.clone())).unwrap();
        assert_eq!(seen, ["/sdcard/Telegram/a.jpg"]);
    }

    /// Serveur adb arrêté en plein parcours (tué par un autre adb, par exemple) : plus rien
    /// ne répond sur le port 5037.
    struct ServerGone(MemDevice);
    impl Device for ServerGone {
        fn serial(&self) -> &str {
            self.0.serial()
        }
        fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            if dir == "/sdcard" {
                self.0.list(dir)
            } else {
                Err(AdbError::Io(std::io::ErrorKind::ConnectionRefused.into()))
            }
        }
        fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
            self.0.stat(path)
        }
        fn pull(&self, path: &str, sink: &mut dyn std::io::Write, on: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            self.0.pull(path, sink, on)
        }
        fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
            self.0.shell(cmd)
        }
    }

    #[test]
    fn a_stopped_adb_server_ends_the_walk_instead_of_skipping_folders() {
        let dev = ServerGone(MemDevice::new("S").with_file("/sdcard/a.txt", b"a", 1).with_file(
            "/sdcard/DCIM/b.jpg",
            b"b",
            1,
        ));
        let result = walk(&dev, "/sdcard", &[], &AtomicBool::new(false), &mut |_| {});
        assert!(result.is_err_and(|e| e.is_disconnect()), "un parcours incomplet ne doit pas passer pour fini");
    }

    fn paths(mut v: Vec<RemoteEntry>) -> Vec<String> {
        let mut p: Vec<String> = v.drain(..).map(|e| e.path).collect();
        p.sort();
        p
    }

    #[test]
    fn list_visible_sorts_folders_first_and_hides_the_rest() {
        let dev = MemDevice::new("S")
            .with_file("/sdcard/b.txt", b"b", 1)
            .with_file("/sdcard/A.txt", b"a", 1)
            .with_file("/sdcard/.nomedia", b"", 1)
            .with_file("/sdcard/.trashed-1-x.jpg", b"x", 1)
            .with_file("/sdcard/Zed/x", b"x", 1)
            .with_file("/sdcard/alpha/x", b"x", 1)
            .with_file("/sdcard/.hidden/x", b"x", 1)
            .with_file("/sdcard/Android/data/app/x", b"x", 1)
            .with_file("/sdcard/Android/obb/app/x", b"x", 1)
            .with_file("/sdcard/Android/media/x", b"x", 1);
        let skip = skip_prefixes(CategoryId::SdCard, &[]);
        let names = |dir: &str| list_visible(&dev, dir, &skip).unwrap().into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(names("/sdcard"), ["alpha", "Android", "Zed", "A.txt", "b.txt"]);
        assert_eq!(names("/sdcard/Android"), ["media"]);
        assert!(list_visible(&MemDevice::new("S").with_unreadable_dir("/sdcard/X"), "/sdcard/X", &skip).is_err());
    }

    #[test]
    fn other_skips_category_roots_and_app_data() {
        let dev = MemDevice::new("S")
            .with_file("/sdcard/DCIM/a.jpg", b"a", 1)
            .with_file("/sdcard/Android/data/com.x/f", b"f", 1)
            .with_file("/sdcard/Android/media/com.whatsapp/WhatsApp/Media/x.jpg", b"x", 1)
            .with_file("/sdcard/Android/media/com.whatsapp/WhatsApp/Databases/msgstore.db.crypt14", b"db", 1)
            .with_file("/sdcard/MonAppli/notes.txt", b"n", 1);
        let got = collect(&dev, &[CategoryId::Other], &[], &AtomicBool::new(false)).unwrap();
        assert_eq!(
            paths(got),
            ["/sdcard/Android/media/com.whatsapp/WhatsApp/Databases/msgstore.db.crypt14", "/sdcard/MonAppli/notes.txt"]
        );
    }

    #[test]
    fn walker_skips_unreadable_dirs() {
        let dev =
            MemDevice::new("S").with_unreadable_dir("/sdcard/Secret").with_file("/sdcard/Documents/a.pdf", b"pdf", 1);
        let mut seen = Vec::new();
        walk(&dev, "/sdcard", &[], &AtomicBool::new(false), &mut |e| seen.push(e.path.clone())).unwrap();
        assert_eq!(seen, ["/sdcard/Documents/a.pdf"]);
    }

    #[test]
    fn walker_prefix_does_not_match_sibling() {
        let dev =
            MemDevice::new("S").with_file("/sdcard/Download/a", b"a", 1).with_file("/sdcard/Downloads2/x", b"x", 1);
        let mut seen = Vec::new();
        walk(&dev, "/sdcard", &["/sdcard/Download".into()], &AtomicBool::new(false), &mut |e| {
            seen.push(e.path.clone())
        })
        .unwrap();
        assert_eq!(seen, ["/sdcard/Downloads2/x"]);
    }

    #[test]
    fn missing_root_is_ok() {
        let dev = MemDevice::new("S");
        let mut n = 0;
        walk(&dev, "/sdcard/Recordings", &[], &AtomicBool::new(false), &mut |_| n += 1).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn excluded_files_are_not_collected() {
        let dev = MemDevice::new("S")
            .with_file("/sdcard/DCIM/Camera/IMG_1.jpg", b"img", 1)
            .with_file("/sdcard/DCIM/Camera/.trashed-1700000000-IMG_0.jpg", b"t", 1)
            .with_file("/sdcard/DCIM/Camera/.pending-1-IMG_2.jpg", b"p", 1)
            .with_file("/sdcard/DCIM/.thumbnails/1.jpg", b"th", 1);
        let got = collect(&dev, &[CategoryId::Photos], &[], &AtomicBool::new(false)).unwrap();
        assert_eq!(paths(got), ["/sdcard/DCIM/Camera/IMG_1.jpg"]);
    }

    #[test]
    fn scan_reports_sizes_per_category() {
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"abc", 1).with_file(
            "/sdcard/Pictures/b.png",
            b"abcde",
            1,
        );
        let mut updates = Vec::new();
        scan_categories(&dev, &[], &AtomicBool::new(false), &mut |s| updates.push(s)).unwrap();
        let last = |id: CategoryId| updates.iter().rev().find(|u| u.id == id).cloned().unwrap();
        assert_eq!(last(CategoryId::Photos), CategorySize { id: CategoryId::Photos, files: 2, bytes: 8, done: true });
        assert_eq!(
            last(CategoryId::Whatsapp),
            CategorySize { id: CategoryId::Whatsapp, files: 0, bytes: 0, done: true }
        );
        assert!(!updates.iter().any(|u| u.id == CategoryId::SdCard));
        let order: Vec<CategoryId> = updates.iter().filter(|u| u.done).map(|u| u.id).collect();
        assert_eq!(
            order,
            [
                CategoryId::Photos,
                CategoryId::Whatsapp,
                CategoryId::Documents,
                CategoryId::Downloads,
                CategoryId::Music,
                CategoryId::Other
            ]
        );
    }

    /// Téléphone qui disparaît dès qu'on liste un dossier.
    struct GoneDevice;
    impl Device for GoneDevice {
        fn serial(&self) -> &str {
            "GONE"
        }
        fn list(&self, _: &str) -> Result<Vec<RemoteEntry>, AdbError> {
            Err(AdbError::Io(std::io::ErrorKind::UnexpectedEof.into()))
        }
        fn stat(&self, _: &str) -> Result<Option<RemoteStat>, AdbError> {
            Ok(Some(RemoteStat { kind: crate::adb::types::EntryKind::Dir, size: 0, mtime: 0 }))
        }
        fn pull(&self, _: &str, _: &mut dyn std::io::Write, _: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
            unreachable!()
        }
        fn shell(&self, _: ReadOnlyCmd) -> Result<String, AdbError> {
            unreachable!()
        }
    }

    #[test]
    fn disconnect_during_walk_is_returned() {
        let err = walk(&GoneDevice, "/sdcard", &[], &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert!(err.is_disconnect());
    }

    #[test]
    fn cancel_stops_the_walk() {
        let dev = MemDevice::new("S").with_file("/sdcard/a/b", b"b", 1);
        let mut n = 0;
        walk(&dev, "/sdcard", &[], &AtomicBool::new(true), &mut |_| n += 1).unwrap();
        assert_eq!(n, 0);
    }

    /// Avec l'émulateur rempli (scripts/seed-emulator.sh) :
    /// `ADB_PATH=… ADB_SERIAL=emulator-5554 cargo test -- --ignored live_`
    #[test]
    #[ignore]
    fn live_emulator_scan_covers_every_user_file() {
        live_scan_matches_find(false);
    }

    /// Comme un Android 10 ou plus ancien : en sync v1, `STAT` ne suit pas le lien `/sdcard`.
    #[test]
    #[ignore]
    fn live_emulator_scan_in_sync_v1_covers_every_user_file() {
        live_scan_matches_find(true);
    }

    fn live_scan_matches_find(sync_v1: bool) {
        use crate::adb::device::AdbDevice;
        use crate::adb::server::AdbServer;
        use std::sync::Arc;
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let mut dev = AdbDevice::connect(server.clone(), &serial).unwrap();
        if sync_v1 {
            dev = dev.with_sync_v1();
        }
        let mut last = std::collections::HashMap::new();
        scan_categories(&dev, &[], &AtomicBool::new(false), &mut |s| {
            last.insert(s.id, s);
        })
        .unwrap();
        for s in last.values() {
            eprintln!("{:?}: {} fichiers, {} octets", s.id, s.files, s.bytes);
            assert!(s.done);
        }
        let scanned: u64 = last.values().map(|s| s.files).sum();
        // Référence : find côté téléphone, sans les données d'applis ni les exclusions.
        let out = server.shell_raw(&serial, "find /sdcard/ -type f").unwrap();
        let expected = out
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.starts_with("/sdcard/Android/data/") && !l.starts_with("/sdcard/Android/obb/"))
            .filter(|l| !l.contains("/.thumbnails/"))
            .filter(|l| {
                let name = l.rsplit('/').next().unwrap_or("");
                !name.starts_with(".trashed-") && !name.starts_with(".pending-")
            })
            .count() as u64;
        assert_eq!(scanned, expected);
    }
}
