//! Plan de copie : quels fichiers copier, vers quel chemin local.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::Serialize;

use super::names::{is_version_of, local_relative, numbered_name, versioned_name};
use crate::adb::types::RemoteEntry;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyJob {
    pub remote: String,
    /// Chemin local complet (sous `phone_root`).
    pub local: PathBuf,
    pub size: u64,
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rejected {
    pub remote: String,
    /// Code d'erreur affiché par l'interface, par exemple `"too-big-for-fat"`.
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyPlan {
    pub serial: String,
    pub phone_root: PathBuf,
    pub jobs: Vec<CopyJob>,
    pub rejected: Vec<Rejected>,
    pub skipped_files: u64,
    pub skipped_bytes: u64,
    /// Somme des tailles des `jobs`.
    pub total_bytes: u64,
    /// Supprimer les `._nom` que macOS ajoute sur un disque FAT32 ou exFAT (voir `appledouble`).
    pub tidy_apple_double: bool,
}

/// Ce que le plan a besoin de savoir du disque de destination.
pub trait LocalFs {
    /// Taille du fichier, ou `None` s'il n'existe pas (ou n'est pas un fichier).
    fn file_size(&self, p: &Path) -> Option<u64>;
    /// Noms présents dans `dir` (vide si le dossier n'existe pas).
    fn list_names(&self, dir: &Path) -> Vec<String>;
}

pub struct RealFs;

impl LocalFs for RealFs {
    fn file_size(&self, p: &Path) -> Option<u64> {
        fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len())
    }

    fn list_names(&self, dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .map(|it| it.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default()
    }
}

/// Clé de collision : deux chemins qui ne diffèrent que par la casse visent le même fichier
/// sur les disques de macOS et Windows.
fn key(rel: &Path) -> String {
    rel.to_string_lossy().to_lowercase()
}

/// Construit le plan. Ne supprime ni n'écrase jamais rien :
/// - déjà présent avec la même taille (ou une version gardée de même taille) → sauté ;
/// - présent avec une autre taille → nouvelle version à côté ;
/// - deux fichiers du téléphone qui visent le même nom local → le second devient « nom (2) ».
pub fn plan_copy(
    serial: &str,
    files: &[RemoteEntry],
    phone_root: &Path,
    sd_cards: &[String],
    fs: &dyn LocalFs,
    today: NaiveDate,
) -> CopyPlan {
    let mut sorted: Vec<&RemoteEntry> = files.iter().collect();
    sorted.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    sorted.dedup_by(|a, b| a.path == b.path);

    let mut plan = CopyPlan {
        serial: serial.to_string(),
        phone_root: phone_root.to_path_buf(),
        jobs: Vec::new(),
        rejected: Vec::new(),
        skipped_files: 0,
        skipped_bytes: 0,
        total_bytes: 0,
        tidy_apple_double: false,
    };
    let mut reserved: HashSet<String> = HashSet::new();

    for f in sorted {
        let Some(rel) = local_relative(&f.path, sd_cards) else { continue };
        let dir_rel = rel.parent().map(Path::to_path_buf).unwrap_or_default();
        let base = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();

        let mut name = base.clone();
        let mut n = 2;
        while reserved.contains(&key(&dir_rel.join(&name))) {
            name = numbered_name(&base, n);
            n += 1;
        }
        reserved.insert(key(&dir_rel.join(&name)));

        let dir_abs = phone_root.join(&dir_rel);
        let target = dir_abs.join(&name);
        let job = |local: PathBuf| CopyJob { remote: f.path.clone(), local, size: f.size, mtime: f.mtime };

        match fs.file_size(&target) {
            None => plan.jobs.push(job(target)),
            Some(size) if size == f.size => {
                plan.skipped_files += 1;
                plan.skipped_bytes += f.size;
            }
            Some(_) => {
                let siblings = fs.list_names(&dir_abs);
                let same_version =
                    siblings.iter().any(|s| is_version_of(s, &name) && fs.file_size(&dir_abs.join(s)) == Some(f.size));
                if same_version {
                    plan.skipped_files += 1;
                    plan.skipped_bytes += f.size;
                    continue;
                }
                let present: HashSet<String> = siblings.iter().map(|s| s.to_lowercase()).collect();
                let mut k = 1;
                let version = loop {
                    let v = versioned_name(&name, today, k);
                    if !present.contains(&v.to_lowercase())
                        && fs.file_size(&dir_abs.join(&v)).is_none()
                        && !reserved.contains(&key(&dir_rel.join(&v)))
                    {
                        break v;
                    }
                    k += 1;
                };
                reserved.insert(key(&dir_rel.join(&version)));
                plan.jobs.push(job(dir_abs.join(version)));
            }
        }
    }
    plan.total_bytes = plan.jobs.iter().map(|j| j.size).sum();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::EntryKind;
    use chrono::NaiveDate;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    /// Disque local en mémoire : chemin → taille.
    #[derive(Default)]
    struct MemFs(BTreeMap<PathBuf, u64>);
    impl MemFs {
        fn with(mut self, p: &str, size: u64) -> Self {
            self.0.insert(PathBuf::from(p), size);
            self
        }
    }
    impl LocalFs for MemFs {
        fn file_size(&self, p: &Path) -> Option<u64> {
            self.0.get(p).copied()
        }
        fn list_names(&self, dir: &Path) -> Vec<String> {
            self.0
                .keys()
                .filter(|p| p.parent() == Some(dir))
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        }
    }

    fn file(path: &str, size: u64) -> RemoteEntry {
        let name = path.rsplit('/').next().unwrap().to_string();
        RemoteEntry { path: path.into(), name, kind: EntryKind::File, size, mtime: 1_600_000_000 }
    }
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    }
    fn plan(files: &[RemoteEntry], fs: &MemFs) -> CopyPlan {
        plan_copy("S", files, Path::new("/dest/Tel"), &[], fs, today())
    }
    /// Comparés comme chemins, pas comme texte : Windows les écrit avec `\`.
    fn locals(p: &CopyPlan) -> Vec<PathBuf> {
        p.jobs.iter().map(|j| j.local.clone()).collect()
    }

    #[test]
    fn new_file_is_planned() {
        let p = plan(&[file("/sdcard/DCIM/Camera/IMG_1.jpg", 10)], &MemFs::default());
        assert_eq!(p.serial, "S");
        assert_eq!(p.phone_root, PathBuf::from("/dest/Tel"));
        assert_eq!(
            p.jobs,
            [CopyJob {
                remote: "/sdcard/DCIM/Camera/IMG_1.jpg".into(),
                local: PathBuf::from("/dest/Tel/DCIM/Camera/IMG_1.jpg"),
                size: 10,
                mtime: 1_600_000_000,
            }]
        );
        assert_eq!((p.skipped_files, p.skipped_bytes, p.total_bytes), (0, 0, 10));
    }

    #[test]
    fn same_size_is_skipped() {
        let fs = MemFs::default().with("/dest/Tel/DCIM/IMG_1.jpg", 10);
        let p = plan(&[file("/sdcard/DCIM/IMG_1.jpg", 10)], &fs);
        assert!(p.jobs.is_empty());
        assert_eq!((p.skipped_files, p.skipped_bytes, p.total_bytes), (1, 10, 0));
    }

    #[test]
    fn different_size_keeps_old_and_writes_version() {
        let fs = MemFs::default().with("/dest/Tel/DCIM/IMG_1.jpg", 10);
        let p = plan(&[file("/sdcard/DCIM/IMG_1.jpg", 12)], &fs);
        assert_eq!(locals(&p), ["/dest/Tel/DCIM/IMG_1 (version du 2026-12-07).jpg"].map(PathBuf::from));
        assert_eq!(p.jobs[0].remote, "/sdcard/DCIM/IMG_1.jpg");
    }

    #[test]
    fn second_version_on_the_same_day_is_numbered() {
        let fs = MemFs::default()
            .with("/dest/Tel/DCIM/IMG_1.jpg", 10)
            .with("/dest/Tel/DCIM/IMG_1 (version du 2026-12-07).jpg", 12);
        let p = plan(&[file("/sdcard/DCIM/IMG_1.jpg", 14)], &fs);
        assert_eq!(locals(&p), ["/dest/Tel/DCIM/IMG_1 (version du 2026-12-07, 2).jpg"].map(PathBuf::from));
    }

    #[test]
    fn existing_version_same_size_is_skipped() {
        let fs = MemFs::default()
            .with("/dest/Tel/DCIM/IMG_1.jpg", 10)
            .with("/dest/Tel/DCIM/IMG_1 (version du 2026-11-01).jpg", 12);
        let p = plan(&[file("/sdcard/DCIM/IMG_1.jpg", 12)], &fs);
        assert!(p.jobs.is_empty());
        assert_eq!((p.skipped_files, p.skipped_bytes), (1, 12));
    }

    #[test]
    fn collision_keeps_both() {
        let files = [
            file("/sdcard/Download/a_b.txt", 2),
            file("/sdcard/Download/a:b.txt", 1),
            file("/sdcard/DCIM/img.jpg", 4),
            file("/sdcard/DCIM/IMG.jpg", 3),
        ];
        let p = plan(&files, &MemFs::default());
        assert_eq!(
            locals(&p),
            [
                "/dest/Tel/DCIM/IMG.jpg",
                "/dest/Tel/DCIM/img (2).jpg",
                "/dest/Tel/Download/a_b.txt",
                "/dest/Tel/Download/a_b (2).txt",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(p.jobs[3].remote, "/sdcard/Download/a_b.txt");
        // Deuxième sauvegarde sur le résultat : tout est déjà là.
        let mut fs = MemFs::default();
        for j in &p.jobs {
            fs.0.insert(j.local.clone(), j.size);
        }
        let again = plan(&files, &fs);
        assert!(again.jobs.is_empty(), "{:?}", locals(&again));
        assert_eq!(again.skipped_files, 4);
    }

    #[test]
    fn sd_card_and_unknown_roots() {
        let files = [file("/storage/1A2B-3C4D/DCIM/b.jpg", 5), file("/data/local/x", 1)];
        let p = plan_copy("S", &files, Path::new("/dest/Tel"), &["1A2B-3C4D".into()], &MemFs::default(), today());
        assert_eq!(locals(&p), ["/dest/Tel/Carte SD/DCIM/b.jpg"].map(PathBuf::from));
    }

    #[test]
    fn plan_totals() {
        let fs = MemFs::default().with("/dest/Tel/Music/a.mp3", 7);
        let files = [file("/sdcard/Music/a.mp3", 7), file("/sdcard/Music/b.mp3", 8), file("/sdcard/Music/c.mp3", 9)];
        let p = plan(&files, &fs);
        assert_eq!(p.total_bytes, p.jobs.iter().map(|j| j.size).sum::<u64>());
        assert_eq!(p.total_bytes, 17);
        assert_eq!((p.skipped_files, p.skipped_bytes), (1, 7));
        assert!(p.rejected.is_empty());
    }
}
