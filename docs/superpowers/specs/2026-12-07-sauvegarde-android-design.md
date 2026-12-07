# Sauvegarde Android — app de bureau pour copier un téléphone Android vers un ordinateur ou un disque

## Contexte

L'utilisateur a sauvegardé les fichiers d'un Fairphone à la main sous Linux : mode développeur, débogage USB, puis `adb pull`. Il veut une app qui fasse la même chose **visuellement et simplement**, pour des **proches non-techniciens**, sur **macOS et Windows pour l'instant** (Linux plus tard). L'app explique comment activer le mode développeur, permet de **parcourir** les fichiers du téléphone (avec aperçus) et de les **sauvegarder** vers un dossier de l'ordinateur ou directement vers un disque dur externe.

Le dossier `/Users/mab/Documents/CODE/adb-transfer` est vide (pas de dépôt git). Sur ce Mac, `adb` n'est pas installé. Node, Python et cargo sont disponibles.

## Objectifs

- Aucune ligne de commande pour l'utilisateur final. L'adb officiel de Google est téléchargé par l'app au premier lancement, en un clic, après que l'utilisateur a accepté les conditions de Google. Les conditions du SDK Android (art. 3.4) interdisent de redistribuer adb dans nos installateurs.
- Un guide « mode développeur » illustré, qui avance tout seul selon l'état détecté du téléphone.
- Un écran d'accueil avec deux chemins au même niveau (choix de l'utilisateur, « mélange équilibré ») :
  - **Tout sauvegarder** : des catégories à cocher, avec leur taille ;
  - **Parcourir** : un explorateur avec aperçus et une sélection multiple.
- Des copies sûres et qu'on peut reprendre :
  - les fichiers déjà copiés sont sautés, donc relancer une sauvegarde ne copie que le nouveau ;
  - la copie reprend après un câble débranché ;
  - l'espace libre est vérifié avant de commencer ;
  - les dates des photos sont conservées.
- La destination peut être n'importe quel dossier, y compris un disque externe.

## Non-objectifs

- Contacts, SMS, conversations WhatsApp, données des applications : ce ne sont pas de simples fichiers. Un écran explique où les récupérer (compte Google, export `.vcf` depuis l'app Contacts vers « Téléchargements », sauvegarde WhatsApp intégrée).
- Restaurer des fichiers vers un téléphone (pas de `push`).
- **Linux en v1** : le code reste portable, mais pas de paquet `.deb` ou `.AppImage` ni d'aide udev pour l'instant. Plus tard : un bouton qui installe la règle udev après une demande de mot de passe graphique (`pkexec`).
- Une connexion sans fil (adb Wi-Fi) en v1.
- Signer les installateurs en v1 (certificats payants). Le README explique comment passer les alertes au premier lancement.

## Anti-objectifs (échec même si « ça marche »)

- **L'app modifie ou supprime quoi que ce soit sur le téléphone.** Elle reste en lecture seule : `sync` LIST/STAT/RECV et quelques `shell` en lecture (`getprop`, `df`, `ls`). Jamais `rm`, `mv` ni `push`.
- Un fichier à moitié copié laissé avec son nom final, qui serait ensuite « sauté » à tort.
- Un message d'erreur technique brut (sortie adb) montré à l'utilisateur.

## Approches envisagées

| Approche | Pour | Contre |
|---|---|---|
| **App de bureau Tauri + adb officiel (téléchargé au 1er lancement)** ✅ *choisie par l’utilisateur* | La plus solide pour de gros volumes, quel que soit le navigateur, avec un vrai sélecteur de dossier natif | Alertes « développeur non identifié » sans certificat payant, trois installateurs à produire |
| Page web WebUSB (Tango/ya-webadb) | Rien à installer, aucune alerte | Chrome et Edge seulement, l'onglet doit rester ouvert |
| Electron + adb inclus | Code entièrement en JS | Environ 150 Mo, même problème de signature que Tauri |

## Décisions de l'utilisateur

- Public : des proches non-techniciens.
- Systèmes : **macOS et Windows pour l'instant**, Linux plus tard.
- Accueil : « Tout sauvegarder » et « Parcourir » côte à côte.
- Technique : app de bureau Tauri. **adb est téléchargé au premier lancement** (décision prise après la vérification de licence), pas inclus dans l'installateur.
- Diffusion : **dépôt GitHub public + mises à jour automatiques** dès la v1.
- Matériel de test : **ce Mac seulement, sans le Fairphone pour l'instant** → développement et tests avec l'émulateur Android. Windows ne sera vérifié sur une vraie machine que plus tard.

## Conception (mes choix, à corriger)

### Pile technique
- **Tauri 2**, avec une interface en **React + TypeScript + Vite** et un backend **Rust**.
- **adb officiel** (Android platform-tools), **téléchargé par l'app au premier lancement** :
  - un écran « Il faut l'outil gratuit de Google (environ 10 Mo) », avec un lien vers ses conditions (https://developer.android.com/studio/terms), une case « J'accepte les conditions de Google » et un bouton Télécharger ;
  - une **version épinglée** (`platform-tools_rXX-darwin.zip` / `-windows.zip` sur `dl.google.com/android/repository/`), dont l'**empreinte SHA-256 est vérifiée** avant d'extraire ;
  - extraction dans le dossier de données de l'app (`app_data_dir()/platform-tools/`) : `adb` avec le bit exécutable sur macOS, `adb.exe` avec `AdbWinApi.dll` et `AdbWinUsbApi.dll` sous Windows ;
  - en cas d'échec (pas d'internet, empreinte fausse), un message clair et « Réessayer ».
