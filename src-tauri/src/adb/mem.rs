//! Téléphone simulé en mémoire, pour les tests de toute la crate.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::sync::Mutex;

use super::AdbError;
use super::device::{Device, PropKey, ReadOnlyCmd};
use super::types::{EntryKind, RemoteEntry, RemoteStat};

enum Node {
    Dir,
    /// `content` vaut `None` pour un gros fichier simulé (liste et stat seulement).
    File {
        content: Option<Vec<u8>>,
        size: u64,
        mtime: i64,
    },
}

pub struct MemDevice {
    serial: String,
    nodes: BTreeMap<String, Node>,
    unreadable: BTreeSet<String>,
    props: [String; 3],
    fail_pull: Mutex<Option<(String, u64)>>,
}

fn normalize(path: &str) -> String {
    let p = path.trim_end_matches('/');
    if p.is_empty() { "/".to_string() } else { p.to_string() }
}

fn parent(path: &str) -> Option<&str> {
    let (p, _) = path.rsplit_once('/')?;
    Some(if p.is_empty() { "/" } else { p })
}

impl MemDevice {
    pub fn new(serial: &str) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert("/".to_string(), Node::Dir);
        Self {
            serial: serial.to_string(),
            nodes,
            unreadable: BTreeSet::new(),
            props: ["Google".into(), "Pixel 8".into(), "14".into()],
            fail_pull: Mutex::new(None),
        }
    }

    fn add_dirs(&mut self, path: &str) {
        let mut p = path;
        while let Some(par) = parent(p) {
            self.nodes.entry(par.to_string()).or_insert(Node::Dir);
            if par == "/" {
                break;
            }
            p = par;
        }
    }

    /// Ajoute un fichier ; les dossiers parents sont créés.
    pub fn with_file(mut self, path: &str, content: &[u8], mtime: i64) -> Self {
        let path = normalize(path);
        self.add_dirs(&path);
        let size = content.len() as u64;
        self.nodes.insert(path, Node::File { content: Some(content.to_vec()), size, mtime });
        self
    }

    /// Fichier visible (liste, stat) mais dont la lecture échoue : sert aux tests de taille.
    pub fn with_big_file(mut self, path: &str, size: u64, mtime: i64) -> Self {
        let path = normalize(path);
        self.add_dirs(&path);
        self.nodes.insert(path, Node::File { content: None, size, mtime });
        self
    }

    /// Dossier dont la liste échoue (« Permission denied »).
    pub fn with_unreadable_dir(mut self, path: &str) -> Self {
        let path = normalize(path);
        self.add_dirs(&path);
        self.nodes.insert(path.clone(), Node::Dir);
        self.unreadable.insert(path);
        self
    }

    /// Le prochain `pull` de `path` écrit `after_bytes` octets puis simule un débranchement.
    pub fn fail_next_pull(&self, path: &str, after_bytes: u64) {
        *self.fail_pull.lock().unwrap() = Some((normalize(path), after_bytes));
    }

    pub fn with_props(mut self, manufacturer: &str, model: &str, android: &str) -> Self {
        self.props = [manufacturer.into(), model.into(), android.into()];
        self
    }

    fn entry(&self, path: &str, node: &Node) -> RemoteEntry {
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let (kind, size, mtime) = match node {
            Node::Dir => (EntryKind::Dir, 4096, 0),
            Node::File { size, mtime, .. } => (EntryKind::File, *size, *mtime),
        };
        RemoteEntry { path: path.to_string(), name, kind, size, mtime }
    }
}

impl Device for MemDevice {
    fn serial(&self) -> &str {
        &self.serial
    }

    fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError> {
        let dir = normalize(dir);
        if self.unreadable.contains(&dir) {
            return Err(AdbError::Fail("Permission denied".into()));
        }
        // Comme adbd : un dossier absent donne une liste vide.
        Ok(self
            .nodes
            .iter()
            .filter(|(p, _)| p.as_str() != "/" && parent(p) == Some(dir.as_str()))
            .map(|(p, n)| self.entry(p, n))
            .collect())
    }

    fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError> {
        let path = normalize(path);
        Ok(self.nodes.get(&path).map(|n| {
            let e = self.entry(&path, n);
            RemoteStat { kind: e.kind, size: e.size, mtime: e.mtime }
        }))
    }

    fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError> {
        let path = normalize(path);
        let content = match self.nodes.get(&path) {
            Some(Node::File { content: Some(c), .. }) => c,
            Some(Node::File { content: None, .. }) => {
                return Err(AdbError::Protocol("fichier simulé sans contenu".into()));
            }
            _ => return Err(AdbError::Fail("No such file or directory".into())),
        };
        let fail = {
            let mut f = self.fail_pull.lock().unwrap();
            match f.as_ref() {
                Some((p, after)) if *p == path => {
                    let after = *after;
                    *f = None;
                    Some(after)
                }
                _ => None,
            }
        };
        if let Some(after) = fail {
            let part = &content[..(after as usize).min(content.len())];
            sink.write_all(part)?;
            on_bytes(part.len() as u64);
            return Err(AdbError::Io(io::Error::from(io::ErrorKind::UnexpectedEof)));
        }
        for chunk in content.chunks(64 * 1024) {
            sink.write_all(chunk)?;
            on_bytes(chunk.len() as u64);
        }
        Ok(content.len() as u64)
    }

    fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError> {
        Ok(match cmd {
            ReadOnlyCmd::GetProp(PropKey::Manufacturer) => format!("{}\n", self.props[0]),
            ReadOnlyCmd::GetProp(PropKey::Model) => format!("{}\n", self.props[1]),
            ReadOnlyCmd::GetProp(PropKey::AndroidVersion) => format!("{}\n", self.props[2]),
            ReadOnlyCmd::DfSdcard => "Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 115360768 60000000 55360768 53% /storage/emulated\n".into(),
            ReadOnlyCmd::LsStorage => {
                let mut out = String::from("emulated\nself\n");
                for e in self.list("/storage")? {
                    out.push_str(&e.name);
                    out.push('\n');
                }
                out
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::device::Device;
    use crate::adb::types::EntryKind;

    #[test]
    fn mem_device_lists_and_pulls() {
        let dev = MemDevice::new("S").with_file("/sdcard/DCIM/a.jpg", b"xyz", 5);
        let l = dev.list("/sdcard/DCIM").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, "/sdcard/DCIM/a.jpg");
        assert_eq!(l[0].size, 3);
        assert_eq!(l[0].kind, EntryKind::File);
        let root = dev.list("/sdcard/").unwrap();
        assert_eq!(root[0].name, "DCIM");
        assert_eq!(root[0].kind, EntryKind::Dir);
        let mut out = Vec::new();
        assert_eq!(dev.pull("/sdcard/DCIM/a.jpg", &mut out, &mut |_| {}).unwrap(), 3);
        assert_eq!(out, b"xyz");
    }

    #[test]
    fn mem_device_simulates_failures() {
        let dev = MemDevice::new("S")
            .with_file("/sdcard/a.bin", b"abcdef", 1)
            .with_big_file("/sdcard/big.mp4", 5_000_000_000, 2)
            .with_unreadable_dir("/sdcard/Android/data");
        assert_eq!(dev.stat("/sdcard/big.mp4").unwrap().unwrap().size, 5_000_000_000);
        assert!(dev.list("/sdcard/Android/data").is_err());
        dev.fail_next_pull("/sdcard/a.bin", 2);
        let mut out = Vec::new();
        let err = dev.pull("/sdcard/a.bin", &mut out, &mut |_| {}).unwrap_err();
        assert!(err.is_disconnect());
        assert_eq!(out, b"ab");
        let mut out = Vec::new();
        dev.pull("/sdcard/a.bin", &mut out, &mut |_| {}).unwrap();
        assert_eq!(out, b"abcdef");
    }
}
