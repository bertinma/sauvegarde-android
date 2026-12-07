# Sauvegarde Android — plan de mise en œuvre

> **Pour les agents :** SOUS-SKILL REQUIS : superpowers:subagent-driven-development (recommandé) ou superpowers:executing-plans pour exécuter ce plan tâche par tâche. Les étapes utilisent des cases à cocher (`- [ ]`).

**Objectif :** une app de bureau (macOS et Windows) qui :
- guide l'activation du débogage USB ;
- permet de parcourir les fichiers d'un téléphone Android ;
- les sauvegarde vers un dossier ou un disque externe, sans jamais rien modifier sur le téléphone.

**Architecture :**
- **Backend Rust**, qui :
  - télécharge l'adb officiel de Google au premier lancement ;
  - démarre le serveur adb ;
  - lui parle avec **notre propre client** du protocole serveur : `host:*`, transport, `sync:` en v1 et v2, `shell:`.
- **Un trait `Device`** porte toute la logique métier (catégories, planification, copie). Les tests l'exercent avec un téléphone simulé en mémoire.
- **Interface React** : elle appelle des commandes Tauri et écoute des événements Tauri.

**Pile :**
- Tauri 2, Rust (toolchain épinglée **1.90.0**), React 19 + TypeScript + Vite, Vitest.
- Crates : `serde`/`serde_json`, `thiserror`, `ureq`, `zip`, `sha2`, `hex`, `fs4`, `filetime`, `keepawake`, `image` (sans fonctions par défaut ; `jpeg`, `png`, `webp`, `gif`), `chrono`, `base64`, `libc` (macOS), `windows-sys` (Windows), `tempfile` (tests).
- Plugins Tauri : `dialog`, `opener`, `updater`, `process`.

**Spec :** `docs/superpowers/specs/2026-12-07-sauvegarde-android-design.md`

## Contraintes globales

- **Le téléphone reste en lecture seule, et ce sont les types qui le garantissent :**
  - `SyncClient` n'a aucune méthode d'envoi (pas de `SEND`) ;
  - `Device::shell` n'accepte qu'un `ReadOnlyCmd` : `getprop <clé autorisée>`, `df -k /sdcard` ou `ls /storage`.
- **Systèmes :** macOS (binaire universel) et Windows. Le code doit compiler sous Linux, mais aucun paquet Linux n'est produit.
- **Interface en français.** Tous les textes sont dans `src/i18n/fr.ts`. Le Rust ne renvoie que des **codes** d'erreur (`AppError { code, detail }`), jamais un message d'adb brut. `detail` sert seulement aux journaux.
- **Destination :** `<dossier choisi>/<nom du téléphone>/`, avec la structure du téléphone reproduite. Le registre est `<dossier choisi>/.sauvegarde-android.json`.
- **La sauvegarde n'écrase ni ne supprime jamais rien.** Une nouvelle version est gardée à côté, sous le nom `nom (version du AAAA-MM-JJ).ext`.
- **Écriture d'un fichier :** dans `nom.part`, puis renommage, puis date de modification réglée sur celle du téléphone.
- **Exclusions :** dossiers `.thumbnails`, fichiers `.trashed-*` et `.pending-*`, ainsi que `Android/data` et `Android/obb`.
- **adb :** une version épinglée de platform-tools, téléchargée depuis `https://dl.google.com/android/repository/` :
  - empreinte SHA-256 vérifiée ;
  - extraction dans `app_data_dir()/platform-tools/` ;
  - seulement après la case « J'accepte les conditions de Google », qui renvoie à https://developer.android.com/studio/terms.
- **Progression :** au plus un événement toutes les 250 ms, plus un événement final.
- **Identité de l'app :**
  - identifiant `fr.sauvegardeandroid.app` ;
  - nom « Sauvegarde Android » ;
  - crate `adb-transfer`, lib `adb_transfer_lib`.
- **Git :** un commit local à la fin de chaque tâche. **Aucun push**, aucun dépôt distant, aucun secret GitHub sans accord explicite de l'utilisateur.

## Points de vigilance (Review Focus)

1. **Deux fichiers du téléphone visent le même chemin local.** Ça arrive avec des noms nettoyés (`a:b.txt` et `a_b.txt`) ou une casse différente (`IMG.jpg` et `img.jpg`) sur un disque insensible à la casse. Les deux doivent être gardés, le second sous `nom (2).ext`, de façon stable d'une sauvegarde à l'autre. → Task 8, `collision_keeps_both`.
2. **Sauvegarde relancée un autre jour après une modification.** Il ne faut pas créer une nouvelle version chaque jour. On saute le fichier si l'original ou une version existante `nom (version du …)` a la même taille. → Task 8, `existing_version_same_size_is_skipped`.
3. **Nom trop long une fois le suffixe de version ajouté** (plus de 255 octets). Il faut tronquer le radical en gardant l'extension et sans couper un caractère UTF-8. → Task 8, `long_names_are_truncated_on_char_boundary`.
4. **Disque de destination plein ou débranché pendant la copie.** La copie entière s'arrête avec un seul code (`dest-full` ou `dest-unavailable`), au lieu d'aligner des milliers d'échecs fichier par fichier. → Task 9, `destination_write_error_stops_whole_copy`.
5. **Dossier illisible sur le téléphone** (réponse FAIL ou permission refusée, par exemple `Android/data` sur Android 11+). Le parcours l'ignore et continue. → Task 7, `walker_skips_unreadable_dirs`.

---

## Structure des fichiers

```
rust-toolchain.toml
package.json · vite.config.ts · tsconfig.json · index.html
src/
  main.tsx · App.tsx · styles.css
  i18n/fr.ts                       tous les textes + libellés des codes d'erreur
  api.ts                           types partagés + wrappers invoke/listen
  format.ts (+ format.test.ts)     tailles et durées en français
  state/connection.ts (+ .test.ts) états des appareils → vue de connexion
  screens/  SetupScreen · GuideScreen · HomeScreen · PhoneNameDialog · BrowseScreen
            TransferScreen · DoneScreen · NotCoveredScreen · UpdateBanner   (.tsx)
  illustrations/  AboutPhone · BuildNumber · DevOptions · UsbCable · AllowDialog · DisableDebugging (.tsx, SVG)
src-tauri/
  Cargo.toml · tauri.conf.json · capabilities/default.json
  src/main.rs · lib.rs             plugins, état partagé, enregistrement des commandes
  src/error.rs                     AppError { code, detail }
  src/commands.rs                  commandes Tauri fines (délèguent aux modules)
  src/setup.rs                     téléchargement / vérification / extraction de platform-tools
  src/adb/  mod.rs (AdbError) · types.rs · wire.rs · server.rs · sync.rs · device.rs · info.rs · mem.rs (#[cfg(test)])
  src/watch.rs                     suivi des appareils, Presence, événements
  src/catalog/  mod.rs · categories.rs · walker.rs
  src/backup/   mod.rs · names.rs · registry.rs · plan.rs · checks.rs · engine.rs
  src/thumbs.rs
.github/workflows/ci.yml · release.yml
scripts/start-emulator.sh · seed-emulator.sh · docs/dev/emulateur.md   (session émulateur)
README.md
```

---

### Task 1 : Squelette du projet

