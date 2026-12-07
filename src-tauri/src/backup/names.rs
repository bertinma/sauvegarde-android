//! Noms de fichiers locaux : nettoyage, troncature, versions.

use std::path::PathBuf;

use chrono::NaiveDate;

/// Longueur maximale d'un nom de fichier (octets UTF-8), commune à NTFS, APFS et exFAT.
pub const MAX_NAME_BYTES: usize = 255;

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const VERSION_TAG: &str = " (version du ";

/// Un nom accepté par Windows, macOS et exFAT.
pub fn sanitize_component(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20 { '_' } else { c }
        })
        .collect();
    let mut s = replaced.trim_end_matches([' ', '.']).to_string();
    if s.is_empty() {
        return "_".into();
    }
    let stem = s.split('.').next().unwrap_or("");
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        s.insert(0, '_');
    }
    let s = truncate_keep_ext(&s, MAX_NAME_BYTES);
    let s = s.trim_end_matches([' ', '.']);
    if s.is_empty() { "_".into() } else { s.to_string() }
}

/// Tronque le radical (jamais au milieu d'un caractère) pour tenir dans `max_bytes`, en gardant l'extension.
pub fn truncate_keep_ext(name: &str, max_bytes: usize) -> String {
    if name.len() <= max_bytes {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    if ext.len() >= max_bytes {
        return cut(name, max_bytes).to_string();
    }
    format!("{}{}", cut(stem, max_bytes - ext.len()), ext)
}

/// Chemin local relatif au dossier du téléphone, ou `None` hors du stockage partagé et des cartes SD.
pub fn local_relative(remote: &str, sd_cards: &[String]) -> Option<PathBuf> {
    let (mut out, rest) = if let Some(rest) = remote.strip_prefix("/sdcard/") {
        (PathBuf::new(), rest)
    } else {
        let rest = remote.strip_prefix("/storage/")?;
        let (id, rest) = rest.split_once('/')?;
        if !sd_cards.iter().any(|c| c == id) {
            return None;
        }
        let top = if sd_cards.len() == 1 { "Carte SD".to_string() } else { format!("Carte SD {id}") };
        (PathBuf::from(top), rest)
    };
    let mut any = false;
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        out.push(sanitize_component(part));
        any = true;
    }
    any.then_some(out)
}

/// « IMG_1 (version du 2026-12-07).jpg », puis « …, 2).jpg » pour n ≥ 2.
pub fn versioned_name(file_name: &str, date: NaiveDate, n: u32) -> String {
    let date = date.format("%Y-%m-%d");
    let suffix = if n <= 1 { format!("{VERSION_TAG}{date})") } else { format!("{VERSION_TAG}{date}, {n})") };
    with_suffix(file_name, &suffix)
}

/// « a_b (2).txt ».
pub fn numbered_name(file_name: &str, n: u32) -> String {
    with_suffix(file_name, &format!(" ({n})"))
}

