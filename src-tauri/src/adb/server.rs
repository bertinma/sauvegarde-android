//! Client du serveur adb local (TCP 127.0.0.1:5037).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::types::DeviceEntry;
use super::wire::{encode_request, parse_device_list, read_hex_string, read_status};
use super::AdbError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Au-delà, une lecture bloquée est traitée comme une déconnexion.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct AdbServer {
    adb_path: PathBuf,
    addr: SocketAddr,
}

impl AdbServer {
    pub fn new(adb_path: PathBuf) -> Self {
        Self::with_addr(adb_path, SocketAddr::from(([127, 0, 0, 1], 5037)))
    }

    pub(crate) fn with_addr(adb_path: PathBuf, addr: SocketAddr) -> Self {
        Self { adb_path, addr }
    }

    fn adb_command(&self, arg: &str) -> Command {
        let mut cmd = Command::new(&self.adb_path);
        cmd.arg(arg).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        cmd
    }

    /// Lance `adb start-server` (sans effet si le serveur tourne déjà).
    /// Les sorties sont ignorées : le serveur lancé en arrière-plan pourrait hériter des tubes.
    pub fn ensure_started(&self) -> Result<(), AdbError> {
        let status = self.adb_command("start-server").status()?;
        if !status.success() {
            return Err(AdbError::Fail(format!("start-server a échoué ({status})")));
        }
        Ok(())
    }

    /// Arrête le serveur adb ; les erreurs sont ignorées.
    pub fn kill(&self) {
        let _ = self.adb_command("kill-server").status();
    }

    fn connect(&self) -> Result<TcpStream, AdbError> {
        let stream = TcpStream::connect_timeout(&self.addr, CONNECT_TIMEOUT)?;
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        Ok(stream)
    }

    /// Ouvre une connexion, envoie le service et attend `OKAY`.
    fn request(&self, service: &str) -> Result<TcpStream, AdbError> {
        let mut stream = self.connect()?;
        stream.write_all(&encode_request(service))?;
        read_status(&mut stream)?;
        Ok(stream)
    }

    pub fn devices(&self) -> Result<Vec<DeviceEntry>, AdbError> {
        let mut stream = self.request("host:devices")?;
        Ok(parse_device_list(&read_hex_string(&mut stream)?))
    }

    /// Appelle `on_change` à chaque changement de la liste ; `false` arrête le suivi.
    /// Renvoie `Err(Io)` quand le serveur ferme la connexion.
    pub fn track_devices(
        &self,
        on_change: &mut dyn FnMut(Vec<DeviceEntry>) -> bool,
    ) -> Result<(), AdbError> {
        let mut stream = self.request("host:track-devices")?;
        stream.set_read_timeout(None)?;
        loop {
            let list = parse_device_list(&read_hex_string(&mut stream)?);
            if !on_change(list) {
                return Ok(());
            }
        }
    }

    /// Connexion dirigée vers un appareil ; le service suivant s'adresse au téléphone.
    pub fn transport(&self, serial: &str) -> Result<TcpStream, AdbError> {
        self.request(&format!("host:transport:{serial}"))
    }

    pub fn features(&self, serial: &str) -> Result<Vec<String>, AdbError> {
        let mut stream = self.request(&format!("host-serial:{serial}:features"))?;
        Ok(read_hex_string(&mut stream)?
            .split(',')
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(String::from)
            .collect())
    }

    /// Exécute une commande `shell:` et renvoie toute sa sortie.
    /// Réservé au module `device`, qui n'accepte que des commandes en lecture.
    pub fn shell_raw(&self, serial: &str, cmd: &str) -> Result<String, AdbError> {
        let mut stream = self.transport(serial)?;
        stream.write_all(&encode_request(&format!("shell:{cmd}")))?;
        read_status(&mut stream)?;
        let mut out = Vec::new();
        stream.read_to_end(&mut out)?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::DeviceState;
    use crate::adb::AdbError;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    /// Faux serveur : pour chaque connexion attendue, vérifie la requête reçue puis envoie la réponse.
    fn fake_server(script: Vec<(&'static [u8], Vec<u8>)>) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for (expected, reply) in script {
                let (mut sock, _) = listener.accept().unwrap();
                let mut got = vec![0u8; expected.len()];
                sock.read_exact(&mut got).unwrap();
                assert_eq!(got, expected, "requête reçue");
                sock.write_all(&reply).unwrap();
            }
        });
        (addr, handle)
    }

    fn server(addr: SocketAddr) -> AdbServer {
        AdbServer::with_addr(PathBuf::from("adb-introuvable"), addr)
    }

    #[test]
    fn devices_sends_host_devices_and_parses() {
        let (addr, h) = fake_server(vec![(
            b"000chost:devices",
            b"OKAY0015emulator-5554\tdevice\n".to_vec(),
        )]);
        let list = server(addr).devices().unwrap();
        h.join().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].serial, "emulator-5554");
        assert_eq!(list[0].state, DeviceState::Device);
    }

    #[test]
    fn transport_fail_is_error() {
        let (addr, h) = fake_server(vec![(
            b"0013host:transport:ABCD",
            b"FAIL0009not found".to_vec(),
        )]);
        let err = server(addr).transport("ABCD").unwrap_err();
        h.join().unwrap();
        assert!(matches!(&err, AdbError::Fail(m) if m == "not found"));
        assert!(err.is_disconnect());
    }

    #[test]
    fn track_devices_delivers_each_update() {
        let (addr, h) = fake_server(vec![(
            b"0012host:track-devices",
            b"OKAY0015emulator-5554\tdevice\n0000".to_vec(),
        )]);
        let mut updates: Vec<Vec<DeviceEntry>> = Vec::new();
        let res = server(addr).track_devices(&mut |l| {
            updates.push(l);
            true
        });
        h.join().unwrap();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].len(), 1);
        assert!(updates[1].is_empty());
        assert!(matches!(res, Err(AdbError::Io(_))));
    }
}
