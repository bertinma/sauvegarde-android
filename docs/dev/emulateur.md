# Émulateur Android de test

Pour développer et tester « Sauvegarde Android » sans vrai téléphone, on utilise
un émulateur Android 14 (arm64, Google APIs, sans Play Store, donc `adb root`
possible) nommé **`sauvegarde-test`**, rempli de faux fichiers.

- SDK : `~/Library/Android/sdk` (`platform-tools`, `emulator`,
  `system-images;android-34;google_apis;arm64-v8a`)
- Appareil virtuel : `~/.android/avd/sauvegarde-test.avd` (Pixel 6, 2 Go de
  RAM, partition de données de 16 Go)
- Scripts : `scripts/start-emulator.sh`, `scripts/seed-emulator.sh`

Les scripts utilisent l'adb du SDK (`$ANDROID_HOME/platform-tools/adb`,
`ANDROID_HOME` vaut `~/Library/Android/sdk` par défaut), pas celui embarqué
dans l'app.

## Démarrer

```bash
scripts/start-emulator.sh                 # avec fenêtre
scripts/start-emulator.sh --sans-fenetre  # sans fenêtre (tests, CI)
```

Le script démarre l'émulateur à froid, attend `sys.boot_completed = 1`
(environ 30 s sur ce Mac), puis affiche le numéro de série, en général
`emulator-5554`. C'est la seule ligne écrite sur la sortie standard :

```bash
SERIAL=$(scripts/start-emulator.sh --sans-fenetre)
~/Library/Android/sdk/platform-tools/adb devices   # emulator-5554  device
```

S'il tourne déjà, le script se contente d'afficher son numéro de série. Le
journal de l'émulateur est dans `$TMPDIR/emulator-sauvegarde-test.log`.

Arrêter : `scripts/start-emulator.sh --arreter`.

## Remplir

```bash
scripts/seed-emulator.sh
```

- Ne vise **que** l'émulateur : refuse tout numéro de série qui ne commence pas
  par `emulator-` (même via `ANDROID_SERIAL`) et vérifie
  `ro.kernel.qemu`/`ro.boot.qemu`. Avec plusieurs émulateurs, préciser
  `-s emulator-5556`.
- Idempotent : on peut le relancer, il réécrit les mêmes fichiers avec les mêmes
  dates. Deux passages donnent les mêmes chemins, tailles et dates.
- Génère les fichiers sur le Mac (Python, bibliothèque standard, et `sips` pour
  les JPEG), les envoie dans `/data/local/tmp`, puis un petit script sur
  l'émulateur les copie à leur place et fixe leur date.
- Affiche à la fin le nombre de fichiers, la taille totale et la répartition
  par dossier.

Résultat attendu, sur un émulateur neuf :

```
Fichiers écrits par ce script : 75
Fichiers dans /sdcard (find /sdcard/ -type f | wc -l) : 82
Taille totale des fichiers : 4.40 Go (4719783656 octets)
Place réellement occupée (du -sh /sdcard/) : 2.0M
Fichier de plus de 4 Go : -rw-rw---- 1 u0_a184 media_rw 4718592000 2024-08-15 16:00 /sdcard/Movies/grosse-video.mp4
```

Les 7 fichiers en plus sont créés par Android lui-même :
`{Music,Pictures,Movies}/.thumbnails/{.database_uuid,.nomedia}` (à exclure eux
aussi, comme tout dossier `.thumbnails`) et un cache YouTube dans
`Android/data/com.google.android.youtube/`. Un `Android/obb/.nomedia` va et
vient : le total peut varier d'une unité.

### Ce qui est créé dans `/sdcard`

