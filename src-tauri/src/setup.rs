//! Outil adb de Google (platform-tools) : téléchargé au premier lancement, jamais inclus
//! dans l'installateur (licence du SDK Android, art. 3.4).

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::AppError;

/// Version épinglée de platform-tools (r37.0.3) ; empreintes calculées sur les archives de
/// https://dl.google.com/android/repository/ (SHA-1 vérifiés contre repository2-3.xml).
pub struct PinnedTools {
    pub url: &'static str,
    pub sha256: &'static str,
    pub files: &'static [&'static str],
}

pub fn pinned() -> PinnedTools {
    #[cfg(target_os = "macos")]
    return PinnedTools {
        url: "https://dl.google.com/android/repository/platform-tools_r37.0.3-darwin.zip",
        sha256: "df21339b9371fef9b19264404338dc686f59a88a1dce634b963da344909001d6",
        files: &["adb"],
    };
    #[cfg(target_os = "windows")]
    return PinnedTools {
        url: "https://dl.google.com/android/repository/platform-tools_r37.0.3-win.zip",
        sha256: "89d108360a3bf2924d3bea837239edaccc22fd6ff5befd3787c4348a9fe4f09d",
        files: &["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll"],
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return PinnedTools {
        url: "https://dl.google.com/android/repository/platform-tools_r37.0.3-linux.zip",
        sha256: "214548146cadb2ca3508143d8a1d4be4c59de5bb837253e3ede89ed74cf450d1",
        files: &["adb"],
    };
}

const TOOLS_DIR: &str = "platform-tools";
const TMP_DIR: &str = "platform-tools.tmp";
/// Garde-fou : l'archive fait environ 17 Mo.
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;

pub fn adb_path(data_dir: &Path) -> PathBuf {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    data_dir.join(TOOLS_DIR).join(exe)
}

pub fn is_installed(data_dir: &Path) -> bool {
    is_installed_with(&pinned(), data_dir)
}

pub(crate) fn is_installed_with(tools: &PinnedTools, data_dir: &Path) -> bool {
    tools.files.iter().all(|f| data_dir.join(TOOLS_DIR).join(f).is_file())
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    hex::encode(Sha256::digest(bytes)).eq_ignore_ascii_case(expected_hex.trim())
}

/// Extrait `platform-tools/<f>` pour chaque fichier demandé, dans un dossier temporaire
/// renommé à la fin : une extraction interrompue ne laisse jamais un outil incomplet.
pub fn extract_tools(zip: &[u8], files: &[&str], data_dir: &Path) -> Result<(), AppError> {
    let err = |e: &dyn std::fmt::Display| AppError::new("extract", e.to_string());
    let tmp = data_dir.join(TMP_DIR);
    let dest = data_dir.join(TOOLS_DIR);
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| err(&e))?;
    let result = (|| {
        let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| err(&e))?;
        for f in files {
            let mut entry = archive.by_name(&format!("{TOOLS_DIR}/{f}")).map_err(|e| err(&e))?;
            let mut content = Vec::new();
            entry.read_to_end(&mut content).map_err(|e| err(&e))?;
            let path = tmp.join(f);
            std::fs::write(&path, content).map_err(|e| err(&e))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| err(&e))?;
            }
        }
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| err(&e))?;
        }
        std::fs::rename(&tmp, &dest).map_err(|e| err(&e))
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SetupPhase {
    Download,
    Verify,
    Extract,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupProgress {
    pub phase: SetupPhase,
    pub downloaded: u64,
    pub total: Option<u64>,
}

pub type Fetch<'a> = &'a dyn Fn(&str, &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>, AppError>;

pub fn install_with(
    fetch: Fetch,
    tools: &PinnedTools,
    data_dir: &Path,
    on: &mut dyn FnMut(SetupProgress),
) -> Result<PathBuf, AppError> {
    on(SetupProgress { phase: SetupPhase::Download, downloaded: 0, total: None });
    let bytes = fetch(tools.url, &mut |downloaded, total| {
        on(SetupProgress { phase: SetupPhase::Download, downloaded, total })
    })?;
    let size = bytes.len() as u64;
    on(SetupProgress { phase: SetupPhase::Verify, downloaded: size, total: Some(size) });
    if !verify_sha256(&bytes, tools.sha256) {
        return Err(AppError::new("checksum", format!("empreinte inattendue pour {}", tools.url)));
    }
    on(SetupProgress { phase: SetupPhase::Extract, downloaded: size, total: Some(size) });
    std::fs::create_dir_all(data_dir).map_err(|e| AppError::new("extract", e.to_string()))?;
    extract_tools(&bytes, tools.files, data_dir)?;
    Ok(adb_path(data_dir))
}

/// Téléchargement réel, avec le TLS du système (pas de bibliothèque crypto à compiler).
fn http_fetch(url: &str, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>, AppError> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let network = |e: &dyn std::fmt::Display| AppError::new("network", e.to_string());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(15 * 60)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| network(&e))?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().with_config().limit(MAX_DOWNLOAD).reader();
    let mut out = Vec::with_capacity(total.unwrap_or(0).min(MAX_DOWNLOAD) as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| network(&e))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        progress(out.len() as u64, total);
    }
    Ok(out)
}

