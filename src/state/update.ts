// Logique de la mise à jour automatique : recherche discrète et progression du téléchargement.
import type { DownloadEvent } from "@tauri-apps/plugin-updater";

/**
 * Cherche une mise à jour. Sans internet, ou tant qu'aucune version n'est publiée,
 * il n'y en a simplement pas : rien à montrer à l'utilisateur.
 */
export async function findUpdate<T>(check: () => Promise<T | null>): Promise<T | null> {
  try {
    return await check();
  } catch (e) {
    console.warn("recherche de mise à jour impossible", e);
    return null;
  }
}

/** Octets reçus, et taille totale si le serveur l'annonce. */
export type Download = { done: number; total: number | null };

export const NOT_STARTED: Download = { done: 0, total: null };

export function downloadStep(state: Download, event: DownloadEvent): Download {
  switch (event.event) {
    case "Started":
      return { done: 0, total: event.data.contentLength ?? null };
    case "Progress":
      return { ...state, done: state.done + event.data.chunkLength };
    case "Finished":
      return { ...state, done: state.total ?? state.done };
  }
}

export function percent({ done, total }: Download): number | null {
  if (!total) return null;
  return Math.min(100, Math.round((done / total) * 100));
}
