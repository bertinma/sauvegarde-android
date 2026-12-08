// Tous les textes de l'application. Une traduction = une copie de ce fichier.

const files = (n: number) => `${n.toLocaleString("fr-FR")} fichier${n > 1 ? "s" : ""}`;

export const fr = {
  appName: "Sauvegarde Android",

  setup: {
    title: "Une dernière chose avant de commencer",
    intro:
      "Pour lire le téléphone, l'application a besoin d'un petit outil gratuit fourni par Google " +
      "(moins de 20 Mo). Il s'installe une seule fois, sur cet ordinateur.",
    termsLink: "Lire les conditions de Google",
    accept: "J'accepte les conditions de Google",
    download: "Télécharger l'outil",
    retry: "Réessayer",
    downloading: (done: string, total: string | null) =>
      total ? `Téléchargement : ${done} sur ${total}` : `Téléchargement : ${done}`,
    verifying: "Vérification du fichier…",
    extracting: "Installation…",
  },

  guide: {
    waitingTitle: "Branche le téléphone à l'ordinateur",
    waitingText:
      "Utilise le câble USB du chargeur. Le téléphone doit être allumé et déverrouillé.",
    waitingStatus: "En attente du téléphone…",
    openGuide: "Comment activer le débogage USB ?",
    hint: "Rien ne se passe ? Le débogage USB n'est sans doute pas encore activé sur le téléphone.",
    hintButton: "Activer le débogage USB",
    driverTitle: "Sous Windows, il faut parfois un pilote",
    driverText:
      "Si le téléphone n'apparaît toujours pas, installe le pilote USB de son fabricant " +
      "(Samsung, Xiaomi…) ou le pilote USB de Google, puis rebranche le câble.",
    driverLink: "Trouver le pilote USB du téléphone",
    unauthorizedTitle: "Autorise cet ordinateur sur le téléphone",
    unauthorizedText:
      "Une fenêtre « Autoriser le débogage USB ? » est ouverte sur le téléphone. " +
      "Coche « Toujours autoriser sur cet ordinateur », puis touche « Autoriser ».",
    unauthorizedMissing:
      "Tu ne vois pas la fenêtre ? Déverrouille le téléphone, puis débranche et rebranche le câble.",
    offlineTitle: "Débranche puis rebranche le câble",
    offlineText: "Le téléphone ne répond pas. Débranche le câble, attends quelques secondes, puis rebranche-le.",
    noPermissionsTitle: "L'ordinateur n'a pas accès au téléphone",
    noPermissionsText: "Débranche et rebranche le câble. Si rien ne change, redémarre l'ordinateur.",
    severalTitle: "Plusieurs téléphones sont branchés",
    severalText: "Débranche ceux que tu ne veux pas sauvegarder : l'application en sauvegarde un à la fois.",
    stepOf: (n: number, total: number) => `Étape ${n} sur ${total}`,
    previous: "Précédent",
    next: "Suivant",
    close: "Fermer le guide",
    steps: [
      {
        title: "Ouvre « À propos du téléphone »",
        text:
          "Sur le téléphone, ouvre l'application Paramètres (la roue dentée). " +
          "Descends tout en bas et touche « À propos du téléphone ».",
      },
      {
        title: "Touche 7 fois « Numéro de build »",
        text:
          "Touche « Numéro de build » sept fois de suite. Le téléphone peut demander ton code. " +
          "Un message indique ensuite que tu es développeur : c'est normal.",
        variants: [
          "Samsung : À propos du téléphone, puis Informations sur le logiciel, puis Numéro de version.",
          "Xiaomi : À propos du téléphone, puis Version MIUI (ou Version HyperOS).",
        ],
        variantsTitle: "Sur certains téléphones, le nom change",
      },
      {
        title: "Active le débogage USB",
        text:
          "Reviens dans Paramètres, puis Système, puis Options pour les développeurs. " +
          "Active « Débogage USB » et confirme. Sur Samsung, « Options de développement » est tout en bas des Paramètres.",
      },
      {
        title: "Branche le câble",
        text: "Relie le téléphone à l'ordinateur avec le câble USB. Garde le téléphone déverrouillé.",
      },
      {
        title: "Autorise cet ordinateur",
        text:
          "Sur le téléphone, coche « Toujours autoriser sur cet ordinateur », puis touche « Autoriser ». " +
          "L'application continue toute seule.",
      },
    ],
  },

  home: {
    androidVersion: (v: string) => `Android ${v}`,
    storage: (used: string, total: string) => `${used} utilisés sur ${total}`,
    categoriesTitle: "Quoi sauvegarder",
    categories: {
      photos: { label: "Photos et vidéos", hint: "Appareil photo, captures d'écran, films" },
      whatsapp: { label: "Médias WhatsApp", hint: "Photos, vidéos et messages vocaux reçus" },
      documents: { label: "Documents", hint: "" },
      downloads: { label: "Téléchargements", hint: "" },
      music: { label: "Musique et enregistrements", hint: "" },
      "sd-card": { label: "Carte SD", hint: "Tout le contenu de la carte mémoire" },
      other: { label: "Autres fichiers", hint: "Fichiers d'autres applications (Telegram, Signal…)" },
    },
    counting: (files: string) => `Calcul en cours… ${files} fichiers`,
    size: (files: string, bytes: string) => `${files} fichiers, ${bytes}`,
    empty: "Vide",
    backupAll: "Tout sauvegarder",
    backupSelected: "Sauvegarder la sélection",
    browse: "Parcourir le téléphone",
    notCoveredLink: "Ce que l'application ne copie pas (contacts, SMS…)",
  },

  destination: {
    title: "Où sauvegarder",
    none: "Choisis un dossier sur cet ordinateur ou sur un disque externe.",
    choose: "Choisir un dossier",
    change: "Changer",
    dialogTitle: "Où ranger la sauvegarde ?",
    loading: "Lecture du disque…",
    free: (free: string) => `${free} libres`,
    maybeShort: (free: string, estimate: string) =>
      `Peut-être pas assez de place : ${free} libres pour environ ${estimate} à sauvegarder.`,
    readOnly:
      "Impossible d'écrire dans ce dossier. Sur Mac, les disques formatés pour Windows (NTFS) sont " +
      "en lecture seule : choisis un autre disque ou un autre dossier.",
    fat: "Disque au format FAT32 : les fichiers de plus de 4 Go ne pourront pas y être copiés.",
    preparing: "Préparation…",
  },

  phoneName: {
    title: "C'est le téléphone de qui ?",
    text:
      "La sauvegarde sera rangée dans un dossier à ce nom. On ne te le demandera plus pour ce téléphone.",
    label: "Nom du dossier",
    placeholder: "Par exemple : Téléphone de Mamie",
    cancel: "Annuler",
    confirm: "Valider",
  },

  recap: {
    title: "Prêt à sauvegarder",
    toCopy: (n: number, bytes: string) => `${files(n)} à copier (${bytes})`,
    alreadyThere: (n: number) =>
      `${files(n)} déjà dans la sauvegarde : ${n > 1 ? "ils ne seront pas recopiés" : "il ne sera pas recopié"}.`,
    into: "Dans le dossier",
    nothingToDo: "Tout est déjà sauvegardé : il n'y a rien de nouveau à copier.",
    notEnough: (needed: string, free: string) =>
      `Pas assez de place sur le disque : il faut ${needed}, il reste ${free}. ` +
      "Libère de la place ou choisis un autre disque.",
    fatTitle: (n: number) =>
      `Ce disque est au format FAT32 : ${n > 1 ? "ces fichiers de plus de 4 Go ne seront pas copiés" : "ce fichier de plus de 4 Go ne sera pas copié"}.`,
    start: "Lancer la copie",
    back: "Retour",
  },

  browse: {
    title: "Parcourir le téléphone",
    intro: "Ouvre les dossiers et coche ce que tu veux copier.",
    phoneRoot: "Mémoire du téléphone",
    sdRoot: (id: string, several: boolean) => (several ? `Carte SD ${id}` : "Carte SD"),
    places: "Emplacements",
    breadcrumb: "Dossier ouvert",
    loading: "Ouverture du dossier…",
    empty: "Ce dossier est vide.",
    choose: (name: string) => `Choisir « ${name} »`,
    open: (name: string) => `Ouvrir le dossier « ${name} »`,
    inChosenFolder: "Déjà compris dans un dossier choisi",
    chooseAll: "Tout choisir dans ce dossier",
    removeAll: "Tout enlever dans ce dossier",
    selected: (n: number) =>
      n === 0
        ? "Rien de choisi pour l'instant"
        : `${n.toLocaleString("fr-FR")} ${n > 1 ? "éléments choisis" : "élément choisi"}`,
    clear: "Tout désélectionner",
    copy: "Copier la sélection",
    back: "Retour à l'accueil",
  },

  transfer: {
    title: "Copie en cours",
    starting: "Démarrage de la copie…",
    bytes: (done: string, total: string) => `${done} sur ${total}`,
    files: (done: number, total: number) =>
      `${done.toLocaleString("fr-FR")} ${done > 1 ? "fichiers" : "fichier"} sur ${total.toLocaleString("fr-FR")}`,
    rate: (rate: string) => `${rate}/s`,
    eta: (duration: string) => `Temps restant : ${duration}`,
    etaUnknown: "Calcul du temps restant…",
    current: "En ce moment",
    keepPlugged: "Laisse le téléphone branché et l'ordinateur allumé jusqu'à la fin.",
    paused:
      "Le téléphone ne répond plus. Rebranche-le, et déverrouille-le s'il a redémarré : la copie reprendra toute seule.",
    cancel: "Annuler",
    confirmCancel: "Arrêter la copie ? Les fichiers déjà copiés restent sur le disque.",
    confirmYes: "Arrêter la copie",
    confirmNo: "Continuer",
  },

  done: {
    title: "Sauvegarde terminée",
    titleCancelled: "Copie arrêtée",
    titleStopped: "La copie s'est arrêtée",
    copied: (n: number, bytes: string) => `${files(n)} ${n > 1 ? "copiés" : "copié"} (${bytes})`,
    alreadyThere: (n: number) => `${files(n)} déjà dans la sauvegarde`,
    failed: (n: number) => `${files(n)} non ${n > 1 ? "copiés" : "copié"}`,
    failedList: "Voir lesquels",
    resumeHint:
      "Pour copier le reste, relance la sauvegarde : les fichiers déjà copiés ne seront pas recopiés.",
    retry: "Réessayer les fichiers non copiés",
    open: "Ouvrir le dossier",
    home: "Retour à l'accueil",
    debugTitle: "Pense à désactiver le débogage USB",
    debugText:
      "Sur le téléphone : Paramètres → Système → Options pour les développeurs, puis désactive " +
      "« Débogage USB ». Tu pourras le réactiver pour la prochaine sauvegarde.",
  },

  notCovered: {
    title: "Ce que l'application ne copie pas",
    intro:
      "L'application copie les fichiers du téléphone. Certaines choses ne sont pas des fichiers : " +
      "voici comment les récupérer.",
    back: "Retour",
    items: [
      {
        title: "Contacts",
        text:
          "Dans l'application Contacts, choisis « Exporter » vers un fichier .vcf, enregistré dans " +
          "Téléchargements. Relance ensuite la sauvegarde : le fichier sera copié avec le reste.",
      },
      {
        title: "SMS",
        text:
          "Ils sont sauvegardés avec le compte Google du téléphone (Paramètres, puis Google, puis Sauvegarde), " +
          "ou avec une application de sauvegarde des SMS.",
      },
      {
        title: "Conversations WhatsApp",
        text:
          "Dans WhatsApp : Paramètres, puis Discussions, puis Sauvegarde des discussions. " +
          "Les photos et vidéos reçues, elles, sont dans la catégorie « Médias WhatsApp ».",
      },
      {
        title: "Données des applications",
        text:
          "Les réglages et données internes des applications (jeux, banques…) restent protégés par Android. " +
          "Chaque application propose en général sa propre sauvegarde.",
      },
    ],
  },

  update: {
    available: "Une nouvelle version de l'application est disponible.",
    install: "Mettre à jour",
    later: "Plus tard",
    downloading: (percent: number | null) =>
      percent === null ? "Téléchargement de la mise à jour…" : `Téléchargement de la mise à jour : ${percent} %`,
    ready: "La mise à jour est prête. L'application va redémarrer.",
    readyWaiting: "La mise à jour est prête.",
    restart: "Redémarrer l'application",
    failed: "La mise à jour n'a pas pu être installée. Tu peux réessayer plus tard.",
    retry: "Réessayer",
  },

  errors: {
    "terms-not-accepted": "Coche la case pour accepter les conditions de Google avant de télécharger.",
    network:
      "Le téléchargement n'a pas abouti. Vérifie que l'ordinateur est connecté à internet, puis réessaie.",
    checksum: "Le fichier reçu n'est pas celui attendu. Réessaie dans quelques minutes.",
    extract:
      "L'outil n'a pas pu être installé sur cet ordinateur. Réessaie ; si ça recommence, redémarre l'ordinateur.",
    "adb-start": "La connexion au téléphone n'a pas pu démarrer. Ferme l'application et rouvre-la.",
    "device-gone": "Le téléphone a été débranché. Rebranche-le, puis réessaie.",
    "read-failed": "Ce fichier n'a pas pu être lu sur le téléphone.",
    "dest-unavailable":
      "Le dossier de destination n'est plus accessible. Vérifie que le disque est bien branché.",
    "dest-readonly":
      "Impossible d'écrire sur ce disque. Sur Mac, les disques formatés pour Windows (NTFS) sont en lecture seule : " +
      "choisis un autre disque ou un autre dossier.",
    "dest-full": "Le disque de destination est plein. Libère de la place ou choisis un autre disque.",
    "too-big-for-fat":
      "Ce fichier fait plus de 4 Go : ce disque (format FAT32) ne peut pas le recevoir.",
    "bad-name": "Le disque de destination refuse le nom de ce fichier.",
    "too-big": "Ce fichier est trop gros pour afficher un aperçu.",
    "dir-unreadable": "Ce dossier ne peut pas être ouvert. Choisis-en un autre.",
    internal: "Quelque chose s'est mal passé. Réessaie ; si ça recommence, ferme l'application et rouvre-la.",
  },
};

export type ErrorCode = keyof typeof fr.errors;
