// Dossier de destination : état affiché à côté du bouton de sauvegarde.
import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type CategoryId, type DestinationInfo } from "../api";
import { errorMessage } from "../errors";
import { fr } from "../i18n/fr";
import type { Sizes } from "../screens/HomeScreen";

/** Marge gardée libre sur le disque (la même que côté Rust). */
export const SPACE_MARGIN = 100 * 1024 * 1024;
const STORAGE_KEY = "lastDestination";

export type DestinationStatus =
  | { kind: "none" }
  | { kind: "loading" }
  | { kind: "error"; message: string }
  | { kind: "read-only" }
  | { kind: "ok"; free: number; fat: boolean }
  | { kind: "maybe-short"; free: number; estimate: number; fat: boolean };

/**
 * `estimate` : taille des catégories cochées. C'est un maximum : les fichiers déjà
 * sauvegardés ne seront pas recopiés, d'où un simple avertissement.
 */
export function destinationStatus(
  path: string | null,
  info: DestinationInfo | null,
  error: string | null,
  estimate: number,
): DestinationStatus {
  if (!path) return { kind: "none" };
  if (error) return { kind: "error", message: error };
  if (!info) return { kind: "loading" };
  if (!info.writable) return { kind: "read-only" };
  const fat = info.fsKind === "fat";
  if (estimate + SPACE_MARGIN > info.free) return { kind: "maybe-short", free: info.free, estimate, fat };
  return { kind: "ok", free: info.free, fat };
}

export function selectedEstimate(sizes: Sizes, selected: Set<CategoryId>): number {
  let total = 0;
  for (const id of selected) total += sizes[id]?.bytes ?? 0;
  return total;
}

/** Dossier choisi (gardé d'un lancement à l'autre) et ses informations pour ce téléphone. */
export function useDestination(serial: string | null) {
  const [path, setPath] = useState<string | null>(() => localStorage.getItem(STORAGE_KEY));
  const [info, setInfo] = useState<DestinationInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(
    async (target: string | null = path): Promise<DestinationInfo | null> => {
      if (!target || !serial) return null;
      try {
        const next = await api.destinationInfo(target, serial);
        setInfo(next);
        setError(null);
        return next;
      } catch (e) {
        setInfo(null);
        setError(errorMessage(e));
        return null;
      }
    },
    [path, serial],
  );

  useEffect(() => {
    setInfo(null);
    void refresh();
  }, [refresh]);

  /** Ouvre le sélecteur de dossier ; renvoie le dossier choisi, ou null si annulé. */
  async function choose(): Promise<string | null> {
    const picked = await open({ directory: true, title: fr.destination.dialogTitle, defaultPath: path ?? undefined });
    if (typeof picked !== "string") return null;
    localStorage.setItem(STORAGE_KEY, picked);
    setPath(picked);
    return picked;
  }

  return { path, info, error, choose, refresh };
}
