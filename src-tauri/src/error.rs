//! Erreurs envoyées à l'interface : un code (traduit par `fr.errors`) et un détail pour les journaux.
//!
//! Codes : "terms-not-accepted" "network" "checksum" "extract" "adb-start" "device-gone" "read-failed"
//!         "dest-unavailable" "dest-full" "too-big-for-fat" "too-big" "dir-unreadable"
//!         "dest-readonly" "bad-name" "internal"

use serde::Serialize;

use crate::adb::AdbError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: &'static str,
    /// Pour les journaux seulement : jamais affiché tel quel.
    pub detail: String,
}

impl AppError {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self { code, detail: detail.into() }
    }

    pub fn internal(detail: impl std::fmt::Display) -> Self {
        Self::new("internal", detail.to_string())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for AppError {}

impl From<AdbError> for AppError {
    fn from(e: AdbError) -> Self {
        let code = if e.is_disconnect() { "device-gone" } else { "internal" };
        Self::new(code, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::AdbError;

    #[test]
    fn adb_disconnect_maps_to_device_gone() {
        let e: AppError = AdbError::Fail("device 'X' not found".into()).into();
        assert_eq!(e.code, "device-gone");
        let e: AppError = AdbError::Protocol("bizarre".into()).into();
        assert_eq!(e.code, "internal");
    }
}
