//! Client maison du serveur adb (protocole `host:*`, `sync:`, `shell:`).
//! Le téléphone n'est jamais modifié : aucune commande d'écriture n'est exposée.

pub mod device;
pub mod info;
#[cfg(test)]
pub mod mem;
pub mod server;
pub mod sync;
pub mod types;
pub mod wire;

use std::io::ErrorKind;

#[derive(Debug, thiserror::Error)]
pub enum AdbError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("fail: {0}")]
    Fail(String),
    #[error("protocol: {0}")]
    Protocol(String),
}

impl AdbError {
    /// Vrai si l'erreur signifie que le téléphone (ou le serveur adb) a disparu.
    pub fn is_disconnect(&self) -> bool {
        match self {
            AdbError::Io(e) => matches!(
                e.kind(),
                ErrorKind::UnexpectedEof
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::BrokenPipe
                    | ErrorKind::TimedOut
                    | ErrorKind::WouldBlock
                    // Plus de serveur adb sur le port 5037 (tué par un autre adb) : il redémarre.
                    | ErrorKind::ConnectionRefused
                    | ErrorKind::NotConnected
            ),
            AdbError::Fail(m) => {
                let m = m.to_lowercase();
                m.contains("not found") || m.contains("offline") || m.contains("closed")
            }
            AdbError::Protocol(_) => false,
        }
    }
}
