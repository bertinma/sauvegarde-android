//! Protocole `sync:` en lecture seule : STAT/STA2, LIST/LIS2, RECV, QUIT.
//! Aucune méthode d'envoi (SEND) n'existe : le téléphone ne peut pas être modifié.
//! Format d'après `file_sync_protocol.h` d'AOSP ; tout est en little-endian.

use std::io::{Read, Write};
use std::net::TcpStream;

use super::server::AdbServer;
use super::types::{EntryKind, RemoteEntry, RemoteStat};
use super::wire::{encode_request, read_status};
use super::AdbError;

/// Taille maximale d'un bloc DATA.
const MAX_DATA: usize = 64 * 1024;
/// Longueur maximale d'un chemin accepté par adbd.
const MAX_PATH: usize = 1024;
/// Champs d'un `sync_stat_v2` après l'identifiant.
const STAT2_LEN: usize = 68;
const ENOENT: u32 = 2;

pub struct SyncClient<S: Read + Write> {
    stream: S,
    v2: bool,
}

struct Stat2 {
    error: u32,
    mode: u32,
    size: u64,
    mtime: i64,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn join(dir: &str, name: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

impl<S: Read + Write> SyncClient<S> {
    /// `stream` doit déjà être passé en mode `sync:`.
    pub fn new(stream: S, v2: bool) -> Self {
        Self { stream, v2 }
    }

    fn send_request(&mut self, id: &[u8; 4], path: &str) -> Result<(), AdbError> {
        if path.len() > MAX_PATH {
            return Err(AdbError::Protocol(format!("chemin trop long ({} octets)", path.len())));
        }
        let mut buf = Vec::with_capacity(8 + path.len());
        buf.extend_from_slice(id);
        buf.extend_from_slice(&(path.len() as u32).to_le_bytes());
        buf.extend_from_slice(path.as_bytes());
        self.stream.write_all(&buf)?;
        Ok(())
    }

    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], AdbError> {
        let mut buf = [0u8; N];
        self.stream.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn read_u32(&mut self) -> Result<u32, AdbError> {
        Ok(u32::from_le_bytes(self.read_bytes::<4>()?))
    }

    fn read_vec(&mut self, len: usize) -> Result<Vec<u8>, AdbError> {
        let mut buf = vec![0u8; len];
        self.stream.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn read_stat2(&mut self) -> Result<Stat2, AdbError> {
        let b = self.read_bytes::<STAT2_LEN>()?;
        // error u32 | dev u64 | ino u64 | mode u32 | nlink u32 | uid u32 | gid u32 | size u64 | atime i64 | mtime i64 | ctime i64
        Ok(Stat2 {
            error: u32_at(&b, 0),
            mode: u32_at(&b, 20),
            size: u64_at(&b, 36),
            mtime: u64_at(&b, 52) as i64,
        })
    }

    /// `FAIL` déjà lu : lit la longueur et le message.
    fn read_fail(&mut self) -> AdbError {
        let msg = self
            .read_u32()
            .and_then(|len| self.read_vec(len.min(64 * 1024) as usize));
        match msg {
            Ok(m) => AdbError::Fail(String::from_utf8_lossy(&m).into_owned()),
            Err(e) => e,
        }
    }

    fn unexpected(id: &[u8; 4]) -> AdbError {
        AdbError::Protocol(format!("identifiant inattendu {:?}", String::from_utf8_lossy(id)))
    }

    pub fn stat(&mut self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
        if self.v2 {
            self.send_request(b"STA2", path)?;
            let id = self.read_bytes::<4>()?;
            if &id != b"STA2" {
                return Err(Self::unexpected(&id));
            }
            let st = self.read_stat2()?;
            match st.error {
                0 if st.mode != 0 => Ok(Some(RemoteStat {
                    kind: EntryKind::from_mode(st.mode),
                    size: st.size,
                    mtime: st.mtime,
                })),
                0 | ENOENT => Ok(None),
                e => Err(AdbError::Protocol(format!("stat {path}: erreur {e}"))),
            }
        } else {
            self.send_request(b"STAT", path)?;
            let id = self.read_bytes::<4>()?;
            if &id != b"STAT" {
                return Err(Self::unexpected(&id));
            }
            let (mode, size, mtime) = (self.read_u32()?, self.read_u32()?, self.read_u32()?);
            if mode == 0 {
                return Ok(None);
            }
            Ok(Some(RemoteStat { kind: EntryKind::from_mode(mode), size: size as u64, mtime: mtime as i64 }))
        }
    }

    /// Contenu d'un dossier, sans `.` ni `..`.
    pub fn list(&mut self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
        let mut out = Vec::new();
        self.send_request(if self.v2 { b"LIS2" } else { b"LIST" }, dir)?;
        loop {
            let id = self.read_bytes::<4>()?;
            let (mode, size, mtime) = match &id {
                b"DNT2" if self.v2 => {
                    let st = self.read_stat2()?;
                    (st.mode, st.size, st.mtime)
                }
                b"DENT" if !self.v2 => {
                    let (mode, size, mtime) = (self.read_u32()?, self.read_u32()?, self.read_u32()?);
                    (mode, size as u64, mtime as i64)
                }
                b"DONE" => {
                    // Fin : une entrée vide (v1 : 16 octets ; v2 : 68 + longueur du nom).
                    let rest = if self.v2 { STAT2_LEN + 4 } else { 16 };
                    self.read_vec(rest)?;
                    return Ok(out);
                }
                b"FAIL" => return Err(self.read_fail()),
                _ => return Err(Self::unexpected(&id)),
            };
            let name_len = self.read_u32()? as usize;
            if name_len > MAX_PATH {
                return Err(AdbError::Protocol(format!("nom trop long ({name_len})")));
            }
            let name = String::from_utf8_lossy(&self.read_vec(name_len)?).into_owned();
            if name == "." || name == ".." {
                continue;
            }
            out.push(RemoteEntry {
                path: join(dir, &name),
                name,
                kind: EntryKind::from_mode(mode),
                size,
                mtime,
            });
        }
    }

    /// Copie le fichier `path` dans `sink` ; `on_bytes` reçoit la taille de chaque bloc.
    pub fn recv(
        &mut self,
        path: &str,
        sink: &mut dyn Write,
        on_bytes: &mut dyn FnMut(u64),
    ) -> Result<u64, AdbError> {
        self.send_request(b"RECV", path)?;
        let mut total = 0u64;
        let mut buf = vec![0u8; MAX_DATA];
        loop {
            let id = self.read_bytes::<4>()?;
            match &id {
                b"DATA" => {
                    let len = self.read_u32()? as usize;
                    if len > MAX_DATA {
                        return Err(AdbError::Protocol(format!("bloc DATA trop grand ({len})")));
                    }
                    self.stream.read_exact(&mut buf[..len])?;
                    sink.write_all(&buf[..len])?;
                    total += len as u64;
                    on_bytes(len as u64);
                }
                b"DONE" => {
                    self.read_u32()?;
                    return Ok(total);
                }
                b"FAIL" => return Err(self.read_fail()),
                _ => return Err(Self::unexpected(&id)),
            }
        }
    }

    pub fn quit(mut self) -> Result<(), AdbError> {
        let mut buf = b"QUIT".to_vec();
        buf.extend_from_slice(&0u32.to_le_bytes());
        self.stream.write_all(&buf)?;
        Ok(())
    }
}

/// Ouvre une session `sync:` sur l'appareil.
pub fn open_sync(server: &AdbServer, serial: &str, v2: bool) -> Result<SyncClient<TcpStream>, AdbError> {
    let mut stream = server.transport(serial)?;
    stream.write_all(&encode_request("sync:"))?;
    read_status(&mut stream)?;
    Ok(SyncClient::new(stream, v2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::{EntryKind, RemoteStat};
    use crate::adb::AdbError;
    use std::io::{Cursor, Read, Write};

    struct FakeStream {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl FakeStream {
        fn new(input: Vec<u8>) -> Self {
            Self { input: Cursor::new(input), output: Vec::new() }
        }
    }
    impl Read for FakeStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.input.read(buf)
        }
    }
    impl Write for FakeStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const FILE: u32 = 0o100644;
    const DIR: u32 = 0o040755;

    /// Les 68 octets d'un `sync_stat_v2` après l'identifiant.
    fn stat2_fields(error: u32, mode: u32, size: u64, mtime: i64) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(error.to_le_bytes());
        v.extend(1u64.to_le_bytes()); // dev
        v.extend(2u64.to_le_bytes()); // ino
        v.extend(mode.to_le_bytes());
        v.extend(1u32.to_le_bytes()); // nlink
        v.extend(0u32.to_le_bytes()); // uid
        v.extend(0u32.to_le_bytes()); // gid
        v.extend(size.to_le_bytes());
        v.extend(mtime.to_le_bytes()); // atime
        v.extend(mtime.to_le_bytes());
        v.extend(mtime.to_le_bytes()); // ctime
        v
    }

    fn sta2(error: u32, mode: u32, size: u64, mtime: i64) -> Vec<u8> {
        let mut v = b"STA2".to_vec();
        v.extend(stat2_fields(error, mode, size, mtime));
        v
    }

    fn dnt2(name: &str, mode: u32, size: u64, mtime: i64) -> Vec<u8> {
        let mut v = b"DNT2".to_vec();
        v.extend(stat2_fields(0, mode, size, mtime));
        v.extend((name.len() as u32).to_le_bytes());
        v.extend(name.as_bytes());
        v
    }

    fn dent_v1(name: &str, mode: u32, size: u32, mtime: u32) -> Vec<u8> {
        let mut v = b"DENT".to_vec();
        for x in [mode, size, mtime, name.len() as u32] {
            v.extend(x.to_le_bytes());
        }
        v.extend(name.as_bytes());
        v
    }

    fn frame(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend((payload.len() as u32).to_le_bytes());
        v.extend(payload);
        v
    }

    #[test]
    fn stat_v2_reports_64bit_size() {
        let mut c = SyncClient::new(FakeStream::new(sta2(0, FILE, 4_718_592_000, 1_700_000_000)), true);
        let st = c.stat("/sdcard/x.mp4").unwrap();
        assert_eq!(
            st,
            Some(RemoteStat { kind: EntryKind::File, size: 4_718_592_000, mtime: 1_700_000_000 })
        );
        let mut expected = b"STA2".to_vec();
        expected.extend(13u32.to_le_bytes());
        expected.extend(b"/sdcard/x.mp4");
        assert_eq!(c.stream.output, expected);
    }

    #[test]
    fn stat_v1_missing_file_is_none() {
        let mut input = b"STAT".to_vec();
        input.extend([0u8; 12]);
        let mut c = SyncClient::new(FakeStream::new(input), false);
        assert_eq!(c.stat("/sdcard/absent").unwrap(), None);
        assert_eq!(&c.stream.output[..4], b"STAT");
    }

    #[test]
    fn stat_v2_enoent_is_none() {
        let mut c = SyncClient::new(FakeStream::new(sta2(2, 0, 0, 0)), true);
        assert_eq!(c.stat("/sdcard/absent").unwrap(), None);
    }

    #[test]
    fn list_v2_parses_entries_and_skips_dots() {
        let mut input = Vec::new();
        input.extend(dnt2(".", DIR, 0, 0));
        input.extend(dnt2("..", DIR, 0, 0));
        input.extend(dnt2("IMG_1.jpg", FILE, 5_000_000_000, 1_600_000_000));
        input.extend(dnt2("Camera", DIR, 4096, 1_600_000_001));
        input.extend(b"DONE");
        input.extend([0u8; 72]);
        let mut c = SyncClient::new(FakeStream::new(input), true);
        let l = c.list("/sdcard/DCIM/").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].path, "/sdcard/DCIM/IMG_1.jpg");
        assert_eq!(l[0].name, "IMG_1.jpg");
        assert_eq!(l[0].kind, EntryKind::File);
        assert_eq!(l[0].size, 5_000_000_000);
        assert_eq!(l[0].mtime, 1_600_000_000);
        assert_eq!(l[1].path, "/sdcard/DCIM/Camera");
        assert_eq!(l[1].kind, EntryKind::Dir);
        assert_eq!(&c.stream.output[..4], b"LIS2");
    }

    #[test]
    fn list_v1_parses_entries() {
        let mut input = Vec::new();
        input.extend(dent_v1(".", DIR, 0, 0));
        input.extend(dent_v1("notes.txt", FILE, 42, 1_500_000_000));
        input.extend(b"DONE");
        input.extend([0u8; 16]);
        let mut c = SyncClient::new(FakeStream::new(input), false);
        let l = c.list("/sdcard/Documents").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, "/sdcard/Documents/notes.txt");
        assert_eq!(l[0].size, 42);
        assert_eq!(l[0].mtime, 1_500_000_000);
        assert_eq!(&c.stream.output[..4], b"LIST");
    }