| Où | Quoi | Ce que l'app doit en faire |
|---|---|---|
| `DCIM/Camera/` | 30 photos (26 JPEG, 4 PNG), datées de 2018 à 2026 (date dans le nom = date du fichier, heure locale) | Photos et vidéos, dates conservées |
| `Pictures/Screenshots/`, `Pictures/` | 3 captures PNG, 1 photo avec emoji | Photos et vidéos |
| `Movies/VID_20240715_180000.mp4` | petite vidéo factice | Photos et vidéos |
| `Movies/grosse-video.mp4` | **4 718 592 000 octets (4500 Mio) > 4 Gio**, créée sur place avec `truncate` | Avertissement FAT32 |
| `Documents/` | `facture-2025.pdf`, `notes.txt` et les noms gênants ci-dessous | Documents |
| `Download/` | `contacts.vcf`, `billet-train.pdf`, `photos-anniversaire.zip`, un PDF au nom accentué | Téléchargements |
| `Music/`, `Recordings/` | 2 MP3 factices, 1 M4A factice | Musique et enregistrements |
| `Android/media/com.whatsapp/WhatsApp/Media/` | images (dont `Sent/`), vidéo, document, note vocale | WhatsApp (médias) |
| `Android/media/com.whatsapp/WhatsApp/Databases/msgstore.db.crypt14` | sauvegarde factice | Autres fichiers |
| `Android/media/org.telegram.messenger/Telegram/` | image, vidéo, document | Autres fichiers |
| `MonAppli/` | `notes.txt`, `sauvegarde.json` | Autres fichiers |
| `DCIM/Camera/.trashed-1700000000-photo.jpg` | corbeille Android | **Exclu** |
| `DCIM/Camera/.pending-1700000000-VID_20231114_090000.mp4` | fichier en cours d'écriture | **Exclu** |
| `DCIM/.thumbnails/` | 3 miniatures | **Exclu** |
| `Android/data/com.example/files/cache.bin` | données d'appli | **Exclu** |
| `Android/obb/com.example/main.1.com.example.obb` | données d'appli | **Exclu** |

### Noms gênants

À nettoyer pour Windows et exFAT. Dans `Documents/` sauf mention contraire :

- `Réunion 14:30.txt` (deux-points), `Pourquoi ?.txt`, `a<b>c|d*e"f.txt`,
  `anti\slash.txt` ;
- `Compte-rendu final.`, `Fin avec points...` (points finaux),
  `Liste de courses.txt ` (espace finale) ;
- `CON.txt`, `nul` (noms réservés sous Windows) ;
- des dossiers : `Dossier : été 2024./plage à Biarritz.jpg`,
  `Dossier avec espace final /note.txt` ;
- `Pictures/Vacances 🏖️ à Noël 🎄.jpg`,
  `Download/Émilie & François – reçu n°3.pdf`,
  `Music/Chanson d'été — démo.mp3`.

**Android refuse de créer certains de ces fichiers.** Depuis Android 11,
`/sdcard` passe par FUSE (MediaProvider), qui refuse (`Operation not
permitted`) de créer un fichier dont le chemin contient `: ? < > | * " \` (ou
une tabulation). Créer un *dossier* `a:b` est accepté, mais pas un fichier
dedans. Les accents, emoji, apostrophes, points et espaces finaux, `CON`, `nul`
passent.

De tels fichiers existent pourtant sur de vrais téléphones (fichiers d'avant
Android 11, écrits par le système…) et adb les lit sans problème. Le script les
écrit donc **en root**, directement dans `/data/media/0` (le stockage sous
`/sdcard`), avec le propriétaire et le contexte SELinux de leur dossier, puis
vide les caches du noyau : sinon FUSE continuerait d'afficher les anciennes
dates. Ce sont 5 fichiers : `Réunion 14:30.txt`, `Pourquoi ?.txt`,
`a<b>c|d*e"f.txt`, `anti\slash.txt` et `plage à Biarritz.jpg`.

Pour cela, le script fait `adb root` puis `adb unroot` : **adbd redémarre deux
fois, et l'émulateur disparaît d'adb quelques secondes**. Une app en cours
d'exécution le voit se débrancher puis revenir. À la fin, adb tourne de nouveau
en utilisateur `shell` (uid 2000), comme sur un vrai téléphone.

### Vérifier à la main

```bash
ADB=~/Library/Android/sdk/platform-tools/adb
$ADB shell 'find /sdcard/ -type f | wc -l'
$ADB shell ls -l /sdcard/Movies/grosse-video.mp4
$ADB shell 'stat -c "%y %n" /sdcard/DCIM/Camera/IMG_2018*'
$ADB pull -a /sdcard/Documents/ /tmp/essai/      # -a garde les dates
```

