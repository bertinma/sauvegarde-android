<img src="docs/logo/logo.svg" width="112" alt="">

# Sauvegarde Android

Copier les photos, vidéos et documents d'un téléphone Android vers un ordinateur ou un disque dur externe, sans taper la moindre commande. Pour Mac et Windows.

![L'écran d'accueil : le téléphone branché, ce qu'il contient, et les boutons « Tout sauvegarder » et « Parcourir le téléphone »](docs/images/accueil.png)

## Ce que fait l'application

- **Elle explique pas à pas** comment activer le débogage USB sur le téléphone, puis avance toute seule dès que le téléphone est prêt.
- **Tout sauvegarder** : photos et vidéos, médias WhatsApp, documents, téléchargements, musique, carte SD et autres fichiers, avec leur taille.
- **Parcourir le téléphone** : les photos s'affichent en aperçu, et on copie seulement ce qu'on a choisi.
- **Rien n'est jamais effacé ni écrasé**, ni sur le téléphone ni sur l'ordinateur. Relancer une sauvegarde ne copie que les nouveaux fichiers ; un fichier modifié est gardé à côté de l'ancien.
- **Un câble débranché ne gâche rien** : la copie se met en pause et reprend quand on rebranche le téléphone.
- L'espace libre est vérifié avant de commencer, et les dates des photos sont conservées.

Tout reste sur l'ordinateur. L'application ne se connecte à internet que pour télécharger l'outil de Google au premier lancement et pour chercher les mises à jour.

## Installer

Télécharge la dernière version sur la page [Releases](https://github.com/bertinma/sauvegarde-android/releases/latest) :

- **Mac** (puces Apple et Intel) : le fichier qui finit par `.dmg` ;
- **Windows** : le fichier qui finit par `-setup.exe`.

Les mises à jour s'installent ensuite toutes seules : l'application propose « Mettre à jour » quand une nouvelle version sort.

### Premier lancement sur Mac

L'application n'est pas signée par Apple (c'est payant), alors macOS la bloque la première fois. Il suffit de l'autoriser une fois :

1. Ouvre le fichier `.dmg` et glisse **Sauvegarde Android** dans le dossier **Applications**.
2. Ouvre l'application. macOS affiche un message disant qu'il ne peut pas l'ouvrir : clique sur **Terminé** (surtout pas « Placer dans la corbeille »).
3. Ouvre **Réglages Système**, puis **Confidentialité et sécurité**. Descends jusqu'au message « Sauvegarde Android a été bloquée » et clique sur **Ouvrir quand même**.
4. Confirme avec le mot de passe de l'ordinateur. Les fois suivantes, l'application s'ouvre normalement.

### Premier lancement sous Windows

Windows affiche « Windows a protégé votre ordinateur ». Clique sur **Informations complémentaires**, puis sur **Exécuter quand même**.

### L'outil de Google

Pour lire le téléphone, l'application utilise un petit outil gratuit de Google (adb, moins de 20 Mo). Ses conditions interdisent de l'inclure dans l'installateur : au premier lancement, l'application te demande d'accepter les conditions de Google, puis le télécharge et vérifie qu'il est intact.

![Le guide : « Autorise cet ordinateur sur le téléphone », avec le dessin de la fenêtre qui s'ouvre sur le téléphone](docs/images/autoriser.png)

## Ce que l'application ne copie pas

Les contacts, les SMS, les conversations WhatsApp et les données des applications ne sont pas de simples fichiers. L'application explique où les récupérer : le compte Google pour les contacts, l'export depuis l'application Contacts, la sauvegarde intégrée de WhatsApp.

Après la sauvegarde, pense à désactiver le débogage USB sur le téléphone : l'application le rappelle à la fin.

## Développement

Il faut Node 22 et Rust (stable), plus les outils de Tauri pour ton système : les outils en ligne de commande Xcode sur Mac, Microsoft C++ Build Tools et WebView2 sous Windows ([prérequis Tauri](https://tauri.app/start/prerequisites/)).

```bash
npm install
npm run tauri dev
```

Sans téléphone, l'interface s'ouvre aussi dans un navigateur avec un faux téléphone : `npm run dev`, puis <http://localhost:1420/?telephone=pret>. Autres réglages de l'adresse : `telephone=aucun|refuse`, `fin=plein` (disque plein pendant la copie), `maj=oui|erreur` (bandeau de mise à jour).

### Tests

```bash
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

### Émulateur Android

Pour tester sans vrai téléphone sur un Mac, voir [docs/dev/emulateur.md](docs/dev/emulateur.md) : `scripts/start-emulator.sh` démarre l'émulateur et `scripts/seed-emulator.sh` le remplit de faux fichiers. Les tests sur l'émulateur sont marqués `#[ignore]` :

```bash
ADB_PATH="$HOME/Library/Application Support/fr.sauvegardeandroid.desktop/platform-tools/adb" ADB_SERIAL=emulator-5554 \
  cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored --nocapture
```

### Publier une version

1. Mettre le même numéro de version dans `package.json`, `src-tauri/Cargo.toml` et `src-tauri/tauri.conf.json`.
2. Créer et pousser le tag : `git tag v0.2.0 && git push origin v0.2.0`.
3. GitHub Actions construit les installateurs Mac et Windows dans un **brouillon** de Release. Vérifie-le, puis publie-le : c'est à ce moment que les applications installées proposent la mise à jour.

Les mises à jour sont signées. Le dépôt a besoin de deux secrets : `TAURI_SIGNING_PRIVATE_KEY` (le contenu de la clé privée) et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. La clé privée ne va jamais dans le dépôt. **Ne la perds pas** : sans elle, les applications déjà installées ne pourront plus se mettre à jour.
