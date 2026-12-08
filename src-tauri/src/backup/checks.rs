//! Contrôles avant copie : espace libre et disques FAT32.

use std::path::Path;

use serde::Serialize;

use super::plan::{CopyPlan, Rejected};

/// Plus gros fichier qu'un disque FAT32 peut recevoir.
pub const FAT_MAX_FILE: u64 = 4_294_967_295;
/// Marge gardée libre sur le disque de destination.
pub const SPACE_MARGIN: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FsKind {
    Fat,
    ExFat,
    Ntfs,
    Apfs,
    HfsPlus,
    Other(String),
}

pub(crate) fn from_type_name(name: &str) -> FsKind {
    match name.to_lowercase().as_str() {
        "msdos" | "fat" | "fat12" | "fat16" | "fat32" | "vfat" => FsKind::Fat,
        "exfat" => FsKind::ExFat,
        "ntfs" => FsKind::Ntfs,
        "apfs" => FsKind::Apfs,
        "hfs" => FsKind::HfsPlus,
        other => FsKind::Other(other.to_string()),
    }
}

/// Système de fichiers du disque qui contient `path`.
#[cfg(target_os = "macos")]
pub fn fs_kind(path: &Path) -> FsKind {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else { return FsKind::Other(String::new()) };
    // SAFETY : `statfs` remplit la structure, qui est initialisée à zéro ; le chemin est terminé par un NUL.
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c_path.as_ptr(), &mut st) } != 0 {
        return FsKind::Other(String::new());
    }
    // SAFETY : `f_fstypename` est une chaîne C terminée par un NUL.
    let name = unsafe { CStr::from_ptr(st.f_fstypename.as_ptr()) };
    from_type_name(&name.to_string_lossy())
}

/// Système de fichiers du disque qui contient `path`.
#[cfg(windows)]
pub fn fs_kind(path: &Path) -> FsKind {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut root = [0u16; 1024];
    // SAFETY : tampons de la taille annoncée, chaînes terminées par un NUL.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return FsKind::Other(String::new());
    }
    let mut name = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        return FsKind::Other(String::new());
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    from_type_name(&String::from_utf16_lossy(&name[..len]))
}

/// Système de fichiers du disque qui contient `path` (non détecté ailleurs).
#[cfg(not(any(target_os = "macos", windows)))]
pub fn fs_kind(_path: &Path) -> FsKind {
    FsKind::Other(String::new())
}

/// Espace disponible pour l'utilisateur sur le disque qui contient `path`.
/// Espace libre sur le disque qui contient le dossier `path`, qui doit exister : sans cette
/// vérification, Windows répondrait pour le disque même si le dossier a disparu.
pub fn free_space(path: &Path) -> std::io::Result<u64> {
    if !path.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("{} introuvable", path.display())));
    }
    fs4::available_space(path)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub needed: u64,
    pub available: u64,
    pub enough_space: bool,
    pub too_big_for_fat: Vec<String>,
}

pub fn preflight(plan: &CopyPlan, available: u64, kind: &FsKind) -> Preflight {
    let needed = plan.total_bytes;
    let too_big_for_fat = if *kind == FsKind::Fat {
        plan.jobs.iter().filter(|j| j.size > FAT_MAX_FILE).map(|j| j.remote.clone()).collect()
    } else {
        Vec::new()
    };
    Preflight { needed, available, enough_space: needed.saturating_add(SPACE_MARGIN) <= available, too_big_for_fat }
}

/// Sur un disque FAT32, les fichiers de plus de 4 Go ne sont pas copiés : ils passent dans `rejected`.
pub fn apply_fat_limit(plan: &mut CopyPlan, kind: &FsKind) {
    if *kind != FsKind::Fat {
        return;
    }
    let (keep, too_big): (Vec<_>, Vec<_>) =
        std::mem::take(&mut plan.jobs).into_iter().partition(|j| j.size <= FAT_MAX_FILE);
    plan.jobs = keep;
    plan.rejected.extend(too_big.into_iter().map(|j| Rejected { remote: j.remote, reason: "too-big-for-fat" }));
    plan.total_bytes = plan.jobs.iter().map(|j| j.size).sum();
}

/// Code d'erreur pour une écriture refusée sur la destination.
pub fn dest_error_code(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind;
    match (e.kind(), e.raw_os_error()) {
        (ErrorKind::StorageFull | ErrorKind::QuotaExceeded, _) => "dest-full",
        (_, Some(28)) if cfg!(unix) => "dest-full",     // ENOSPC
        (_, Some(112)) if cfg!(windows) => "dest-full", // ERROR_DISK_FULL
        (ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem, _) => "dest-readonly",
        _ => "dest-unavailable",
    }
}