pub fn install(data_dir: &Path, on: &mut dyn FnMut(SetupProgress)) -> Result<PathBuf, AppError> {
    install_with(&http_fetch, &pinned(), data_dir, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(content).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(bytes))
    }

    fn tools_zip() -> Vec<u8> {
        zip_with(&[
            ("platform-tools/adb", b"#!adb"),
            ("platform-tools/fastboot", b"fb"),
            ("platform-tools/AdbWinApi.dll", b"dll"),
        ])
    }

    #[test]
    fn verify_sha256_ignores_case() {
        let h = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_sha256(b"abc", h));
        assert!(verify_sha256(b"abc", &h.to_uppercase()));
        assert!(!verify_sha256(b"abd", h));
    }

    #[test]
    fn extract_tools_keeps_only_needed_files() {
        let dir = tempfile::tempdir().unwrap();
        extract_tools(&tools_zip(), &["adb"], dir.path()).unwrap();
        let adb = dir.path().join("platform-tools/adb");
        assert_eq!(std::fs::read(&adb).unwrap(), b"#!adb");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&adb).unwrap().permissions().mode() & 0o777, 0o755);
        }
        assert!(!dir.path().join("platform-tools/fastboot").exists());
        assert!(!dir.path().join("platform-tools.tmp").exists());
    }

    #[test]
    fn extract_tools_missing_file_is_extract_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = extract_tools(&tools_zip(), &["adb.exe"], dir.path()).unwrap_err();
        assert_eq!(err.code, "extract");
        assert!(!dir.path().join("platform-tools").exists());
    }

    fn test_tools(sha256: &'static str) -> PinnedTools {
        PinnedTools { url: "https://example.invalid/tools.zip", sha256, files: &["adb"] }
    }

    #[test]
    fn install_rejects_bad_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let zip = tools_zip();
        let fetch = |_: &str, _: &mut dyn FnMut(u64, Option<u64>)| Ok(zip.clone());
        let tools = test_tools("0000000000000000000000000000000000000000000000000000000000000000");
        let err = install_with(&fetch, &tools, dir.path(), &mut |_| {}).unwrap_err();
        assert_eq!(err.code, "checksum");
        assert!(!is_installed_with(&tools, dir.path()));
    }

    #[test]
    fn install_succeeds_with_matching_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let zip = tools_zip();
        let sum: &'static str = Box::leak(sha256_hex(&zip).into_boxed_str());
        let fetch = |_: &str, progress: &mut dyn FnMut(u64, Option<u64>)| {
            progress(zip.len() as u64, Some(zip.len() as u64));
            Ok(zip.clone())
        };
        let tools = test_tools(sum);
        let mut phases = Vec::new();
        let path = install_with(&fetch, &tools, dir.path(), &mut |p| phases.push(p.phase)).unwrap();
        assert_eq!(path, adb_path(dir.path()));
        assert!(is_installed_with(&tools, dir.path()));
        assert_eq!(phases.first(), Some(&SetupPhase::Download));
        assert_eq!(phases.last(), Some(&SetupPhase::Extract));
    }

    #[test]
    fn install_reports_network_error() {
        let dir = tempfile::tempdir().unwrap();
        let fetch = |_: &str, _: &mut dyn FnMut(u64, Option<u64>)| -> Result<Vec<u8>, AppError> {
            Err(AppError::new("network", "hors ligne"))
        };
        let err = install_with(&fetch, &test_tools("00"), dir.path(), &mut |_| {}).unwrap_err();
        assert_eq!(err.code, "network");
    }

    /// Télécharge réellement la version épinglée (environ 17 Mo) dans un dossier temporaire :
    /// `cargo test -- --ignored live_install`
    #[test]
    #[ignore]
    fn live_install_downloads_pinned_tools() {
        let dir = tempfile::tempdir().unwrap();
        let mut last = None;
        let path = install(dir.path(), &mut |p| last = Some(p.phase)).unwrap();
        assert!(is_installed(dir.path()));
        assert_eq!(last, Some(SetupPhase::Extract));
        let out = std::process::Command::new(path).arg("version").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("37.0.3"), "{text}");
    }
}
