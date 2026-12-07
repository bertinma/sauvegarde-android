// Logique de l'écran « Parcourir » : emplacements, fil d'Ariane, icônes et file des aperçus.
import { fr } from "../i18n/fr";

export type Place = { path: string; label: string };

/** « Mémoire du téléphone », puis une entrée par carte SD. */
export function rootsFor(sdCards: string[]): Place[] {
  return [
    { path: "/sdcard", label: fr.browse.phoneRoot },
    ...sdCards.map((id) => ({ path: `/storage/${id}`, label: fr.browse.sdRoot(id, sdCards.length > 1) })),
  ];
}

/** Fil d'Ariane de `path` : l'emplacement, puis chaque dossier traversé. */
export function trail(path: string, roots: Place[]): Place[] {
  const root = roots.find((r) => path === r.path || path.startsWith(`${r.path}/`)) ?? roots[0];
  const out = [root];
  let current = root.path;
  for (const part of path.slice(root.path.length).split("/").filter(Boolean)) {
    current = `${current}/${part}`;
    out.push({ path: current, label: part });
  }
  return out;
}

const extension = (name: string) => {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
};

// Mêmes extensions que `thumbs::is_previewable` côté Rust.
const PREVIEW = ["jpg", "jpeg", "png", "webp", "gif"];
const IMAGE = [...PREVIEW, "heic", "heif", "bmp", "dng"];
const VIDEO = ["mp4", "mkv", "mov", "3gp", "webm", "avi"];
const AUDIO = ["mp3", "m4a", "aac", "ogg", "opus", "wav", "flac", "amr"];

export function isPreviewable(name: string): boolean {
  return PREVIEW.includes(extension(name));
}

export type FileIcon = "image" | "video" | "audio" | "file";

export function fileIcon(name: string): FileIcon {
  const ext = extension(name);
  if (IMAGE.includes(ext)) return "image";
  if (VIDEO.includes(ext)) return "video";
  if (AUDIO.includes(ext)) return "audio";
  return "file";
}

/**
 * File d'attente des aperçus : au plus `limit` demandes en cours, dans l'ordre d'arrivée.
 * `add` renvoie une fonction qui retire la demande si elle n'a pas encore commencé (vrai)
 * — utile quand l'image sort de l'écran avant son tour.
 */
export function thumbQueue(limit: number) {
  type Job = () => Promise<unknown>;
  const pending: Job[] = [];
  let running = 0;

  function next() {
    while (running < limit && pending.length > 0) {
      const job = pending.shift()!;
      running++;
      job()
        .catch(() => {})
        .finally(() => {
          running--;
          next();
        });
    }
  }

  return {
    add(job: Job): () => boolean {
      pending.push(job);
      next();
      return () => {
        const i = pending.indexOf(job);
        if (i < 0) return false;
        pending.splice(i, 1);
        return true;
      };
    },
  };
}