/// Essaie de créer puis d'effacer un petit fichier : un disque NTFS est en lecture seule sur Mac.
pub fn check_writable(dest: &Path) -> std::io::Result<()> {
    let probe = dest.join(format!(".sauvegarde-android-test-{}", std::process::id()));
    std::fs::OpenOptions::new().write(true).create_new(true).open(&probe)?;
    std::fs::remove_file(&probe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::plan::{CopyJob, CopyPlan};
    use std::path::PathBuf;

    const MIB: u64 = 1024 * 1024;

    fn plan_with(sizes: &[(&str, u64)]) -> CopyPlan {
        let jobs: Vec<CopyJob> = sizes
            .iter()
            .map(|(r, s)| CopyJob {
                remote: r.to_string(),
                local: PathBuf::from("/x").join(&r[1..]),
                size: *s,
                mtime: 0,
            })
            .collect();
        CopyPlan {
            serial: "S".into(),
            phone_root: PathBuf::from("/x"),
            total_bytes: jobs.iter().map(|j| j.size).sum(),
            jobs,
            rejected: vec![],
            skipped_files: 0,
            skipped_bytes: 0,
            tidy_apple_double: false,
        }
    }

    #[test]
    fn preflight_flags_space_and_fat() {
        let mut plan = plan_with(&[("/sdcard/Movies/grosse-video.mp4", 5_000_000_000), ("/sdcard/DCIM/a.jpg", 1000)]);
        let needed = plan.total_bytes;
        let pf = preflight(&plan, needed + 50 * MIB, &FsKind::Fat);
        assert_eq!(pf.needed, needed);
        assert!(!pf.enough_space);
        assert_eq!(pf.too_big_for_fat, ["/sdcard/Movies/grosse-video.mp4"]);
        assert!(preflight(&plan, needed + 100 * MIB, &FsKind::Fat).enough_space);
        assert!(preflight(&plan, needed, &FsKind::ExFat).too_big_for_fat.is_empty());

        apply_fat_limit(&mut plan, &FsKind::Fat);
        assert_eq!(plan.jobs.len(), 1);
        assert_eq!(plan.total_bytes, 1000);
        assert_eq!(plan.rejected.len(), 1);
        assert_eq!(plan.rejected[0].remote, "/sdcard/Movies/grosse-video.mp4");
        assert_eq!(plan.rejected[0].reason, "too-big-for-fat");
    }

    #[test]
    fn fat_limit_is_exactly_4_gib_minus_one() {
        let mut plan = plan_with(&[("/sdcard/a", 4_294_967_295), ("/sdcard/b", 4_294_967_296)]);
        apply_fat_limit(&mut plan, &FsKind::Ntfs);
        assert_eq!(plan.jobs.len(), 2);
        apply_fat_limit(&mut plan, &FsKind::Fat);
        assert_eq!(plan.jobs.len(), 1);
        assert_eq!(plan.jobs[0].remote, "/sdcard/a");
    }

    #[test]
    fn fs_kind_names() {
        assert_eq!(serde_json::to_value(FsKind::ExFat).unwrap(), "ex-fat");
        assert_eq!(serde_json::to_value(FsKind::HfsPlus).unwrap(), "hfs-plus");
        assert_eq!(from_type_name("msdos"), FsKind::Fat);
        assert_eq!(from_type_name("FAT32"), FsKind::Fat);
        assert_eq!(from_type_name("exFAT"), FsKind::ExFat);
        assert_eq!(from_type_name("NTFS"), FsKind::Ntfs);
        assert_eq!(from_type_name("hfs"), FsKind::HfsPlus);
        assert_eq!(from_type_name("smbfs"), FsKind::Other("smbfs".into()));
    }

    #[test]
    fn free_space_of_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_space(dir.path()).unwrap() > 0);
        assert!(free_space(&dir.path().join("absent")).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn fs_kind_of_temp_dir_is_apfs() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(fs_kind(dir.path()), FsKind::Apfs);
    }

    #[test]
    fn destination_error_codes() {
        use std::io::{Error, ErrorKind};
        assert_eq!(dest_error_code(&Error::from(ErrorKind::StorageFull)), "dest-full");
        assert_eq!(dest_error_code(&Error::from(ErrorKind::PermissionDenied)), "dest-readonly");
        assert_eq!(dest_error_code(&Error::from(ErrorKind::ReadOnlyFilesystem)), "dest-readonly");
        assert_eq!(dest_error_code(&Error::from(ErrorKind::NotFound)), "dest-unavailable");
        #[cfg(unix)]
        assert_eq!(dest_error_code(&Error::from_raw_os_error(28)), "dest-full");
    }

    #[test]
    fn writable_check_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        check_writable(dir.path()).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(check_writable(&dir.path().join("absent")).is_err());
    }
}