- Le Rust lance ce serveur adb (`adb start-server`), puis lui parle **via le protocole serveur adb** sur TCP 5037 :
  - `host:track-devices` pour suivre les branchements ;
  - `host:transport:<serial>` pour cibler un appareil ;
  - `sync:` avec LIST/STAT/RECV, en version v2 (`ls_v2`/`stat_v2`) si l'appareil l'annonce, pour les tailles au-delà de 4 Go ;
  - `shell:` pour les lectures.
  - Ça donne la progression octet par octet et des listings structurés, sans analyser la sortie texte d'adb.
- L'interface est en **français**, avec tous les textes regroupés dans un seul fichier de chaînes (prêt pour une traduction).
- Nom de travail : « Sauvegarde Android ». Nom du crate et du dossier : `adb-transfer`.

### États du téléphone → écrans du guide
Les états viennent de `track-devices` :

| État | Ce que l'app affiche |
|---|---|
| aucun appareil | « Branche le câble » (+ aide « mode développeur » si rien après 30 s) |
| `unauthorized` | « Sur le téléphone, touche *Autoriser* (coche *Toujours autoriser*) », avec une illustration |
| `offline` | « Débranche puis rebranche le câble » |
| aucun appareil après 30 s sous Windows | aide « installer le pilote USB » (Google USB Driver ou pilote du fabricant) |
| `device` | connecté → lecture du modèle (`getprop ro.product.manufacturer/model`) et de l'espace (`df /sdcard`) → accueil |

**Guide d'activation** (pages illustrées, en SVG simples ou en captures) :
1. Paramètres → À propos du téléphone.
2. Toucher 7 fois « Numéro de build ». Variantes encadrées pour Samsung (« Informations sur le logiciel ») et Xiaomi (« Version MIUI/HyperOS »).
3. Paramètres → Système → Options pour les développeurs → **Débogage USB**.
4. Brancher le câble.
5. Autoriser.

À partir de l'étape 4, l'app avance toute seule.

### Catégories (chemins relatifs à `/sdcard`)
- **Photos et vidéos** : `DCIM`, `Pictures`, `Movies`.
- **Documents** : `Documents`.
- **Téléchargements** : `Download`.
- **WhatsApp (médias)** : `Android/media/com.whatsapp/WhatsApp/Media`, ou `WhatsApp/Media` sur les anciens téléphones.
- **Musique et enregistrements** : `Music`, `Recordings`.
- **Carte SD** (si présente, détectée via `/storage/XXXX-XXXX` ; le Fairphone a un lecteur microSD).
- **Autres fichiers**, cochée par défaut : tout le reste de `/sdcard`, sauf `Android/data` et `Android/obb` (données et caches des applications). Ça couvre par exemple les médias Telegram et Signal, les sauvegardes locales de WhatsApp (`Databases/`) et les dossiers d'applications à la racine. Sans elle, « Tout sauvegarder » oublierait ces fichiers sans prévenir.
- **Fichiers exclus** :
  - dossiers `.thumbnails` ;
  - fichiers `.trashed-*` (corbeille Android 11+) ;
  - fichiers `.pending-*`.

Les tailles par catégorie sont calculées en arrière-plan (parcours LIST récursif) et s'affichent au fur et à mesure.

### Moteur de copie (Rust)
- **Destination** : `<dossier choisi>/<nom du téléphone>/`, avec la **structure du téléphone reproduite** (ex. `DCIM/Camera/IMG_….jpg`).
  - À la première sauvegarde d'un téléphone sur ce dossier, l'app demande « C'est le téléphone de qui ? », par défaut « Fabricant Modèle ».
  - Le fichier `<dossier choisi>/.sauvegarde-android.json` garde la correspondance numéro de série → nom. Deux téléphones du même modèle n'ont donc jamais le même dossier.
  - Ce chemin stable permet de reprendre une sauvegarde et de ne recopier que le nouveau. Il sert aussi pour la copie de fichiers choisis dans « Parcourir ».