/// Vrai si `candidate` est une version gardée de `file_name` (« nom (version du AAAA-MM-JJ[, N]).ext »).
pub fn is_version_of(candidate: &str, file_name: &str) -> bool {
    let (stem, ext) = split_ext(file_name);
    let Some(rest) = candidate.strip_suffix(ext) else { return false };
    let Some(rest) = rest.strip_suffix(')') else { return false };
    let Some(at) = rest.rfind(VERSION_TAG) else { return false };
    let (prefix, inside) = (&rest[..at], &rest[at + VERSION_TAG.len()..]);
    let (date, number) = match inside.split_once(", ") {
        Some((d, n)) => (d, Some(n)),
        None => (inside, None),
    };
    if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() || date.len() != 10 {
        return false;
    }
    if let Some(n) = number
        && (n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    // Le radical a pu être raccourci pour tenir dans 255 octets.
    prefix == stem || (!prefix.is_empty() && stem.starts_with(prefix) && candidate.len() + 4 > MAX_NAME_BYTES)
}

fn with_suffix(file_name: &str, suffix: &str) -> String {
    let (stem, ext) = split_ext(file_name);
    let room = MAX_NAME_BYTES.saturating_sub(suffix.len() + ext.len());
    let out = format!("{}{}{}", cut(stem, room), suffix, ext);
    if out.len() > MAX_NAME_BYTES { cut(&out, MAX_NAME_BYTES).to_string() } else { out }
}

/// (radical, extension avec son point). Un nom qui commence par « . » n'a pas d'extension.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn cut(s: &str, max_bytes: usize) -> &str {
    let mut i = max_bytes.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    &s[..i]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::path::PathBuf;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn sanitize_replaces_forbidden_characters() {
        assert_eq!(sanitize_component("a:b?c*.jpg"), "a_b_c_.jpg");
        assert_eq!(sanitize_component("a<b>c\"d|e\\f.txt"), "a_b_c_d_e_f.txt");
        assert_eq!(sanitize_component("tab\there"), "tab_here");
        assert_eq!(sanitize_component("notes. "), "notes");
        assert_eq!(sanitize_component("😀 été.jpg"), "😀 été.jpg");
    }

    #[test]
    fn sanitize_handles_reserved_and_empty_names() {
        assert_eq!(sanitize_component("CON"), "_CON");
        assert_eq!(sanitize_component("con.txt"), "_con.txt");
        assert_eq!(sanitize_component("Lpt9.log"), "_Lpt9.log");
        assert_eq!(sanitize_component("CONSOLE.txt"), "CONSOLE.txt");
        assert_eq!(sanitize_component(""), "_");
        assert_eq!(sanitize_component(".."), "_");
        assert_eq!(sanitize_component(". "), "_");
    }

    #[test]
    fn long_names_are_truncated_on_char_boundary() {
        let long = format!("{}.jpg", "é".repeat(200)); // 404 octets
        let s = sanitize_component(&long);
        assert!(s.len() <= 255 && s.ends_with(".jpg"), "{s}");
        let v = versioned_name(&format!("{}.jpg", "a".repeat(250)), d(2026, 12, 7), 1);
        assert!(v.len() <= 255 && v.ends_with(").jpg"), "{v}");
        let v = versioned_name(&format!("{}.jpg", "é".repeat(126)), d(2026, 12, 7), 3);
        assert!(v.len() <= 255 && v.ends_with(", 3).jpg"), "{v}");
        let n = numbered_name(&format!("{}.txt", "€".repeat(84)), 12);
        assert!(n.len() <= 255 && n.ends_with(" (12).txt"), "{n}");
        assert_eq!(truncate_keep_ext("éé.jpg", 7), "é.jpg");
    }

    #[test]
    fn local_relative_maps_storage_roots() {
        assert_eq!(local_relative("/sdcard/DCIM/Camera/a.jpg", &[]), Some(PathBuf::from("DCIM/Camera/a.jpg")));
        assert_eq!(
            local_relative("/storage/1A2B-3C4D/DCIM/b.jpg", &["1A2B-3C4D".into()]),
            Some(PathBuf::from("Carte SD/DCIM/b.jpg"))
        );
        assert_eq!(
            local_relative("/storage/1A2B-3C4D/x", &["1A2B-3C4D".into(), "9F9F-0000".into()]),
            Some(PathBuf::from("Carte SD 1A2B-3C4D/x"))
        );
        assert_eq!(local_relative("/sdcard/Download/a:b.txt", &[]), Some(PathBuf::from("Download/a_b.txt")));
        assert_eq!(local_relative("/sdcard/../etc/x", &[]), Some(PathBuf::from("_/etc/x")));
        assert_eq!(local_relative("/storage/emulated/0/x", &["1A2B-3C4D".into()]), None);
        assert_eq!(local_relative("/data/x", &[]), None);
        assert_eq!(local_relative("/sdcard/", &[]), None);
    }

    #[test]
    fn versioned_and_numbered_names() {
        assert_eq!(versioned_name("IMG_1.jpg", d(2026, 12, 7), 1), "IMG_1 (version du 2026-12-07).jpg");
        assert_eq!(versioned_name("IMG_1.jpg", d(2026, 12, 7), 2), "IMG_1 (version du 2026-12-07, 2).jpg");
        assert_eq!(versioned_name("notes", d(2026, 12, 7), 1), "notes (version du 2026-12-07)");
        assert_eq!(versioned_name(".nomedia", d(2026, 12, 7), 1), ".nomedia (version du 2026-12-07)");
        assert_eq!(numbered_name("a_b.txt", 2), "a_b (2).txt");
        assert_eq!(numbered_name("README", 3), "README (3)");
    }

    #[test]
    fn version_names_are_recognised() {
        assert!(is_version_of("IMG_1 (version du 2026-11-01).jpg", "IMG_1.jpg"));
        assert!(is_version_of("IMG_1 (version du 2026-11-01, 4).jpg", "IMG_1.jpg"));
        assert!(is_version_of("notes (version du 2026-11-01)", "notes"));
        assert!(!is_version_of("IMG_1.jpg", "IMG_1.jpg"));
        assert!(!is_version_of("IMG_12 (version du 2026-11-01).jpg", "IMG_1.jpg"));
        assert!(!is_version_of("IMG_1 (version du 2026-11-01).png", "IMG_1.jpg"));
        assert!(!is_version_of("IMG_1 (version du hier).jpg", "IMG_1.jpg"));
        let long = format!("{}.jpg", "a".repeat(250));
        let v = versioned_name(&long, d(2026, 12, 7), 1);
        assert!(is_version_of(&v, &long), "{v}");
    }
}
