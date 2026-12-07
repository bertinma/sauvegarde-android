//! Sur Mac, un disque FAT32 ou exFAT ne sait pas garder les attributs étendus : macOS les
//! range dans un fichier caché `._nom` à côté de chaque fichier et dossier créé par l'app.
//! Il y en a toujours au moins un, `com.apple.provenance`, posé par le système et qu'on ne
//! peut pas retirer. Sous Windows, ces fichiers se voient à côté des photos, et chacun prend
//! un bloc entier du disque (128 Ko sur un gros disque exFAT).

use std::path::{Path, PathBuf};

use super::checks::FsKind;

/// Faut-il supprimer les `._nom` de ce que l'app crée sur ce disque ?
pub fn needs_cleanup(kind: &FsKind) -> bool {
    cfg!(target_os = "macos") && matches!(kind, FsKind::Fat | FsKind::ExFat)
}

/// Le fichier `._nom` qui accompagne `path`.
fn sidecar(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let mut sidecar = std::ffi::OsString::from("._");
    sidecar.push(name);
    Some(path.with_file_name(sidecar))
}

/// Supprime le `._nom` de `path`, s'il existe. À n'appeler que pour un fichier ou un dossier
/// que l'app vient de créer, et une fois fini (renommé et daté) : macOS recrée `._nom` à
/// chaque écriture ou changement de date.
pub fn remove_for(path: &Path) {
    let Some(sidecar) = sidecar(path) else { return };
    match std::fs::remove_file(&sidecar) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => log::warn!("suppression de {} : {e}", sidecar.display()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_sits_next_to_the_file_or_folder() {
        assert_eq!(sidecar(Path::new("/Volumes/D/Tel/DCIM/a.jpg")), Some(PathBuf::from("/Volumes/D/Tel/DCIM/._a.jpg")));
        assert_eq!(sidecar(Path::new("/Volumes/D/Tel/DCIM")), Some(PathBuf::from("/Volumes/D/Tel/._DCIM")));
        assert_eq!(sidecar(Path::new("/")), None);
    }

    #[test]
    fn only_fat_and_exfat_disks_on_a_mac_need_cleanup() {
        let mac = cfg!(target_os = "macos");
        assert_eq!(needs_cleanup(&FsKind::Fat), mac);
        assert_eq!(needs_cleanup(&FsKind::ExFat), mac);
        assert!(!needs_cleanup(&FsKind::Apfs));
        assert!(!needs_cleanup(&FsKind::Ntfs));
        assert!(!needs_cleanup(&FsKind::Other("smbfs".into())));
    }

    #[test]
    fn remove_for_deletes_only_the_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.jpg");
        std::fs::write(&file, b"photo").unwrap();
        std::fs::write(tmp.path().join("._a.jpg"), b"AppleDouble").unwrap();
        remove_for(&file);
        assert!(!tmp.path().join("._a.jpg").exists());
        assert_eq!(std::fs::read(&file).unwrap(), b"photo");
        remove_for(&file); // plus de `._a.jpg` : rien à faire, pas d'erreur
    }
}