    #[test]
    fn recv_streams_chunks_and_reports_bytes() {
        let mut input = frame(b"DATA", b"abc");
        input.extend(frame(b"DATA", b"de"));
        input.extend(b"DONE");
        input.extend(0u32.to_le_bytes());
        let mut c = SyncClient::new(FakeStream::new(input), true);
        let mut sink = Vec::new();
        let mut seen = Vec::new();
        let n = c.recv("/sdcard/a.txt", &mut sink, &mut |b| seen.push(b)).unwrap();
        assert_eq!(n, 5);
        assert_eq!(sink, b"abcde");
        assert_eq!(seen, [3, 2]);
        assert_eq!(&c.stream.output[..4], b"RECV");
    }

    #[test]
    fn recv_fail_returns_message() {
        let mut c = SyncClient::new(FakeStream::new(frame(b"FAIL", b"No such file")), true);
        let err = c.recv("/sdcard/absent", &mut Vec::new(), &mut |_| {}).unwrap_err();
        assert!(matches!(err, AdbError::Fail(m) if m == "No such file"));
    }

    #[test]
    fn recv_truncated_stream_is_disconnect() {
        let mut input = b"DATA".to_vec();
        input.extend(10u32.to_le_bytes());
        input.extend(b"abcd");
        let mut c = SyncClient::new(FakeStream::new(input), true);
        let err = c.recv("/sdcard/a.bin", &mut Vec::new(), &mut |_| {}).unwrap_err();
        assert!(err.is_disconnect(), "{err:?}");
    }

    /// Avec l'émulateur démarré :
    /// `ADB_PATH=… ADB_SERIAL=emulator-5554 cargo test -- --ignored live_`
    #[test]
    #[ignore]
    fn live_emulator_lists_sdcard() {
        use crate::adb::server::AdbServer;
        let adb = std::env::var("ADB_PATH").expect("ADB_PATH");
        let serial = std::env::var("ADB_SERIAL").expect("ADB_SERIAL");
        let server = AdbServer::new(adb.into());
        server.ensure_started().unwrap();
        let features = server.features(&serial).unwrap();
        let v2 = features.iter().any(|f| f == "ls_v2") && features.iter().any(|f| f == "stat_v2");
        let mut c = open_sync(&server, &serial, v2).unwrap();
        let l = c.list("/sdcard/").unwrap();
        assert!(l.iter().any(|e| e.name == "DCIM"), "{l:?}");
        c.quit().unwrap();
    }
}