`/sdcard` est un lien symbolique : écrire **`/sdcard/`** (avec la barre finale)
pour que `find` et `du` y descendent. `find /sdcard -type f` sans barre ne
trouve rien.

## Réinitialiser

- Enlever seulement les fichiers de test : `scripts/seed-emulator.sh --nettoyer`
  (supprime exactement ce que le script a créé, puis les dossiers devenus
  vides ; les dossiers standard d'Android restent).
- Revenir à un téléphone neuf :
  `scripts/start-emulator.sh --arreter && scripts/start-emulator.sh --reinitialiser`
  (efface toute la partition de données), puis relancer
  `scripts/seed-emulator.sh`.

## À savoir

- **La grosse vidéo est « creuse »** : elle annonce 4,4 Gio mais n'occupe
  presque rien sur l'émulateur (`du` : 2 Mo pour tout `/sdcard`), ni sur le
  Mac. En revanche, la **copier** vers le Mac écrit vraiment 4,4 Gio de zéros :
  vérifier l'espace libre avant un « Tout sauvegarder » complet.
- **Dates sur l'émulateur** : `touch -t` et `touch -d AAAA-MM-JJ…` d'Android
  appliquent le décalage horaire du jour à toutes les dates. En hiver, une date
  d'été se retrouve donc décalée d'une heure. Le script utilise `touch -d
  @<secondes>`, calculé dans le fuseau de l'émulateur
  (`persist.sys.timezone`, ici `Europe/Paris`, repris du Mac).
- Android peut effacer de lui-même les `.trashed-*` et `.pending-*` dont la date
  d'expiration (ici 1700000000, soit novembre 2023) est passée. Relancer
  `scripts/seed-emulator.sh` les recrée.
- L'émulateur ne montre jamais la fenêtre « Autoriser le débogage USB » : l'état
  `unauthorized` ne se teste pas ici.
- Démarrage toujours à froid (`-no-snapshot`) : aucun instantané de plusieurs Go
  n'est écrit sur le disque. `-no-metrics` : aucune statistique envoyée à
  Google.

## Installation (déjà faite sur ce Mac)

À refaire seulement sur une autre machine (macOS Apple Silicon) :

```bash
brew install --cask android-commandlinetools
brew install openjdk@17
export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
export ANDROID_HOME=$HOME/Library/Android/sdk
sdkmanager --sdk_root="$ANDROID_HOME" --install platform-tools emulator \
  "system-images;android-34;google_apis;arm64-v8a"
```

Environ 2,1 Go à télécharger et 5,4 Go une fois installé. `sdkmanager` demande
d'accepter les licences `android-sdk-license` et `android-sdk-arm-dbt-license` :
il faut les lire et les accepter soi-même.

Le `avdmanager` de Homebrew cherche le SDK à côté de lui-même. On lui indique
le bon dossier :

```bash
AVDMANAGER_OPTS="-Dcom.android.sdkmanager.toolsdir=$ANDROID_HOME/cmdline-tools/latest" \
  avdmanager create avd -n sauvegarde-test \
  -k "system-images;android-34;google_apis;arm64-v8a" -d pixel_6
```

Puis, dans `~/.android/avd/sauvegarde-test.avd/config.ini` (l'émulateur
réécrit ce fichier au format `clé = valeur`, avec des espaces) :

```ini
disk.dataPartition.size = 16G
fastboot.forceColdBoot = yes
fastboot.forceFastBoot = no
firstboot.bootFromDownloadableSnapshot = no
firstboot.bootFromLocalSnapshot = no
firstboot.saveToLocalSnapshot = no
hw.keyboard = yes
hw.gpu.enabled = yes
hw.sdCard = no
```

**Espace disque** : pour créer la partition de données, l'émulateur exige sur
le Mac 1,2 × sa taille d'espace libre (16 Go → environ 19,7 Go libres ; le
minimum accepté, 6 Go, demande environ 7,4 Go). Sinon il s'arrête avec « Not
enough space to create userdata partition ». Ce contrôle a lieu au premier
démarrage et à chaque `--reinitialiser`. Ensuite, le fichier ne grossit qu'avec
l'usage (environ 1 Go après le premier démarrage).
