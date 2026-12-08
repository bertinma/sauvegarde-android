//! Le téléphone vu par le reste de l'app : lecture seule, garantie par les types.
//! `Device::shell` n'accepte qu'un `ReadOnlyCmd`, et la session sync n'a pas d'envoi.

use std::io::Write;
use std::sync::Arc;

use super::AdbError;
use super::server::AdbServer;
use super::sync::open_sync;
use super::types::{RemoteEntry, RemoteStat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKey {
    Manufacturer,
    Model,
    AndroidVersion,
}

impl PropKey {
    fn property(self) -> &'static str {
        match self {
            PropKey::Manufacturer => "ro.product.manufacturer",
            PropKey::Model => "ro.product.model",
            PropKey::AndroidVersion => "ro.build.version.release",
        }
    }
}

/// Les seules commandes shell que l'app peut envoyer au téléphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOnlyCmd {
    GetProp(PropKey),
    DfSdcard,
    LsStorage,
}

impl ReadOnlyCmd {
    pub fn command_line(&self) -> String {
        match self {
            ReadOnlyCmd::GetProp(key) => format!("getprop {}", key.property()),
            ReadOnlyCmd::DfSdcard => "df -k /sdcard".to_string(),
            ReadOnlyCmd::LsStorage => "ls /storage".to_string(),
        }
    }
}

pub trait Device: Send + Sync {
    fn serial(&self) -> &str;
    fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError>;
    fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError>;
    fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError>;
    fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError>;
}

/// Un vrai téléphone, joint via le serveur adb. Une session sync par appel.
pub struct AdbDevice {
    server: Arc<AdbServer>,
    serial: String,
    v2: bool,
}

impl AdbDevice {
    pub fn connect(server: Arc<AdbServer>, serial: &str) -> Result<Self, AdbError> {
        let features = server.features(serial)?;
        let has = |f: &str| features.iter().any(|x| x == f);
        let v2 = has("ls_v2") && has("stat_v2");
        Ok(Self { server, serial: serial.to_string(), v2 })
    }

    /// Pour les tests en direct : parler comme à un Android 10 ou plus ancien (sync v1).
    #[cfg(test)]
    pub(crate) fn with_sync_v1(mut self) -> Self {
        self.v2 = false;
        self
    }
}

impl Device for AdbDevice {
    fn serial(&self) -> &str {
        &self.serial
    }

    fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
        let mut sync = open_sync(&self.server, &self.serial, self.v2)?;
        let out = sync.list(dir)?;
        let _ = sync.quit();
        Ok(out)
    }

    fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
        let mut sync = open_sync(&self.server, &self.serial, self.v2)?;
        let out = sync.stat(path)?;
        let _ = sync.quit();
        Ok(out)
    }

    fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
        let mut sync = open_sync(&self.server, &self.serial, self.v2)?;
        let out = sync.recv(path, sink, on_bytes)?;
        let _ = sync.quit();
        Ok(out)
    }

    fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
        self.server.shell_raw(&self.serial, &cmd.command_line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_commands_are_fixed() {
        assert_eq!(ReadOnlyCmd::GetProp(PropKey::Model).command_line(), "getprop ro.product.model");
        assert_eq!(ReadOnlyCmd::GetProp(PropKey::Manufacturer).command_line(), "getprop ro.product.manufacturer");
        assert_eq!(ReadOnlyCmd::GetProp(PropKey::AndroidVersion).command_line(), "getprop ro.build.version.release");
        assert_eq!(ReadOnlyCmd::DfSdcard.command_line(), "df -k /sdcard");
        assert_eq!(ReadOnlyCmd::LsStorage.command_line(), "ls /storage");
    }

    /// Avec l'émulateur démarré et rempli (scripts/seed-emulator.sh) :
    /// `ADB_PATH=… ADB_SERIAL=emulator-5554 cargo test -- --ignored live_`
    #[test]
    #[ignore]
    fn live_emulator_reads_info_and_pulls() {
        use crate::adb::info::read_device_info;
        use crate::adb::types::EntryKind;
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let server = Arc::new(AdbServer::new(adb.into()));
        server.ensure_started().unwrap();
        let dev = AdbDevice::connect(server, &serial).unwrap();
        let info = read_device_info(&dev).unwrap();
        assert!(!info.model.is_empty());
        assert!(info.storage_total > 0, "{info:?}");
        let docs = dev.list("/sdcard/Documents").unwrap();
        let file = docs.iter().find(|e| e.kind == EntryKind::File).expect("un fichier dans Documents");
        let st = dev.stat(&file.path).unwrap().unwrap();
        let mut out = Vec::new();
        let n = dev.pull(&file.path, &mut out, &mut |_| {}).unwrap();
        assert_eq!(n, st.size);
        assert_eq!(out.len() as u64, st.size);
    }
}
