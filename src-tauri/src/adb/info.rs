//! Informations affichées sur le téléphone connecté.

use serde::Serialize;

use super::AdbError;
use super::device::{Device, PropKey, ReadOnlyCmd};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub manufacturer: String,
    pub model: String,
    pub android_version: String,
    pub display_name: String,
    pub storage_total: u64,
    pub storage_free: u64,
    pub sd_cards: Vec<String>,
}

pub fn read_device_info(dev: &dyn Device) -> Result<DeviceInfo, AdbError> {
    let prop = |key| -> Result<String, AdbError> { Ok(dev.shell(ReadOnlyCmd::GetProp(key))?.trim().to_string()) };
    let manufacturer = prop(PropKey::Manufacturer)?;
    let model = prop(PropKey::Model)?;
    let android_version = prop(PropKey::AndroidVersion)?;
    // L'espace et les cartes SD sont un plus : une erreur ne bloque pas la connexion.
    let (storage_total, storage_free) = match dev.shell(ReadOnlyCmd::DfSdcard) {
        Ok(out) => parse_df_k(&out).unwrap_or((0, 0)),
        Err(e) if e.is_disconnect() => return Err(e),
        Err(_) => (0, 0),
    };
    let sd_cards = match dev.shell(ReadOnlyCmd::LsStorage) {
        Ok(out) => parse_storage_ls(&out),
        Err(e) if e.is_disconnect() => return Err(e),
        Err(_) => Vec::new(),
    };
    Ok(DeviceInfo {
        serial: dev.serial().to_string(),
        display_name: display_name(&manufacturer, &model),
        manufacturer,
        model,
        android_version,
        storage_total,
        storage_free,
        sd_cards,
    })
}

/// (total, libre) en octets, d'après les colonnes 1K-blocks et Available de la dernière ligne.
pub fn parse_df_k(out: &str) -> Option<(u64, u64)> {
    let line = out.lines().rev().find(|l| !l.trim().is_empty())?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    // Si le nom du système de fichiers est trop long, df le met seul sur la ligne précédente.
    let (total, avail) = match fields.len() {
        n if n >= 6 => (fields[1], fields[3]),
        5 => (fields[0], fields[2]),
        _ => return None,
    };
    Some((total.parse::<u64>().ok()? * 1024, avail.parse::<u64>().ok()? * 1024))
}

/// Les entrées de `/storage` qui sont des cartes SD (format `1A2B-3C4D`).
pub fn parse_storage_ls(out: &str) -> Vec<String> {
    fn is_volume_id(s: &str) -> bool {
        let b = s.as_bytes();
        b.len() == 9
            && b[4] == b'-'
            && b.iter().enumerate().all(|(i, c)| i == 4 || c.is_ascii_digit() || (b'A'..=b'F').contains(c))
    }
    out.split_whitespace().filter(|s| is_volume_id(s)).map(String::from).collect()
}

/// « Fabricant Modèle », sans répéter le fabricant s'il est déjà dans le modèle.
pub fn display_name(manufacturer: &str, model: &str) -> String {
    let manufacturer = manufacturer.trim();
    let model = model.trim();
    let mut chars = manufacturer.chars();
    let maker: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    if model.to_lowercase().starts_with(&manufacturer.to_lowercase()) || maker.is_empty() {
        if model.is_empty() { "Téléphone Android".to_string() } else { model.to_string() }
    } else if model.is_empty() {
        maker
    } else {
        format!("{maker} {model}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::mem::MemDevice;

    #[test]
    fn parse_df_k_reads_total_and_available() {
        assert_eq!(
            parse_df_k(
                "Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 115360768 60000000 55360768 53% /storage/emulated\n"
            ),
            Some((115360768 * 1024, 55360768 * 1024))
        );
        assert_eq!(parse_df_k(""), None);
    }

    #[test]
    fn parse_storage_ls_keeps_sd_card_ids() {
        assert_eq!(parse_storage_ls("emulated\nself\n1A2B-3C4D\n"), vec!["1A2B-3C4D"]);
    }

    #[test]
    fn display_name_combines_manufacturer_and_model() {
        assert_eq!(display_name("Fairphone", "FP4"), "Fairphone FP4");
        assert_eq!(display_name("samsung", "SM-G991B"), "Samsung SM-G991B");
        assert_eq!(display_name("Xiaomi", "Xiaomi 13"), "Xiaomi 13");
    }

    #[test]
    fn read_device_info_from_mem_device() {
        let dev = MemDevice::new("SER1").with_props("Fairphone", "FP4", "13").with_file(
            "/storage/1A2B-3C4D/DCIM/a.jpg",
            b"x",
            1,
        );
        let info = read_device_info(&dev).unwrap();
        assert_eq!(info.serial, "SER1");
        assert_eq!(info.display_name, "Fairphone FP4");
        assert_eq!(info.android_version, "13");
        assert_eq!(info.storage_total, 115360768 * 1024);
        assert_eq!(info.storage_free, 55360768 * 1024);
        assert_eq!(info.sd_cards, vec!["1A2B-3C4D"]);
    }
}