- **La sauvegarde ne supprime et n'écrase jamais rien** :
  - un fichier est sauté si la destination existe avec la même taille ;
  - si la taille diffère, la nouvelle version est écrite à côté sous le nom `nom (version du AAAA-MM-JJ).ext` ;
  - un fichier effacé du téléphone reste dans la sauvegarde.
- **Écriture sûre** : chaque fichier est écrit dans `nom.part`, puis renommé, puis sa date de modification est mise à celle du téléphone (crate `filetime`).
- **Avant de commencer** :
  - calcul du volume réel à copier (hors fichiers sautés) et comparaison avec l'espace libre (crate `fs4`) ;
  - détection d'un disque **FAT32**, avec un avertissement si un fichier fait plus de 4 Go.
- **Noms de fichiers** : nettoyage des caractères interdits sous Windows et exFAT (`:*?"<>|`, espaces ou points finaux).
- **Ordre** : copie séquentielle. Chaque erreur est notée et la copie passe au fichier suivant. Le rapport final propose « Réessayer les échecs ».
- **Débranchement** : la copie se met en pause avec « Rebranche le téléphone », puis reprend seule quand le même numéro de série revient.
- **Autres** : bouton Annuler ; l'ordinateur est empêché de se mettre en veille pendant la copie (crate `keepawake`).
- **Progression** : un événement Tauri toutes les 250 ms environ, avec octets faits/total, fichier en cours, débit et temps restant.

### Écrans (React)
1. **Guide / connexion** : la machine à états ci-dessus.
2. **Accueil** : téléphone connecté, catégories cochables avec tailles, destination (bouton « Changer », sélecteur natif via `tauri-plugin-dialog`), espace libre ✓/✗, et les boutons **Tout sauvegarder** et **Parcourir**.
3. **Parcourir** :
   - fil d'Ariane et grille ou liste ;
   - aperçus des images : le fichier est lu puis réduit en Rust (crate `image`), avec un cache disque indexé par chemin + taille + date, au plus 2 aperçus en parallèle, et seulement pour les éléments visibles ;
   - une icône pour les vidéos et les autres fichiers ;
   - sélection multiple → « Copier la sélection ».
4. **Transfert** : barre de progression, fichier en cours, débit, temps restant, Annuler.
5. **Terminé** : résumé (copiés, déjà présents, échecs), « Ouvrir le dossier », rappel illustré pour **désactiver le débogage USB**.
6. **Ce que l'app ne copie pas** : contacts, SMS, WhatsApp, avec où les récupérer.

### Distribution
- **Dépôt GitHub public.** GitHub Actions avec `tauri-action` produit, à chaque tag `v*`, un brouillon de Release qui contient :
  - macOS universel `.dmg`, avec signature ad hoc (`signingIdentity: "-"`, nécessaire sur Apple Silicon) ;
  - Windows `.exe` (NSIS).
- **Mises à jour automatiques** avec `tauri-plugin-updater` :
  - une paire de clés de signature Tauri (gratuite, différente des certificats Apple ou Microsoft). La clé privée est un secret GitHub, la clé publique est dans `tauri.conf.json` ;
  - le fichier `latest.json` est publié dans la Release ;
  - au démarrage, l'app propose « Une nouvelle version est disponible — Mettre à jour ».
- Les installateurs ne sont pas signés en v1. Le README explique, illustrations à l'appui :
  - sur macOS : Réglages → Confidentialité et sécurité → « Ouvrir quand même » ;
  - sous Windows : « Informations complémentaires → Exécuter quand même ».
- **Je te demanderai avant de créer le dépôt public et d'y pousser quoi que ce soit.**