**Fichiers :**
- Créer : `rust-toolchain.toml`, le squelette Tauri (`package.json`, `src/`, `src-tauri/`), `src/format.ts`, `src/format.test.ts`
- Modifier : `.gitignore`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`

**Interfaces :**
- Produit : `formatBytes(n: number): string` et `formatDuration(secs: number): string` dans `src/format.ts`.

- [ ] **Étape 1 : épingler Rust.** `rust-toolchain.toml` :

```toml
[toolchain]
channel = "1.90.0"
components = ["rustfmt", "clippy"]
```

- [ ] **Étape 2 : générer le squelette.**
  - Lancer `npm create tauri-app@latest` (modèle React + TypeScript, gestionnaire npm) dans le dossier scratch, avec le nom `sauvegarde-android`.
  - Déplacer le résultat à la racine du dépôt, qui n'est pas vide (`docs/` et `.claude/` y sont déjà).
- [ ] **Étape 3 : régler l'identité de l'app.**
  - `tauri.conf.json` : `productName` « Sauvegarde Android », `identifier` `fr.sauvegardeandroid.app`.
  - Fenêtre : titre « Sauvegarde Android », 1000×720, minimum 860×600.
  - `Cargo.toml` : `name = "adb-transfer"`, lib `adb_transfer_lib`.
- [ ] **Étape 4 : installer Vitest.** `npm i -D vitest` et le script `"test": "vitest run"`. `.gitignore` doit couvrir `node_modules`, `dist` et `src-tauri/target`.
- [ ] **Étape 5 : écrire le test qui échoue**, `src/format.test.ts` :

```ts
expect(formatBytes(0)).toBe("0 o");
expect(formatBytes(1536)).toBe("1,5 Ko");
expect(formatBytes(1.25 * 1024 ** 3)).toBe("1,3 Go");   // 1 décimale sous 10
expect(formatBytes(38 * 1024 ** 3)).toBe("38 Go");      // aucune décimale à partir de 10
expect(formatDuration(45)).toBe("moins d'une minute");
expect(formatDuration(190)).toBe("environ 3 min");
expect(formatDuration(3 * 3600 + 20 * 60)).toBe("environ 3 h 20");
```

- [ ] **Étape 6 :** `npm test`. Attendu : ÉCHEC, car `formatBytes` n'existe pas encore.
- [ ] **Étape 7 : implémenter `src/format.ts`.** Base 1024, unités `o`, `Ko`, `Mo`, `Go`, `To`, virgule décimale.
- [ ] **Étape 8 : vérifier.**
  - `npm test` : RÉUSSITE.
  - `cargo check --manifest-path src-tauri/Cargo.toml` : sans erreur.
  - `npm run tauri dev` : la fenêtre « Sauvegarde Android » s'ouvre.
- [ ] **Étape 9 : commit.** `git add -A && git commit -m "chore: squelette Tauri 2 React-TS"`

---

### Task 2 : Environnement émulateur

Cette tâche a été proposée dans une session séparée (« Émulateur Android de test + script de remplissage »).
- **Avant de la commencer ici**, retirer la proposition avec `dismiss_task`.
- **Si elle a été faite là-bas**, vérifier seulement le critère de fin ci-dessous.

**Fichiers :** `scripts/start-emulator.sh`, `scripts/seed-emulator.sh`, `docs/dev/emulateur.md`

- [ ] **Étape 1 : installer le SDK.**
  - `brew install --cask android-commandlinetools`.
  - `sdkmanager` : `platform-tools`, `emulator`, `system-images;android-34;google_apis;arm64-v8a`.
  - **Les licences du SDK sont acceptées par l'utilisateur, jamais automatiquement.**
- [ ] **Étape 2 : créer l'AVD** `sauvegarde-test`, avec `disk.dataPartition.size=16G`.
- [ ] **Étape 3 : écrire les deux scripts.** `start-emulator.sh` attend `sys.boot_completed=1`. `seed-emulator.sh` :
  - refuse de tourner si le numéro de série ne commence pas par `emulator-` ;
  - doit être idempotent ;
  - crée exactement le jeu de fichiers décrit dans le brief de la session : photos datées, vidéo de 4,5 Go, noms avec `:`/emoji/points finaux, WhatsApp, Telegram, `.trashed-*`, `.pending-*`, `.thumbnails`, `Android/data/...`, `MonAppli/notes.txt`.
- [ ] **Étape 4 : vérifier.** `scripts/start-emulator.sh && scripts/seed-emulator.sh && scripts/seed-emulator.sh`. Attendu :
  - `adb devices` montre `emulator-5554	device` ;
  - le même nombre de fichiers après les deux remplissages ;
  - `adb shell stat -c %s /sdcard/Movies/grosse-video.mp4` affiche `4718592000`.
- [ ] **Étape 5 : commit.** `git commit -m "chore: émulateur de test et jeu de fichiers"`

---

### Task 3 : Protocole serveur adb (trames + serveur)

**Fichiers :** créer `src-tauri/src/adb/{mod.rs,types.rs,wire.rs,server.rs}`

**Interfaces produites :**

```rust
// adb/mod.rs
#[derive(Debug, thiserror::Error)]
pub enum AdbError { #[error("io: {0}")] Io(#[from] std::io::Error), #[error("fail: {0}")] Fail(String), #[error("protocol: {0}")] Protocol(String) }
impl AdbError { pub fn is_disconnect(&self) -> bool }
// vrai pour : Io de type UnexpectedEof, ConnectionReset, ConnectionAborted ou BrokenPipe ;
//             Fail contenant « not found », « offline » ou « closed »

// adb/types.rs  (serde Serialize, rename_all = "camelCase" ; DeviceState en kebab-case)
pub enum DeviceState { Device, Unauthorized, Offline, NoPermissions, Connecting, Other(String) }
pub struct DeviceEntry { pub serial: String, pub state: DeviceState }
pub enum EntryKind { File, Dir, Symlink, Other }
pub struct RemoteStat { pub kind: EntryKind, pub size: u64, pub mtime: i64 }
pub struct RemoteEntry { pub path: String, pub name: String, pub kind: EntryKind, pub size: u64, pub mtime: i64 }

// adb/wire.rs
pub fn encode_request(service: &str) -> Vec<u8>                 // "%04x" en minuscules + service
pub fn read_status<R: Read>(r: &mut R) -> Result<(), AdbError>   // OKAY | FAIL + chaîne hex
pub fn read_hex_string<R: Read>(r: &mut R) -> std::io::Result<String>
pub fn parse_device_list(s: &str) -> Vec<DeviceEntry>

// adb/server.rs
pub struct AdbServer { adb_path: PathBuf, addr: SocketAddr }      // addr = 127.0.0.1:5037
impl AdbServer {
  pub fn new(adb_path: PathBuf) -> Self;
  pub(crate) fn with_addr(adb_path: PathBuf, addr: SocketAddr) -> Self;   // tests
  pub fn ensure_started(&self) -> Result<(), AdbError>;  // `<adb> start-server` ; Windows : CREATE_NO_WINDOW (0x08000000)
  pub fn kill(&self);                                     // `<adb> kill-server`, erreurs ignorées
  pub fn devices(&self) -> Result<Vec<DeviceEntry>, AdbError>;                         // "host:devices"
  pub fn track_devices(&self, on_change: &mut dyn FnMut(Vec<DeviceEntry>) -> bool) -> Result<(), AdbError>; // "host:track-devices" ; false = arrêter ; Err(Io) si le serveur ferme
  pub fn transport(&self, serial: &str) -> Result<TcpStream, AdbError>;                // "host:transport:<serial>"
  pub fn features(&self, serial: &str) -> Result<Vec<String>, AdbError>;               // "host-serial:<serial>:features", séparées par ','
  pub fn shell_raw(&self, serial: &str, cmd: &str) -> Result<String, AdbError>;        // transport + "shell:<cmd>" + lecture jusqu'à EOF (from_utf8_lossy)
}
```

**Valeurs de `parse_device_list`** (une ligne `serial\tétat` par appareil) :

| Texte | `DeviceState` |
|---|---|
| `device` | `Device` |
| `unauthorized` | `Unauthorized` |
| `offline` | `Offline` |
| commence par `no permissions` | `NoPermissions` |
| `authorizing` ou `connecting` | `Connecting` |
| autre | `Other(texte)` |

- [ ] **Étape 1 : écrire les tests qui échouent.**

Dans `wire.rs` :

```rust
assert_eq!(encode_request("host:version"), b"000chost:version");
// read_status_okay
assert!(read_status(&mut &b"OKAY"[..]).is_ok());
// read_status_fail_carries_message
assert!(matches!(read_status(&mut &b"FAIL0010device not found"[..]), Err(AdbError::Fail(m)) if m == "device not found"));
// parse_device_list_maps_states
let l = parse_device_list("emulator-5554\tdevice\nABC\tunauthorized\nXYZ\tno permissions (udev); see [x]\nQQ\toffline\n");
assert_eq!(l.iter().map(|d| &d.state).collect::<Vec<_>>(), [&DeviceState::Device, &DeviceState::Unauthorized, &DeviceState::NoPermissions, &DeviceState::Offline]);
assert!(parse_device_list("").is_empty());
```

Dans `server.rs` : un faux serveur (`TcpListener` sur `127.0.0.1:0`, dans un thread) qui vérifie les octets reçus puis répond selon un script.
- `devices_sends_host_devices_and_parses` : il attend `b"000chost:devices"` et répond `b"OKAY0015emulator-5554\tdevice\n"`. Attendu : 1 appareil `Device`.
- `transport_fail_is_error` : il répond `FAIL0009not found`. Attendu : `Err(Fail)`, et `is_disconnect()` est vrai.
- `track_devices_delivers_each_update` : il répond `OKAY`, puis deux chaînes hex (un appareil, puis aucun), puis ferme. Attendu : le callback est appelé 2 fois, et le résultat est `Err(Io)`.

- [ ] **Étape 2 :** `cargo test --manifest-path src-tauri/Cargo.toml adb::`. Attendu : ÉCHEC (ne compile pas).
- [ ] **Étape 3 : implémenter** `types.rs`, `wire.rs` et `server.rs` selon les signatures ci-dessus.
- [ ] **Étape 4 : relancer les tests.** Attendu : RÉUSSITE.
- [ ] **Étape 5 : commit.** `git commit -m "feat(adb): client du protocole serveur adb"`

---

### Task 4 : Protocole `sync` (LIST/LIS2, STAT/STA2, RECV)

**Fichiers :** créer `src-tauri/src/adb/sync.rs`

**Interfaces :**
- Consomme : `AdbServer::transport`, `AdbError`, `RemoteEntry`, `RemoteStat`, `EntryKind`.
- Produit :

```rust
pub struct SyncClient<S: Read + Write> { stream: S, v2: bool }
impl<S: Read + Write> SyncClient<S> {
  pub fn new(stream: S, v2: bool) -> Self;                                // flux déjà passé en "sync:"
  pub fn stat(&mut self, path: &str) -> Result<Option<RemoteStat>, AdbError>;
  // v1 : mode == 0 → None ; v2 : error == 2 (ENOENT) → None, autre error ≠ 0 → Err(Protocol)
  pub fn list(&mut self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError>;
  // ni "." ni ".." ; path = dir sans '/' final + "/" + name
  pub fn recv(&mut self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError>;
  pub fn quit(self) -> Result<(), AdbError>;
}
pub fn open_sync(server: &AdbServer, serial: &str, v2: bool) -> Result<SyncClient<TcpStream>, AdbError>; // transport + "sync:" + read_status
```

**Format des trames**, d'après `file_sync_protocol.h` d'AOSP. Tout est en little-endian.
- **Requête :** identifiant de 4 octets, longueur `u32`, puis les octets du chemin. Pour quitter : `QUIT` + `0u32`.
- **`STAT` (v1)**, réponse de 16 octets : `"STAT"`, puis `mode` `u32`, `size` `u32`, `mtime` `u32`.
- **`STA2` (v2)**, réponse de 72 octets : `"STA2"`, puis :
  - `error u32`, `dev u64`, `ino u64` ;
  - `mode u32`, `nlink u32`, `uid u32`, `gid u32` ;
  - `size u64`, `atime i64`, `mtime i64`, `ctime i64`.
- **`LIST` (v1)** : une suite de `"DENT"` + `mode u32`, `size u32`, `mtime u32`, `namelen u32`, suivis du nom. La liste se termine par `"DONE"` + 16 octets.
- **`LIS2` (v2)** : une suite de `"DNT2"` + les champs de `STA2` après l'identifiant + `namelen u32`, suivis du nom. La liste se termine par `"DONE"` + 72 octets.
- **`RECV`** : une suite de `"DATA"` + `n u32` + `n` octets (`n` ≤ 65536). Fin normale : `"DONE"` + `0u32`. En cas d'erreur : `"FAIL"` + `len u32` + message.
- **Type d'entrée**, d'après `mode & 0o170000` :

| Valeur | `EntryKind` |
|---|---|
| `0o040000` | `Dir` |
| `0o100000` | `File` |
| `0o120000` | `Symlink` |
| autre | `Other` |

- [ ] **Étape 1 : écrire les tests qui échouent.**
  - **Outils de test :** un `FakeStream { input: Cursor<Vec<u8>>, output: Vec<u8> }` qui implémente `Read` et `Write`, et deux constructeurs de trames, `dent_v1` et `dnt2`.
  - `stat_v2_reports_64bit_size` : une réponse `STA2` avec `size = 4_718_592_000` et `mtime = 1_700_000_000` donne `Some(RemoteStat { kind: File, size: 4_718_592_000, mtime: 1_700_000_000 })`. La sortie doit être exactement `b"STA2"` + `13u32.to_le_bytes()` + `b"/sdcard/x.mp4"`.
  - `stat_v1_missing_file_is_none` (`mode = 0`) et `stat_v2_enoent_is_none` (`error = 2`).
  - `list_v2_parses_entries_and_skips_dots` : la liste contient `.`, `..`, `IMG_1.jpg` (fichier de 5 000 000 000 octets) et `Camera` (dossier). Attendu : 2 entrées, dont la première a pour chemin `/sdcard/DCIM/IMG_1.jpg` quand on liste `"/sdcard/DCIM/"`.
  - `list_v1_parses_entries`.
  - `recv_streams_chunks_and_reports_bytes` : `DATA 3 "abc"`, `DATA 2 "de"`, puis `DONE`. Attendu : le sink contient `b"abcde"`, `on_bytes` est appelé avec `[3, 2]`, et la fonction renvoie `Ok(5)`.
  - `recv_fail_returns_message` : `FAIL "No such file"` donne `Err(Fail("No such file"))`.
  - `recv_truncated_stream_is_disconnect` : une trame `DATA 10` suivie de seulement 4 octets, puis EOF. Attendu : `Err(e)` avec `e.is_disconnect()`.
  - Test d'intégration `#[ignore] live_emulator_lists_sdcard` : utilise les variables d'environnement `ADB_PATH` et `ADB_SERIAL`, et vérifie que `list("/sdcard/")` contient `DCIM`.
- [ ] **Étape 2 :** `cargo test adb::sync`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter `sync.rs`.**
- [ ] **Étape 4 : vérifier.**
  - `cargo test adb::sync` : RÉUSSITE.
  - Émulateur démarré : `ADB_PATH=… ADB_SERIAL=emulator-5554 cargo test -- --ignored live_` : RÉUSSITE.
- [ ] **Étape 5 : commit.** `git commit -m "feat(adb): protocole sync v1/v2 en lecture seule"`

---

### Task 5 : Trait `Device`, `AdbDevice`, téléphone en mémoire, infos de l'appareil

**Fichiers :** créer `src-tauri/src/adb/{device.rs,info.rs,mem.rs}`

**Interfaces produites :**

```rust
// adb/device.rs
pub enum ReadOnlyCmd { GetProp(PropKey), DfSdcard, LsStorage }
pub enum PropKey { Manufacturer, Model, AndroidVersion } // ro.product.manufacturer / ro.product.model / ro.build.version.release
impl ReadOnlyCmd { pub fn command_line(&self) -> String }  // "getprop ro.product.model" | "df -k /sdcard" | "ls /storage"
pub trait Device: Send + Sync {
  fn serial(&self) -> &str;
  fn list(&self, dir: &str) -> Result<Vec<RemoteEntry>, AdbError>;
  fn stat(&self, path: &str) -> Result<Option<RemoteStat>, AdbError>;
  fn pull(&self, path: &str, sink: &mut dyn Write, on_bytes: &mut dyn FnMut(u64)) -> Result<u64, AdbError>;
  fn shell(&self, cmd: ReadOnlyCmd) -> Result<String, AdbError>;
}
pub struct AdbDevice { server: Arc<AdbServer>, serial: String, v2: bool }
impl AdbDevice { pub fn connect(server: Arc<AdbServer>, serial: &str) -> Result<Self, AdbError> } // v2 = features ∋ "ls_v2" et "stat_v2" ; une session sync par appel

// adb/info.rs  (Serialize camelCase)
pub struct DeviceInfo { pub serial: String, pub manufacturer: String, pub model: String, pub android_version: String,
                        pub display_name: String, pub storage_total: u64, pub storage_free: u64, pub sd_cards: Vec<String> }
pub fn read_device_info(dev: &dyn Device) -> Result<DeviceInfo, AdbError>;
pub fn parse_df_k(out: &str) -> Option<(u64, u64)>;     // (total, libre) en octets : colonnes 1K-blocks et Available de la dernière ligne × 1024
pub fn parse_storage_ls(out: &str) -> Vec<String>;      // entrées au format ^[0-9A-F]{4}-[0-9A-F]{4}$
pub fn display_name(manufacturer: &str, model: &str) -> String;

// adb/mem.rs  (#[cfg(test)], utilisable par tous les tests de la crate)
pub struct MemDevice { /* … */ }
impl MemDevice {
  pub fn new(serial: &str) -> Self;
  pub fn with_file(self, path: &str, content: &[u8], mtime: i64) -> Self;     // crée les dossiers parents
  pub fn with_big_file(self, path: &str, size: u64, mtime: i64) -> Self;      // list/stat ok, pull → Err(Protocol)
  pub fn with_unreadable_dir(self, path: &str) -> Self;                       // list → Err(Fail("Permission denied"))
  pub fn fail_next_pull(&self, path: &str, after_bytes: u64);                 // écrit after_bytes puis Err(Io(UnexpectedEof)) une seule fois
  pub fn with_props(self, manufacturer: &str, model: &str, android: &str) -> Self;
}
```

- [ ] **Étape 1 : écrire les tests qui échouent** (`info.rs`, `mem.rs`) :

```rust
assert_eq!(parse_df_k("Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 115360768 60000000 55360768 53% /storage/emulated\n"),
           Some((115360768 * 1024, 55360768 * 1024)));
assert_eq!(parse_storage_ls("emulated\nself\n1A2B-3C4D\n"), vec!["1A2B-3C4D"]);
assert_eq!(display_name("Fairphone", "FP4"), "Fairphone FP4");
assert_eq!(display_name("samsung", "SM-G991B"), "Samsung SM-G991B");
assert_eq!(display_name("Xiaomi", "Xiaomi 13"), "Xiaomi 13");
// read_device_info_from_mem_device : MemDevice::with_props("Fairphone","FP4","13") → display_name "Fairphone FP4", android_version "13"
// mem_device_lists_and_pulls : with_file("/sdcard/DCIM/a.jpg", b"xyz", 5) → list("/sdcard/DCIM") a 1 entrée de taille 3 ; pull écrit b"xyz"
```

- [ ] **Étape 2 :** `cargo test adb::`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter** `device.rs`, `info.rs` et `mem.rs`. Dans `MemDevice`, `shell(DfSdcard)` renvoie une sortie `df` plausible.
- [ ] **Étape 4 : relancer les tests.** Attendu : RÉUSSITE.
- [ ] **Étape 5 : commit.** `git commit -m "feat(adb): trait Device, AdbDevice, MemDevice, infos appareil"`

---

### Task 6 : Outil de Google (téléchargement au premier lancement) + écran d'installation + erreurs

**Fichiers :**
- Créer : `src-tauri/src/{setup.rs,error.rs,commands.rs}`, `src/{api.ts,i18n/fr.ts}`, `src/screens/SetupScreen.tsx`
- Modifier : `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/App.tsx`, `src-tauri/capabilities/default.json`

**Interfaces produites :**

```rust
// error.rs — Serialize camelCase ; le frontend traduit `code` via fr.errors
pub struct AppError { pub code: &'static str, pub detail: String }
// codes : "terms-not-accepted" "network" "checksum" "extract" "adb-start" "device-gone" "read-failed"
//         "dest-unavailable" "dest-full" "too-big-for-fat" "too-big" "internal"
impl From<AdbError> for AppError   // disconnect → "device-gone", sinon "internal"

// setup.rs
pub struct PinnedTools { pub url: &'static str, pub sha256: &'static str, pub files: &'static [&'static str] }
pub fn pinned() -> PinnedTools;      // macOS : ["adb"] ; Windows : ["adb.exe","AdbWinApi.dll","AdbWinUsbApi.dll"]
pub fn adb_path(data_dir: &Path) -> PathBuf;         // data_dir/platform-tools/adb(.exe)
pub fn is_installed(data_dir: &Path) -> bool;        // tous les fichiers de pinned().files présents
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool;   // insensible à la casse
pub fn extract_tools(zip: &[u8], files: &[&str], data_dir: &Path) -> Result<(), AppError>;
// lit platform-tools/<f> pour chaque f, écrit dans data_dir/platform-tools.tmp, chmod 0o755 (unix), puis renomme en platform-tools
pub enum SetupPhase { Download, Verify, Extract }
pub struct SetupProgress { pub phase: SetupPhase, pub downloaded: u64, pub total: Option<u64> }
pub type Fetch<'a> = &'a dyn Fn(&str, &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>, AppError>;
pub fn install_with(fetch: Fetch, tools: &PinnedTools, data_dir: &Path, on: &mut dyn FnMut(SetupProgress)) -> Result<PathBuf, AppError>;
pub fn install(data_dir: &Path, on: &mut dyn FnMut(SetupProgress)) -> Result<PathBuf, AppError>; // fetch réel via ureq
```

**Commandes :**
- `setup_status() -> { installed: bool }`
- `install_tools(accept_terms: bool) -> Result<(), AppError>` : renvoie `terms-not-accepted` si la case n'est pas cochée. Tourne dans `spawn_blocking` et émet `"setup-progress"`.
- `platform() -> "macos" | "windows" | "linux"` (selon `cfg`).

**Épinglage de la version :**
1. Prendre la dernière version listée sur https://developer.android.com/tools/releases/platform-tools.
2. Télécharger une fois les zips macOS et Windows, en vérifiant leur nom exact sur `dl.google.com/android/repository/`.
3. Calculer leur empreinte avec `shasum -a 256` et la recopier dans `pinned()`.
4. Ne pas versionner les zips.

**Écran d'installation :**
- Le titre, l'explication, le lien vers les conditions (ouvert avec `openUrl` du plugin `opener`) et la case « J'accepte les conditions de Google ».
- Le bouton « Télécharger », actif seulement quand la case est cochée.
- Une barre de progression.
- En cas d'erreur, le message de `fr.errors[code]` et un bouton « Réessayer ».

- [ ] **Étape 1 : écrire les tests qui échouent** (`setup.rs`) :

```rust
assert!(verify_sha256(b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
assert!(verify_sha256(b"abc", "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"));
assert!(!verify_sha256(b"abd", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
// extract_tools_keeps_only_needed_files : zip en mémoire avec platform-tools/{adb,fastboot,AdbWinApi.dll}
//   → files=["adb"] : adb présent (mode & 0o777 == 0o755 sous unix), fastboot absent, pas de dossier .tmp restant
// install_rejects_bad_checksum : fetch factice qui renvoie un zip dont l'empreinte ne correspond pas
//   → Err(code "checksum"), is_installed(data_dir) == false
// install_succeeds_with_matching_checksum : même zip avec la bonne empreinte → Ok(adb_path), is_installed == true
```

- [ ] **Étape 2 :** `cargo test setup`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter** `error.rs`, `setup.rs`, les commandes, puis l'enregistrement dans `lib.rs` (plugins `dialog` et `opener` + commandes).
- [ ] **Étape 4 : écrire l'interface.**
  - `src/i18n/fr.ts` contient l'objet `fr` avec les sections `setup`, `guide`, `home`, `browse`, `transfer`, `done`, `notCovered`, `update` et `errors` (une entrée par code).
  - `SetupScreen.tsx`.
  - `App.tsx` affiche Setup tant que `installed` vaut faux.
- [ ] **Étape 5 : vérifier.**
  - `cargo test` : RÉUSSITE.
  - Manuel : `npm run tauri dev`. L'écran d'installation s'affiche, puis le téléchargement aboutit, puis `~/Library/Application Support/fr.sauvegardeandroid.app/platform-tools/adb version` affiche la version épinglée.
- [ ] **Étape 6 : commit.** `git commit -m "feat: téléchargement de l'outil adb de Google au premier lancement"`

---

### Task 7 : Suivi des appareils + guide d'activation + catégories et parcours + accueil

**Fichiers :**
- Créer : `src-tauri/src/watch.rs`, `src-tauri/src/catalog/{mod.rs,categories.rs,walker.rs}`, `src/state/connection.ts` (+ test), `src/screens/{GuideScreen,HomeScreen,NotCoveredScreen}.tsx`, `src/illustrations/*.tsx`
- Modifier : `lib.rs`, `commands.rs`, `api.ts`, `fr.ts`, `App.tsx`

**Interfaces produites :**

```rust
// watch.rs
pub struct DeviceSnapshot { pub serial: String, pub state: DeviceState, pub info: Option<DeviceInfo> } // camelCase
pub struct Presence { /* Mutex<HashMap<String, DeviceState>> + Condvar */ }
impl Presence {
  pub fn update(&self, entries: &[DeviceEntry]);              // notify_all
  pub fn is_ready(&self, serial: &str) -> bool;               // état == Device
  pub fn wait_ready(&self, serial: &str, cancel: &AtomicBool) -> bool; // attend par tranches de 500 ms ; false si cancel
}
pub fn spawn_watcher(app: AppHandle, server: Arc<AdbServer>, presence: Arc<Presence>);
// thread : ensure_started → track_devices ; à chaque mise à jour : presence.update, read_device_info pour un
// appareil nouvellement prêt (mis en cache par serial), emit("devices-changed", Vec<DeviceSnapshot>) ;
// en cas d'erreur : emit [] puis nouvel essai après 1 s. À la sortie de l'app (RunEvent::Exit) : server.kill().

// catalog/categories.rs   (serde rename_all = "kebab-case")
pub enum CategoryId { Photos, Documents, Downloads, Whatsapp, Music, SdCard, Other }
pub fn roots(id: CategoryId, sd_cards: &[String]) -> Vec<String>;
pub fn skip_prefixes(id: CategoryId, sd_cards: &[String]) -> Vec<String>;
pub fn is_excluded_name(name: &str, kind: &EntryKind) -> bool;  // Dir ".thumbnails" ; File ".trashed-*" / ".pending-*"

// catalog/walker.rs
pub fn walk(dev: &dyn Device, root: &str, skip: &[String], cancel: &AtomicBool,
            visit: &mut dyn FnMut(&RemoteEntry)) -> Result<(), AdbError>;
// parcours itératif ; racine absente (stat None) → Ok ; list() d'un dossier en Err non-déconnexion → ignoré ;
// déconnexion → remonte ; liens symboliques ignorés ; un préfixe p exclut le chemin x si x == p ou x commence par p + "/"
pub struct CategorySize { pub id: CategoryId, pub files: u64, pub bytes: u64, pub done: bool }
pub fn scan_categories(dev: &dyn Device, sd_cards: &[String], cancel: &AtomicBool,
                       on: &mut dyn FnMut(CategorySize)) -> Result<(), AdbError>;
// ordre : Photos, Whatsapp, Documents, Downloads, Music, SdCard (si au moins une carte), Other ;
// une mise à jour tous les 500 fichiers, puis une avec done = true
pub fn collect(dev: &dyn Device, ids: &[CategoryId], sd_cards: &[String], cancel: &AtomicBool) -> Result<Vec<RemoteEntry>, AdbError>;
```

**Racines des catégories** (copiées de la spec) :

| Catégorie | Racines |
|---|---|
| `Photos` | `/sdcard/DCIM`, `/sdcard/Pictures`, `/sdcard/Movies` |
| `Documents` | `/sdcard/Documents` |
| `Downloads` | `/sdcard/Download` |
| `Whatsapp` | `/sdcard/Android/media/com.whatsapp/WhatsApp/Media`, `/sdcard/WhatsApp/Media` |
| `Music` | `/sdcard/Music`, `/sdcard/Recordings` |
| `SdCard` | `/storage/<id>` pour chaque carte |
| `Other` | `/sdcard` |

**Préfixes ignorés (`skip_prefixes`) :**
- **Toutes les catégories :** `/sdcard/Android/data` et `/sdcard/Android/obb`.
- **`SdCard` :** `/storage/<id>/Android/data` et `/storage/<id>/Android/obb`.
- **`Other` :** en plus, les racines de toutes les autres catégories, sauf `SdCard`.

**Commandes :**
- `start_watch()` : idempotente. Elle est aussi appelée au démarrage si l'outil est déjà installé.
- `scan_categories(serial)` : annule l'analyse précédente et émet `"scan-progress"` (`CategorySize`).

**Interface (TypeScript) :**

```ts
export type ConnectionView =
  | { kind: "waiting"; showGuideHint: boolean; showDriverHelp: boolean }
  | { kind: "unauthorized" } | { kind: "offline" } | { kind: "no-permissions" } | { kind: "several" }
  | { kind: "ready"; device: DeviceSnapshot };
export function connectionView(devices: DeviceSnapshot[], waitingMs: number, os: "macos" | "windows" | "linux"): ConnectionView;
```

**Règles de `connectionView`, dans l'ordre :**
1. Plus d'un appareil `device` avec `info` → `several`.
2. Exactement un appareil `device` avec `info` → `ready`.
3. Un appareil `unauthorized` → `unauthorized`, puis de même pour `offline` et `no-permissions`.
4. Sinon → `waiting`, avec :
   - `showGuideHint = waitingMs >= 30000` ;
   - `showDriverHelp = os === "windows" && waitingMs >= 30000`.
   - Un appareil `connecting` ou un `device` sans `info` donne aussi `waiting`, sans aucune aide.

**Écrans :**
- **`GuideScreen`** :
  - 5 étapes illustrées, avec Précédent et Suivant. L'étape 2 contient un encadré pour les variantes Samsung et Xiaomi.
  - Dès l'étape 4, l'écran suit `connectionView` tout seul. Il affiche le texte adapté à `unauthorized`, `offline`, `several` ou `no-permissions` (aide pilote Windows), et passe à l'accueil sur `ready`.
- **`HomeScreen`** :
  - une carte du téléphone (`display_name`, espace utilisé) ;
  - les 7 catégories avec case à cocher (toutes cochées par défaut ; `SdCard` seulement si une carte est présente), leur taille et un indicateur tant que `done` est faux ;
  - une zone Destination (complétée en Task 8) ;
  - les boutons « Tout sauvegarder » et « Parcourir » ;
  - le lien « Ce que l'app ne copie pas ».
- **`NotCoveredScreen`** :
  - contacts : export `.vcf` depuis l'app Contacts vers « Téléchargements », puis relancer la sauvegarde ;
  - SMS : sauvegarde via le compte Google ou une app de sauvegarde ;
  - WhatsApp : Réglages WhatsApp → Discussions → Sauvegarde ;
  - données des applications.

- [ ] **Étape 1 : écrire les tests Rust qui échouent** (`catalog`) :

```rust
assert_eq!(roots(CategoryId::Photos, &[]), ["/sdcard/DCIM", "/sdcard/Pictures", "/sdcard/Movies"]);
assert_eq!(roots(CategoryId::SdCard, &["1A2B-3C4D".into()]), ["/storage/1A2B-3C4D"]);
assert!(is_excluded_name(".thumbnails", &EntryKind::Dir));
assert!(is_excluded_name(".trashed-1700000000-photo.jpg", &EntryKind::File));
assert!(is_excluded_name(".pending-1-x.jpg", &EntryKind::File));
assert!(!is_excluded_name("photo.jpg", &EntryKind::File));
// other_skips_category_roots_and_app_data : MemDevice avec /sdcard/DCIM/a.jpg, /sdcard/Android/data/com.x/f,
//   /sdcard/Android/media/com.whatsapp/WhatsApp/Media/x.jpg, /sdcard/Android/media/com.whatsapp/WhatsApp/Databases/msgstore.db.crypt14,
//   /sdcard/MonAppli/notes.txt → collect(&[Other]) == [Databases/msgstore.db.crypt14, MonAppli/notes.txt] (chemins complets)
// walker_skips_unreadable_dirs (Review Focus 5) : with_unreadable_dir("/sdcard/Secret") + /sdcard/Documents/a.pdf
//   → walk("/sdcard") Ok et visite seulement a.pdf
// walker_prefix_does_not_match_sibling : skip ["/sdcard/Download"] n'exclut pas /sdcard/Downloads2/x
// excluded_files_are_not_collected : .trashed-*, .pending-*, DCIM/.thumbnails/* absents de collect(&[Photos])
// scan_reports_sizes_per_category : 2 photos (3 + 5 octets) → dernière mise à jour Photos {files: 2, bytes: 8, done: true} ;
//   Whatsapp absent → {files: 0, bytes: 0, done: true}
// disconnect_during_walk_is_returned : un list() qui renvoie Err(Io(UnexpectedEof)) → walk renvoie Err avec is_disconnect()
```

- [ ] **Étape 2 : écrire les tests TS qui échouent** (`connection.test.ts`). Un cas par règle ci-dessus :
  - liste vide à 0 ms et à 30000 ms, sous macOS et sous Windows ;
  - un appareil `unauthorized` ;
  - un appareil prêt ;
  - deux appareils prêts ;
  - un `device` sans `info`.
- [ ] **Étape 3 :** `cargo test catalog` et `npm test`. Attendu : ÉCHEC.
- [ ] **Étape 4 : implémenter** `categories.rs`, `walker.rs`, `watch.rs`, les commandes, `connection.ts`, puis les écrans et les illustrations SVG.
- [ ] **Étape 5 : vérifier.**
  - `cargo test` et `npm test` : RÉUSSITE.
  - Manuel avec l'émulateur éteint : l'app affiche « Branche le câble », puis l'aide du guide après 30 s.
  - Au démarrage de l'émulateur : passage automatique à l'accueil, et les tailles des catégories se remplissent.
- [ ] **Étape 6 : commit.** `git commit -m "feat: suivi des appareils, guide, catégories et accueil"`

---

### Task 8 : Noms locaux, registre des téléphones, planification et contrôles avant copie

**Fichiers :**
- Créer : `src-tauri/src/backup/{mod.rs,names.rs,registry.rs,plan.rs,checks.rs}`, `src/screens/PhoneNameDialog.tsx`
- Modifier : `commands.rs`, `api.ts`, `fr.ts`, `HomeScreen.tsx`

**Interfaces produites :**

```rust
// backup/names.rs
pub fn sanitize_component(name: &str) -> String;
// < > : " / \ | ? * et caractères < 0x20 → '_' ; retire espaces et points finaux ;
// CON PRN AUX NUL COM1-9 LPT1-9 (insensible à la casse, avec ou sans extension) → préfixe '_' ;
// vide → "_" ; au plus 255 octets (via truncate_keep_ext)
pub fn truncate_keep_ext(name: &str, max_bytes: usize) -> String;  // tronque le radical sur une frontière UTF-8
pub fn local_relative(remote: &str, sd_cards: &[String]) -> Option<PathBuf>;
// "/sdcard/…" → "…" ; "/storage/<id>/…" → "Carte SD/…" (une carte) ou "Carte SD <id>/…" (plusieurs) ; sinon None ;
// chaque composant passe par sanitize_component
pub fn versioned_name(file_name: &str, date: NaiveDate, n: u32) -> String;
// n = 1 : "IMG_1 (version du 2026-12-07).jpg" ; n ≥ 2 : "IMG_1 (version du 2026-12-07, 2).jpg" ;
// sans extension (ou nom commençant par '.') : suffixe en fin de nom ; ≤ 255 octets
pub fn numbered_name(file_name: &str, n: u32) -> String;     // "a_b (2).txt" ; ≤ 255 octets
pub fn is_version_of(candidate: &str, file_name: &str) -> bool;

// backup/registry.rs
pub const REGISTRY_FILE: &str = ".sauvegarde-android.json";
pub struct PhoneRegistry { pub version: u32 /* = 1 */, pub phones: BTreeMap<String /*serial*/, String /*dossier*/> }
pub fn load(dest: &Path) -> PhoneRegistry;  // absent → vide ; JSON invalide → renommé en ".sauvegarde-android.json.bak", puis vide
pub fn folder_for(reg: &PhoneRegistry, serial: &str) -> Option<String>;
pub fn assign(reg: &mut PhoneRegistry, serial: &str, wanted: &str) -> String;
// serial déjà connu → son dossier ; sinon sanitize(wanted) (vide → "Téléphone") ; s'il est pris → "X (2)", "X (3)"…
pub fn save(dest: &Path, reg: &PhoneRegistry) -> std::io::Result<()>;  // écrit .tmp puis renomme

// backup/plan.rs
pub struct CopyJob { pub remote: String, pub local: PathBuf, pub size: u64, pub mtime: i64 }
pub struct Rejected { pub remote: String, pub reason: &'static str }  // "too-big-for-fat"
pub struct CopyPlan { pub serial: String, pub phone_root: PathBuf, pub jobs: Vec<CopyJob>, pub rejected: Vec<Rejected>,
                      pub skipped_files: u64, pub skipped_bytes: u64, pub total_bytes: u64 }
pub trait LocalFs { fn file_size(&self, p: &Path) -> Option<u64>; fn list_names(&self, dir: &Path) -> Vec<String>; }
pub struct RealFs;  impl LocalFs for RealFs { … }
pub fn plan_copy(serial: &str, files: &[RemoteEntry], phone_root: &Path, sd_cards: &[String],
                 fs: &dyn LocalFs, today: NaiveDate) -> CopyPlan;

// backup/checks.rs
pub enum FsKind { Fat, ExFat, Ntfs, Apfs, HfsPlus, Other(String) }   // Serialize kebab-case
pub fn fs_kind(path: &Path) -> FsKind;
// macOS : libc::statfs f_fstypename ("msdos" → Fat, "exfat", "apfs", "hfs", "ntfs") ;
// Windows : GetVolumeInformationW sur la racine ("FAT32"/"FAT" → Fat, "exFAT", "NTFS")
pub fn free_space(path: &Path) -> std::io::Result<u64>;                  // fs4::available_space
pub struct Preflight { pub needed: u64, pub available: u64, pub enough_space: bool, pub too_big_for_fat: Vec<String> }
pub fn preflight(plan: &CopyPlan, available: u64, kind: &FsKind) -> Preflight;
// enough_space = needed + 100 Mio <= available ; FAT : size > 4_294_967_295
pub fn apply_fat_limit(plan: &mut CopyPlan, kind: &FsKind);  // déplace les jobs trop gros vers rejected et met total_bytes à jour
```

**Algorithme de `plan_copy`** (choix arrêtés) :
1. Trier `files` par `remote` (ordre des octets), pour que le résultat soit stable d'une sauvegarde à l'autre.
2. Pour chaque fichier :
   1. `rel = local_relative(...)`. Si c'est `None`, ignorer le fichier.
   2. **Clé de collision** = le chemin relatif en minuscules. Si la clé est déjà réservée dans ce plan, passer à `numbered_name(name, 2, 3…)` jusqu'à trouver une clé libre. Réserver la clé, même si le fichier finit par être sauté.
   3. Regarder `fs.file_size(phone_root/rel)` :
      - `None` : créer un job ;
      - même taille : sauter le fichier ;
      - taille différente : si un frère `n` vérifiant `is_version_of(n, base)` a la même taille, sauter ; sinon créer un job vers `versioned_name(base, today, k)`, avec le plus petit `k` dont le chemin n'existe pas et n'est pas réservé.

**Commandes :**
- `destination_info(dest, serial) -> { free: u64, fsKind: FsKind, phoneFolder: Option<String> }`
- `set_phone_name(dest, serial, name) -> String` : appelle `assign` puis `save`.
- `prepare_backup(serial, dest, selection) -> PreparedBackup { toCopyFiles, toCopyBytes, skippedFiles, skippedBytes, rejected, preflight }` :
  - `selection` vaut `#[serde(tag = "kind")] Categories { ids }` ou `Paths { paths }`. Pour `Paths`, un fichier est pris tel quel et un dossier est parcouru avec `walk`, sans `Android/data` ni `Android/obb`.
  - La commande appelle ensuite `plan_copy`, `apply_fat_limit` et `preflight`.
  - Le plan est gardé dans l'état de l'app, `Mutex<Option<CopyPlan>>`.

**Interface :**
- Choix de la destination avec `open({ directory: true })` du plugin `dialog`, mémorisée dans `localStorage.lastDestination`.
- Affichage de l'espace libre ✓/✗.
- Si `phoneFolder` est vide, `PhoneNameDialog` demande « C'est le téléphone de qui ? », prérempli avec `display_name`.
- Après `prepare_backup`, un récapitulatif :
  - « X fichiers à copier (Y Go), Z déjà présents » ;
  - un blocage si l'espace manque ;
  - un avertissement FAT32 qui liste les fichiers ignorés.

- [ ] **Étape 1 : écrire les tests qui échouent.**

```rust
// names
assert_eq!(sanitize_component("a:b?c*.jpg"), "a_b_c_.jpg");
assert_eq!(sanitize_component("notes. "), "notes");
assert_eq!(sanitize_component("CON"), "_CON");
assert_eq!(sanitize_component("con.txt"), "_con.txt");
assert_eq!(sanitize_component("😀 été.jpg"), "😀 été.jpg");
// long_names_are_truncated_on_char_boundary (Review Focus 3)
let long = format!("{}.jpg", "é".repeat(200));             // 404 octets
let s = sanitize_component(&long); assert!(s.len() <= 255 && s.ends_with(".jpg"));
let v = versioned_name(&format!("{}.jpg", "a".repeat(250)), d(2026,12,7), 1); assert!(v.len() <= 255 && v.ends_with(").jpg"));
assert_eq!(local_relative("/sdcard/DCIM/Camera/a.jpg", &[]), Some("DCIM/Camera/a.jpg".into()));
assert_eq!(local_relative("/storage/1A2B-3C4D/DCIM/b.jpg", &["1A2B-3C4D".into()]), Some("Carte SD/DCIM/b.jpg".into()));
assert_eq!(local_relative("/storage/1A2B-3C4D/x", &["1A2B-3C4D".into(), "9F9F-0000".into()]), Some("Carte SD 1A2B-3C4D/x".into()));
assert_eq!(local_relative("/data/x", &[]), None);
assert_eq!(versioned_name("IMG_1.jpg", d(2026,12,7), 1), "IMG_1 (version du 2026-12-07).jpg");
assert_eq!(versioned_name("IMG_1.jpg", d(2026,12,7), 2), "IMG_1 (version du 2026-12-07, 2).jpg");
assert_eq!(versioned_name("notes", d(2026,12,7), 1), "notes (version du 2026-12-07)");
// registry
// assign_gives_unique_folders : s1 → "Fairphone FP4" ; s2 → "Fairphone FP4 (2)" ; s1 de nouveau avec "Autre" → "Fairphone FP4"
// registry_roundtrip_and_corrupt_file : save puis load identiques ; contenu "{oops" → load vide et .bak créé
// plan (MemFs)
// new_file_is_planned ; same_size_is_skipped (skipped_files == 1, jobs vide)
// different_size_keeps_old_and_writes_version → job.local se termine par "IMG_1 (version du 2026-12-07).jpg"
// existing_version_same_size_is_skipped (Review Focus 2) : IMG_1.jpg (taille 10) et "IMG_1 (version du 2026-11-01).jpg" (taille 12)
//   déjà en local, téléphone à 12 → sauté, aucun job
// collision_keeps_both (Review Focus 1) : "/sdcard/Download/a:b.txt" + "/sdcard/Download/a_b.txt"
//   → locaux "Download/a_b.txt" et "Download/a_b (2).txt" ; "/sdcard/DCIM/IMG.jpg" + "/sdcard/DCIM/img.jpg"
//   → "DCIM/IMG.jpg" et "DCIM/img (2).jpg" ; deuxième plan sur le résultat (MemFs rempli) → 0 job
// plan_totals : total_bytes == somme des tailles des jobs
// checks
// preflight_flags_space_and_fat : un job de 5_000_000_000 et Fat → too_big_for_fat == [ce remote] ;
//   available = needed + 50 Mio → enough_space == false ; apply_fat_limit le déplace dans rejected
// #[cfg(target_os = "macos")] fs_kind_of_temp_dir_is_apfs
```

- [ ] **Étape 2 :** `cargo test backup`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter** `names.rs`, `registry.rs`, `plan.rs` et `checks.rs`, puis les commandes et l'interface.
- [ ] **Étape 4 : vérifier.**
  - `cargo test` : RÉUSSITE.
  - Manuel : `hdiutil create -size 200m -fs MS-DOS -volname FATTEST "$TMPDIR/fat.dmg" && hdiutil attach "$TMPDIR/fat.dmg"`. Choisir `/Volumes/FATTEST` comme destination : l'avertissement FAT32 cite `Movies/grosse-video.mp4`.
- [ ] **Étape 5 : commit.** `git commit -m "feat(backup): noms, registre, planification et contrôles"`

---

### Task 9 : Moteur de copie + écrans Transfert et Terminé

**Fichiers :**
- Créer : `src-tauri/src/backup/engine.rs`, `src/screens/{TransferScreen,DoneScreen}.tsx`, `src/illustrations/DisableDebugging.tsx`
- Modifier : `commands.rs`, `watch.rs` (`impl Reconnect for Presence`), `api.ts`, `fr.ts`

**Interfaces produites :**

```rust
pub struct CopyControl { pub cancel: AtomicBool }
pub trait Reconnect: Send + Sync { fn wait_ready(&self, serial: &str, cancel: &AtomicBool) -> bool; }
pub struct Progress { pub bytes_done: u64, pub bytes_total: u64, pub files_done: u64, pub files_total: u64,
                      pub current_file: String, pub bytes_per_sec: u64, pub eta_secs: Option<u64> }   // camelCase
pub enum EngineEvent { Progress(Progress), Paused, Resumed }   // serde tag = "type"
pub struct FailedFile { pub remote: String, pub reason: &'static str }
pub struct CopyReport { pub copied_files: u64, pub copied_bytes: u64, pub already_present: u64,
                        pub failed: Vec<FailedFile>, pub cancelled: bool, pub stopped: Option<&'static str>,
                        pub phone_root: PathBuf }
pub fn run_copy(dev: &dyn Device, plan: &CopyPlan, ctl: &CopyControl, reconnect: &dyn Reconnect,
                emit: &mut dyn FnMut(EngineEvent)) -> CopyReport;
```

**Comportement attendu :**
- **Copie d'un fichier :**
  1. `create_dir_all(parent)` ;
  2. ouvrir `<local>.part` en le tronquant ;
  3. `pull`, en tenant la progression à jour ;
  4. `sync_all`, puis renommage vers `<local>` ;
  5. `filetime::set_file_mtime(local, FileTime::from_unix_time(mtime, 0))`.
- **Déconnexion du téléphone** pendant `pull` (`is_disconnect`) :
  1. supprimer le `.part` ;
  2. émettre `Paused` ;
  3. attendre `reconnect.wait_ready`. Si l'attente renvoie `false`, la copie est annulée ;
  4. sinon émettre `Resumed` et reprendre le même fichier.
  - Au bout de 3 tentatives, le fichier passe en échec avec le motif `"device-gone"`.
- **Autre erreur de lecture** sur le téléphone : supprimer le `.part`, ajouter un échec `"read-failed"` et passer au fichier suivant.
- **Erreur d'écriture locale** (création, ouverture, écriture, renommage) : **arrêt de toute la copie**.
  - `stopped` vaut `"dest-full"` si `ErrorKind::StorageFull` ou si le code OS est 28 (macOS) ou 112 (Windows), et `"dest-unavailable"` sinon.
  - Le `.part` est supprimé si possible.
- **Annulation :** vérifiée entre deux blocs. Le `.part` est supprimé et `cancelled` passe à `true`.
- **Progression :**
  - le débit est une moyenne glissante sur 3 s, et `eta = restant / débit` ;
  - au plus un `Progress` toutes les 250 ms, plus un dernier avec `bytes_done == bytes_total`.
- **Hors du moteur** (dans la commande) : `keepawake::Builder::default().idle(true).reason("Sauvegarde en cours").app_name("Sauvegarde Android")` reste actif pendant toute la copie.
- **Fichiers rejetés** (`plan.rejected`) : ajoutés à `failed` avec leur motif.

**Commandes :**
- `start_backup()` : prend le plan préparé et lance un thread qui émet `"copy-event"` (`EngineEvent`), puis `"copy-finished"` (`CopyReport`).
- `cancel_backup()`.
- `retry_failed(serial, dest)` : refait `prepare_backup` sur `Paths` avec les `remote` en échec du dernier `CopyReport` gardé dans l'état, et renvoie un `PreparedBackup`.

**Interface :**
- **`TransferScreen`** :
  - barre de progression, fichier en cours, « x Go sur y Go », débit, temps restant ;
  - bandeau en pause : « Le téléphone a été débranché. Rebranche-le : la copie reprendra toute seule. » ;
  - bouton Annuler, avec confirmation.
- **`DoneScreen`** :
  - résumé : copiés, déjà présents, échecs (liste repliable) ;
  - message lié à `stopped`, s'il est défini ;
  - « Réessayer les échecs » ;
  - « Ouvrir le dossier » (`openPath(phone_root)` du plugin `opener`) ;
  - rappel illustré pour désactiver le débogage USB.

- [ ] **Étape 1 : écrire les tests qui échouent** (`MemDevice` + `tempfile`) :
  - `copies_file_with_part_then_rename_and_mtime` : contenu identique, mtime égale à `1_600_000_000`, aucun fichier `*.part` dans l'arborescence.
  - `disconnect_mid_file_pauses_then_resumes` : `fail_next_pull(path, 3)` et un `FakeReconnect` qui renvoie `true`. Attendu : les événements contiennent `Paused` puis `Resumed`, le contenu est complet, `copied_files == 1` et aucun `.part` ne reste.
  - `cancel_while_waiting_reconnect_stops` : le `FakeReconnect` renvoie `false`. Attendu : `cancelled == true`, ni fichier final ni `.part`.
  - `read_failure_is_recorded_and_copy_continues` : un pull renvoie `Err(Fail)` et l'autre réussit. Attendu : `failed[0].reason == "read-failed"` et `copied_files == 1`.
  - `destination_write_error_stops_whole_copy` (Review Focus 4) : `phone_root = tmp/"bloque"`, où `bloque` est un fichier ordinaire, avec 3 jobs. Attendu : `stopped == Some("dest-unavailable")`, `copied_files == 0`, `failed.is_empty()`.
  - `rejected_files_are_reported` : un job dans `plan.rejected` se retrouve dans `failed` avec le motif `"too-big-for-fat"`.
  - `progress_reaches_total` : le dernier `Progress` a `bytes_done == bytes_total == plan.total_bytes`.
- [ ] **Étape 2 :** `cargo test backup::engine`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter** `engine.rs`, `impl Reconnect for Presence`, les commandes et les deux écrans.
- [ ] **Étape 4 : vérifier.**
  - `cargo test` : RÉUSSITE.
  - Manuel avec l'émulateur : « Tout sauvegarder » vers un dossier de `$TMPDIR` va jusqu'à l'écran Terminé.
- [ ] **Étape 5 : commit.** `git commit -m "feat(backup): moteur de copie, transfert et écran de fin"`

---

### Task 10 : Parcourir + aperçus

**Fichiers :**
- Créer : `src-tauri/src/thumbs.rs`, `src/screens/BrowseScreen.tsx`
- Modifier : `commands.rs`, `api.ts`, `fr.ts`

**Interfaces produites :**

```rust
pub fn is_previewable(name: &str) -> bool;                       // .jpg .jpeg .png .webp .gif, insensible à la casse
pub fn cache_key(path: &str, size: u64, mtime: i64) -> String;   // sha256 hex de "{path}\0{size}\0{mtime}"
pub const MAX_PREVIEW_BYTES: u64 = 30 * 1024 * 1024;
pub fn thumbnail(dev: &dyn Device, entry: &RemoteEntry, cache_dir: &Path) -> Result<Vec<u8>, AppError>;
// cache_dir/<key>.jpg présent → le lire ; sinon taille > MAX → Err("too-big") ; pull en mémoire,
// image::load_from_memory, .thumbnail(256, 256), JPEG qualité 80, écriture dans le cache
```

**Commandes :**
- `list_dir(serial, path) -> Vec<RemoteEntry>` :
  - les dossiers d'abord, puis les fichiers, chaque groupe trié sans tenir compte de la casse ;
  - les noms commençant par `.` et les noms exclus sont retirés.
- `get_thumbnail(serial, entry) -> String` :
  - renvoie `data:image/jpeg;base64,…` ;
  - au plus 2 aperçus calculés en même temps (sémaphore) ;
  - le cache est dans `app_cache_dir()/thumbs`.

**Écran `BrowseScreen` :**
- Les racines « Mémoire du téléphone » (`/sdcard`) et « Carte SD » (une par carte).
- Un fil d'Ariane et une grille.
- Les aperçus ne sont chargés que pour les éléments visibles (`IntersectionObserver`). Les vidéos et les autres fichiers ont une icône.
- Des cases à cocher pour la sélection, et un pied de page « N éléments — Copier la sélection ».
- Ce pied de page lance `prepare_backup({ kind: "Paths" })`, puis le même parcours que l'accueil : destination, nom du téléphone, récapitulatif, transfert.

- [ ] **Étape 1 : écrire les tests qui échouent.**
  - `is_previewable_by_extension` : `a.JPG` → vrai ; `b.heic` et `c.mp4` → faux.
  - `cache_key_changes_with_mtime`.
  - `thumbnail_is_cached_and_small` : un PNG de 600×400 généré avec `image`. Attendu : le JPEG décodé fait au plus 256 px de côté. Un deuxième appel avec un `MemDevice` dont le pull échoue renvoie quand même les octets, car ils viennent du cache.
  - `too_big_image_is_refused` : `with_big_file` de 40 Mio. Attendu : `Err` avec le code `"too-big"`.
- [ ] **Étape 2 :** `cargo test thumbs`. Attendu : ÉCHEC.
- [ ] **Étape 3 : implémenter** `thumbs.rs`, les commandes et l'écran.
- [ ] **Étape 4 : vérifier.**
  - `cargo test` : RÉUSSITE.
  - Manuel avec l'émulateur : les aperçus de `DCIM/Camera` s'affichent, puis copier 3 fichiers sélectionnés.
- [ ] **Étape 5 : commit.** `git commit -m "feat: explorateur avec aperçus et copie de la sélection"`

---

### Task 11 : Mises à jour automatiques, CI, README

**Fichiers :**
- Créer : `src/screens/UpdateBanner.tsx`, `.github/workflows/{ci.yml,release.yml}`, `README.md`, `docs/images/` (captures)
- Modifier : `src-tauri/Cargo.toml` (plugins `updater` et `process`), `tauri.conf.json`, `capabilities/default.json`, `.gitignore` (`*.key`)

**Configuration de `tauri.conf.json` :**
- `bundle.createUpdaterArtifacts: true` ;
- `bundle.targets: ["app", "dmg", "nsis"]` ;
- `bundle.macOS.signingIdentity: "-"` ;
- `plugins.updater.pubkey: <clé publique>` ;
- `plugins.updater.endpoints: ["https://github.com/<propriétaire>/<dépôt>/releases/latest/download/latest.json"]`.

**Bandeau de mise à jour (`UpdateBanner`) :**
- au démarrage, sauf pendant un transfert, il appelle `check()` du plugin `updater` ;
- s'il y a une mise à jour, il affiche « Une nouvelle version est disponible — Mettre à jour » ;
- au clic : `downloadAndInstall()`, puis `relaunch()` du plugin `process`.

**Workflows :**
- **`ci.yml`** : à chaque push et pull request, sur `macos-latest` et `windows-latest` :
  - Node 22, puis `npm ci` et `npm test` ;
  - `cargo test --manifest-path src-tauri/Cargo.toml` ;
  - `cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings`.
- **`release.yml`** : sur les tags `v*`, avec `tauri-apps/tauri-action@v0` :
  - sur macOS : `rustup target add aarch64-apple-darwin x86_64-apple-darwin` et `args: --target universal-apple-darwin` ;
  - sur Windows : la configuration par défaut ;
  - `releaseDraft: true`, `includeUpdaterJson: true` ;
  - les secrets `TAURI_SIGNING_PRIVATE_KEY` et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

**README (en français) :**
- ce que fait l'app ;
- le téléchargement depuis les Releases ;
- le premier lancement :
  - macOS : Réglages → Confidentialité et sécurité → « Ouvrir quand même », avec captures ;
  - Windows : « Informations complémentaires → Exécuter quand même » ;
- ce qui n'est pas copié ;
- une section développement : `npm install`, `npm run tauri dev`, tests, émulateur.

- [ ] **Étape 1 : générer la clé de signature des mises à jour.**
  - `npm run tauri signer generate -- -w ~/.tauri/sauvegarde-android.key`. Si un mot de passe est demandé, c'est l'utilisateur qui le choisit.
  - Copier la clé publique dans `tauri.conf.json`. La clé privée ne quitte jamais `~/.tauri/`.
- [ ] **Étape 2 : demander à l'utilisateur** le propriétaire et le nom du dépôt GitHub, pour l'`endpoint`. Sans réponse, laisser la mise à jour désactivée (`check()` n'est pas appelé si l'endpoint contient `<propriétaire>`).
- [ ] **Étape 3 : implémenter** `UpdateBanner`, les workflows et le README.
- [ ] **Étape 4 : vérifier.**
  - `npm run tauri build -- --target universal-apple-darwin` doit produire le `.dmg`, le `.app.tar.gz` et son `.sig` (avec `TAURI_SIGNING_PRIVATE_KEY` défini localement).
  - `actionlint .github/workflows/*.yml` ne doit signaler aucune erreur (installer `actionlint` avec brew s'il manque).
- [ ] **Étape 5 : commit.** `git commit -m "chore: mises à jour automatiques, CI et README"`
- [ ] **Étape 6 : avant toute création de dépôt, tout push ou tout ajout de secret, demander l'accord explicite de l'utilisateur.** La demande doit préciser le nom du dépôt, sa visibilité publique et les secrets ajoutés.

---

### Task 12 : Vérification de bout en bout (émulateur, Mac)

- [ ] **Étape 1 : préparer.** `scripts/start-emulator.sh && scripts/seed-emulator.sh`, puis `npm run tauri dev`.
- [ ] **Étape 2 : connexion.**
  - Émulateur arrêté (`adb emu kill`) : l'écran « Branche le câble » s'affiche.
  - Redémarrage de l'émulateur : passage automatique à l'accueil.
- [ ] **Étape 3 : sauvegarde complète.**
  - « Tout sauvegarder » vers `$TMPDIR/sauvegarde-test`. Le nom du téléphone est demandé une seule fois.
  - Le nombre de fichiers locaux, hors `.sauvegarde-android.json`, doit correspondre au compte sur le téléphone, hors exclusions :

```bash
adb shell 'find /sdcard/ -type f ! -path "*/Android/data/*" ! -path "*/Android/obb/*" ! -path "*/.thumbnails/*" ! -name ".trashed-*" ! -name ".pending-*" | wc -l'
```

  - Il ne reste aucun `.part`. Les dates sont celles du téléphone (`stat -f %m`). Les noms sont nettoyés (`:` devient `_`).
- [ ] **Étape 4 : coupure.** `adb emu kill` pendant la copie de `grosse-video.mp4` : bandeau de pause. Après le redémarrage de l'émulateur, la copie reprend et se termine sans doublon ni `.part`.
- [ ] **Étape 5 : relance.**
  - Relancer la même sauvegarde : 0 octet à copier.
  - Modifier un fichier sur l'émulateur (`adb shell 'echo x >> /sdcard/Documents/notes.txt'`), puis relancer : `notes (version du AAAA-MM-JJ).txt` apparaît et l'original est intact.
- [ ] **Étape 6 : disque FAT32.** Destination sur l'image FAT32 : avertissement et rejet de la vidéo de 4,5 Go.
- [ ] **Étape 7 : parcourir.** Aperçus affichés et copie de 3 fichiers sélectionnés.
- [ ] **Étape 8 : relecture.** Revue finale de toute la branche par un relecteur neuf, puis correction des problèmes confirmés.
