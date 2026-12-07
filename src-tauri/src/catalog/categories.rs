//! Catégories proposées à l'accueil et dossiers correspondants sur le téléphone.

use serde::{Deserialize, Serialize};

use crate::adb::types::EntryKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CategoryId {
    Photos,
    Documents,
    Downloads,
    Whatsapp,
    Music,
    SdCard,
    Other,
}

/// Ordre d'analyse et d'affichage.
pub const SCAN_ORDER: [CategoryId; 7] = [
    CategoryId::Photos,
    CategoryId::Whatsapp,
    CategoryId::Documents,
    CategoryId::Downloads,
    CategoryId::Music,
    CategoryId::SdCard,
    CategoryId::Other,
];

/// Données et caches des applications : jamais copiés.
const APP_DATA: [&str; 2] = ["Android/data", "Android/obb"];

fn sdcard(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| format!("/sdcard/{p}")).collect()
}

pub fn roots(id: CategoryId, sd_cards: &[String]) -> Vec<String> {
    match id {
        CategoryId::Photos => sdcard(&["DCIM", "Pictures", "Movies"]),
        CategoryId::Documents => sdcard(&["Documents"]),
        CategoryId::Downloads => sdcard(&["Download"]),
        CategoryId::Whatsapp => sdcard(&["Android/media/com.whatsapp/WhatsApp/Media", "WhatsApp/Media"]),
        CategoryId::Music => sdcard(&["Music", "Recordings"]),
        CategoryId::SdCard => sd_cards.iter().map(|id| format!("/storage/{id}")).collect(),
        CategoryId::Other => vec!["/sdcard".to_string()],
    }
}

pub fn skip_prefixes(id: CategoryId, sd_cards: &[String]) -> Vec<String> {
    let mut skip = sdcard(&APP_DATA);
    match id {
        CategoryId::SdCard => {
            for card in sd_cards {
                skip.extend(APP_DATA.iter().map(|d| format!("/storage/{card}/{d}")));
            }
        }
        CategoryId::Other => {
            for other in SCAN_ORDER {
                if !matches!(other, CategoryId::Other | CategoryId::SdCard) {
                    skip.extend(roots(other, sd_cards));
                }
            }
        }
        _ => {}
    }
    skip
}

/// Vignettes générées, corbeille d'Android 11+ et fichiers en cours d'écriture.
pub fn is_excluded_name(name: &str, kind: &EntryKind) -> bool {
    match kind {
        EntryKind::Dir => name == ".thumbnails",
        EntryKind::File => name.starts_with(".trashed-") || name.starts_with(".pending-"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::EntryKind;

    #[test]
    fn roots_match_the_spec() {
        assert_eq!(roots(CategoryId::Photos, &[]), ["/sdcard/DCIM", "/sdcard/Pictures", "/sdcard/Movies"]);
        assert_eq!(roots(CategoryId::Documents, &[]), ["/sdcard/Documents"]);
        assert_eq!(roots(CategoryId::Downloads, &[]), ["/sdcard/Download"]);
        assert_eq!(
            roots(CategoryId::Whatsapp, &[]),
            ["/sdcard/Android/media/com.whatsapp/WhatsApp/Media", "/sdcard/WhatsApp/Media"]
        );
        assert_eq!(roots(CategoryId::Music, &[]), ["/sdcard/Music", "/sdcard/Recordings"]);
        assert_eq!(roots(CategoryId::SdCard, &["1A2B-3C4D".into()]), ["/storage/1A2B-3C4D"]);
        assert!(roots(CategoryId::SdCard, &[]).is_empty());
        assert_eq!(roots(CategoryId::Other, &[]), ["/sdcard"]);
    }

    #[test]
    fn skip_prefixes_exclude_app_data() {
        let sd = ["1A2B-3C4D".to_string()];
        assert_eq!(skip_prefixes(CategoryId::Photos, &sd), ["/sdcard/Android/data", "/sdcard/Android/obb"]);
        assert_eq!(
            skip_prefixes(CategoryId::SdCard, &sd),
            [
                "/sdcard/Android/data",
                "/sdcard/Android/obb",
                "/storage/1A2B-3C4D/Android/data",
                "/storage/1A2B-3C4D/Android/obb"
            ]
        );
        let other = skip_prefixes(CategoryId::Other, &sd);
        assert!(other.contains(&"/sdcard/DCIM".to_string()));
        assert!(other.contains(&"/sdcard/WhatsApp/Media".to_string()));
        assert!(!other.iter().any(|p| p.starts_with("/storage")));
    }

    #[test]
    fn excluded_names() {
        assert!(is_excluded_name(".thumbnails", &EntryKind::Dir));
        assert!(is_excluded_name(".trashed-1700000000-photo.jpg", &EntryKind::File));
        assert!(is_excluded_name(".pending-1-x.jpg", &EntryKind::File));
        assert!(!is_excluded_name("photo.jpg", &EntryKind::File));
        assert!(!is_excluded_name(".thumbnails", &EntryKind::File));
    }

    #[test]
    fn category_ids_serialize_in_kebab_case() {
        assert_eq!(serde_json::to_string(&CategoryId::SdCard).unwrap(), "\"sd-card\"");
        assert_eq!(serde_json::from_str::<CategoryId>("\"whatsapp\"").unwrap(), CategoryId::Whatsapp);
    }
}
