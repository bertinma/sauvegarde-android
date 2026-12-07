// Tous les textes de l'application. Une traduction = une copie de ce fichier.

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
      total ? `Téléchargement : ${done} sur ${total}` : `Téléchargement : ${done}`,
    verifying: "Vérification du fichier…",
    extracting: "Installation…",
  },

  guide: {
    title: "Brancher le téléphone",
  },

  home: {
    title: "Ton téléphone",
  },

  browse: {
    title: "Parcourir le téléphone",
  },

  transfer: {
    title: "Copie en cours",
  },

  done: {
    title: "Sauvegarde terminée",
  },

  notCovered: {
    title: "Ce que l'application ne copie pas",
  },

  update: {
    available: "Une nouvelle version est disponible.",
    install: "Mettre à jour",
  },

  errors: {
    "terms-not-accepted": "Coche la case pour accepter les conditions de Google avant de télécharger.",
    network:
      "Le téléchargement n'a pas abouti. Vérifie que l'ordinateur est connecté à internet, puis réessaie.",
    checksum: "Le fichier reçu n'est pas celui attendu. Réessaie dans quelques minutes.",
    extract:
      "L'outil n'a pas pu être installé sur cet ordinateur. Réessaie ; si ça recommence, redémarre l'ordinateur.",
    "adb-start": "La connexion au téléphone n'a pas pu démarrer. Ferme l'application et rouvre-la.",
    "device-gone": "Le téléphone a été débranché. Rebranche-le, puis réessaie.",
    "read-failed": "Ce fichier n'a pas pu être lu sur le téléphone.",
    "dest-unavailable":
      "Le dossier de destination n'est plus accessible. Vérifie que le disque est bien branché.",
    "dest-full": "Le disque de destination est plein. Libère de la place ou choisis un autre disque.",
    "too-big-for-fat":
      "Ce fichier fait plus de 4 Go : ce disque (format FAT32) ne peut pas le recevoir.",
    "too-big": "Ce fichier est trop gros pour afficher un aperçu.",
    internal: "Quelque chose s'est mal passé. Réessaie ; si ça recommence, ferme l'application et rouvre-la.",
  },
};

export type ErrorCode = keyof typeof fr.errors;