### Laissé au constructeur
- Le client du protocole serveur adb est **écrit par nous** (environ 300 lignes, décrit dans `SERVICES.TXT`/`SYNC.TXT` d'AOSP). La crate `adb_client` 4.0.1 a été écartée : ses tailles et dates en `u32` (LIST/STAT v1) ne gèrent pas les fichiers de plus de 4 Go, et elle exige Rust 1.90.
- ✅ Licence vérifiée : la licence du SDK Android (art. 3.4) interdit de redistribuer adb. D'où le téléchargement au premier lancement.
- La bibliothèque d'état de l'interface, le style visuel et les illustrations du guide.

## Étapes de mise en œuvre (détaillées par *writing-plans* après validation)

1. **Base du projet**
   - `git init` (local seulement) ;
   - squelette Tauri 2 React-TS ;
   - copie de cette conception dans `docs/superpowers/specs/2026-12-07-sauvegarde-android-design.md` ;
   - ✅ licence des platform-tools vérifiée → téléchargement au premier lancement.
2. **Environnement de test sur ce Mac**
   - installation de l'émulateur Android via Homebrew : `android-commandlinetools`, puis `sdkmanager` pour `emulator` et une image système arm64 Android 14. Environ 4 à 6 Go de téléchargement, depuis les serveurs Google ;
   - création d'un appareil virtuel ;
   - un script `scripts/seed-emulator` remplit le stockage de l'émulateur avec de faux fichiers : photos avec dates, une vidéo de plus de 4 Go, des noms avec `:` et des emoji, un dossier WhatsApp/Telegram, des `.trashed-*`. Le remplissage passe par l'adb de l'émulateur, c'est le seul `push`, et il ne touche que l'émulateur.
3. **adb téléchargé + client du protocole**
   - module Rust `setup/` : téléchargement de la version épinglée, vérification SHA-256, extraction, écran « outil de Google » avec acceptation des conditions ;
   - module Rust `adb/` : démarrage du serveur, client du protocole, suivi des appareils → événements vers l'interface.
4. **Guide et connexion** : machine à états, écrans illustrés, infos de l'appareil.
5. **Listing distant** : `sync` LIST/STAT v2 ; catégories, dont « Autres fichiers », et tailles en arrière-plan.
6. **Moteur de copie**
   - planification de la copie :
     - nom du téléphone et `.sauvegarde-android.json` ;
     - fichiers sautés, ou version gardée à côté si la taille diffère ;
     - nettoyage des noms ;
     - contrôle de l'espace libre et des disques FAT32 ;
   - écriture : `.part` → renommage → date du téléphone ;
   - pause et reprise ;
   - écrans Accueil et Transfert.
7. **Parcourir** : explorateur, aperçus avec cache, copie de la sélection.
8. **Fin** : écran Terminé, écran « ce que l'app ne copie pas », rappel de désactivation du débogage.
9. **Distribution**
   - CI macOS et Windows ;
   - mises à jour automatiques ;
   - README illustré.
   - Création du dépôt public et premier push **après ton accord**.

## Vérification

- **Tests unitaires Rust** sur un trait `Device` simulé (système de fichiers en mémoire) :
  - planificateur (sauts, exclusions, catégories) ;
  - nettoyage des noms ;
  - contrôle d'espace et de FAT32 ;
  - écriture `.part` + renommage ;
  - reprise après coupure simulée en cours de fichier.
- **Tests du protocole** : encodage et décodage des trames LIST v2, STAT v2 et RECV, sur des octets enregistrés depuis l'émulateur.
- **Test de bout en bout sur ce Mac avec l'émulateur** (`npm run tauri dev`) :
  1. Émulateur éteint → écran « Branche le câble ». Démarrage de l'émulateur → l'app passe seule à l'accueil.
     - L'émulateur n'affiche pas la fenêtre « Autoriser ». L'état `unauthorized` est testé en unitaire, et sur le vrai téléphone plus tard.
  2. Le nom du téléphone est demandé une seule fois. « Tout sauvegarder » vers un dossier (et une image disque FAT32 montée avec `hdiutil`, pour vérifier l'avertissement sur la vidéo de plus de 4 Go). On compare le nombre de fichiers et la taille totale avec `adb shell find /sdcard -type f`, et on vérifie que les dates, les noms nettoyés et les exclusions (`.trashed-*`, `Android/data`) sont respectés.
  3. Arrêt de l'émulateur en pleine copie → pause ; redémarrage → reprise sans doublon ni fichier `.part` restant.
  4. Relancer la même sauvegarde → tout est « déjà présent », 0 octet copié. Modifier un fichier sur l'émulateur → la nouvelle version est gardée à côté, l'ancienne est intacte.
  5. Parcourir → les aperçus s'affichent ; copier 3 fichiers choisis.
- **Windows** : la CI produit l'installateur et une étape `cargo test` tourne sous Windows. Le test réel (pilote USB, téléphone) se fera plus tard sur une machine Windows, par toi ou un proche.
- **Fairphone** : dès que tu l'as, refaire les étapes 1 à 5 avec lui, notamment la fenêtre « Autoriser » et la carte microSD.
- **Mise à jour automatique** : publier `v0.1.0` puis `v0.1.1` en brouillon de test → l'app installée en 0.1.0 propose la mise à jour et redémarre en 0.1.1.
