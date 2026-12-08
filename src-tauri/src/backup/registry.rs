//! Registre `<destination>/.sauvegarde-android.json` : numéro de série → dossier.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::names::{MAX_NAME_BYTES, sanitize_component, truncate_keep_ext};

pub const REGISTRY_FILE: &str = ".sauvegarde-android.json";
const DEFAULT_FOLDER: &str = "Téléphone";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneRegistry {
    pub version: u32,
    /// Numéro de série → nom du dossier du téléphone.
    pub phones: BTreeMap<String, String>,
}

impl Default for PhoneRegistry {
    fn default() -> Self {
        Self { version: 1, phones: BTreeMap::new() }
    }
}

/// Absent ou illisible → registre vide. JSON invalide → mis de côté en `.bak`, puis vide.
pub fn load(dest: &Path) -> PhoneRegistry {
    let path = dest.join(REGISTRY_FILE);
    let Ok(bytes) = fs::read(&path) else { return PhoneRegistry::default() };
    match serde_json::from_slice(&bytes) {
        Ok(reg) => reg,
        Err(e) => {
            log::warn!("registre illisible ({e}), mis de côté");
            let _ = fs::rename(&path, dest.join(format!("{REGISTRY_FILE}.bak")));
            PhoneRegistry::default()
        }
    }
}

/// Nettoyé à la lecture : un registre modifié à la main (`"/Users/x"`, `".."`) ne doit pas
/// faire écrire la sauvegarde hors du dossier choisi.
pub fn folder_for(reg: &PhoneRegistry, serial: &str) -> Option<String> {
    reg.phones.get(serial).map(|folder| sanitize_component(folder))
}

/// Dossier du téléphone : celui déjà enregistré, sinon `wanted` nettoyé et rendu unique
/// (sans tenir compte de la casse, comme les disques de macOS et Windows).
pub fn assign(reg: &mut PhoneRegistry, serial: &str, wanted: &str) -> String {
    if let Some(folder) = folder_for(reg, serial) {
        return folder;
    }
    let wanted = wanted.trim();
    let base = if wanted.is_empty() { DEFAULT_FOLDER.to_string() } else { sanitize_component(wanted) };
    let taken = |name: &str| reg.phones.values().any(|f| f.to_lowercase() == name.to_lowercase());
    let mut folder = base.clone();
    let mut n = 2;
    while taken(&folder) {
        let suffix = format!(" ({n})");
        folder =
            format!("{}{suffix}", truncate_keep_ext(&base, MAX_NAME_BYTES - suffix.len()).trim_end_matches([' ', '.']));
        n += 1;
    }
    reg.phones.insert(serial.to_string(), folder.clone());
    folder
}

/// Écrit dans un fichier temporaire puis le renomme : jamais de registre à moitié écrit.
pub fn save(dest: &Path, reg: &PhoneRegistry) -> std::io::Result<()> {
    let tmp = dest.join(format!("{REGISTRY_FILE}.tmp"));
    let json = serde_json::to_vec_pretty(reg).map_err(std::io::Error::other)?;
    fs::write(&tmp, json)?;
    fs::rename(&tmp, dest.join(REGISTRY_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_gives_unique_folders() {
        let mut reg = PhoneRegistry::default();
        assert_eq!(assign(&mut reg, "s1", "Fairphone FP4"), "Fairphone FP4");
        assert_eq!(assign(&mut reg, "s2", "Fairphone FP4"), "Fairphone FP4 (2)");
        assert_eq!(assign(&mut reg, "s3", "fairphone fp4"), "fairphone fp4 (3)");
        assert_eq!(assign(&mut reg, "s1", "Autre"), "Fairphone FP4");
        assert_eq!(assign(&mut reg, "s4", "  "), "Téléphone");
        assert_eq!(assign(&mut reg, "s5", "Moto G5.1"), "Moto G5.1");
        assert_eq!(assign(&mut reg, "s6", "Moto G5.1"), "Moto G5.1 (2)");
        assert_eq!(assign(&mut reg, "s7", "Papa: vieux"), "Papa_ vieux");
        assert_eq!(folder_for(&reg, "s2").as_deref(), Some("Fairphone FP4 (2)"));
        assert_eq!(folder_for(&reg, "inconnu"), None);
    }

    #[test]
    fn a_hand_edited_folder_stays_inside_the_destination() {
        let mut reg = PhoneRegistry::default();
        reg.phones.insert("s1".into(), "/Users/papa".into());
        reg.phones.insert("s2".into(), "..".into());
        reg.phones.insert("s3".into(), "Fairphone FP4".into());
        for serial in ["s1", "s2", "s3"] {
            let folder = folder_for(&reg, serial).unwrap();
            let path = Path::new("/dest").join(&folder);
            assert_eq!(path.parent(), Some(Path::new("/dest")), "{folder}");
            assert_ne!(path.file_name().unwrap(), "..", "{folder}");
            assert_eq!(assign(&mut reg, serial, "Autre"), folder);
        }
        assert_eq!(folder_for(&reg, "s3").as_deref(), Some("Fairphone FP4"));
    }

    #[test]
    fn registry_roundtrip_and_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), PhoneRegistry::default());
        let mut reg = PhoneRegistry::default();
        assign(&mut reg, "s1", "Fairphone FP4");
        save(dir.path(), &reg).unwrap();
        assert_eq!(load(dir.path()), reg);
        assert!(!dir.path().join(".sauvegarde-android.json.tmp").exists());

        std::fs::write(dir.path().join(REGISTRY_FILE), "{oops").unwrap();
        assert_eq!(load(dir.path()), PhoneRegistry::default());
        assert!(dir.path().join(".sauvegarde-android.json.bak").exists());
        assert!(!dir.path().join(REGISTRY_FILE).exists());
    }
}
