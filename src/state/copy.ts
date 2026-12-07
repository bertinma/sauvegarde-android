// État de l'écran de copie, mis à jour par les événements du moteur.
import type { EngineEvent, Progress } from "../api";

export type CopyView = { progress: Progress | null; paused: boolean };

export const INITIAL_COPY: CopyView = { progress: null, paused: false };

/** Un événement du moteur, ou « reset » avant une nouvelle copie. */
export type CopyAction = EngineEvent | { type: "reset" };

export function copyReducer(view: CopyView, event: CopyAction): CopyView {
  switch (event.type) {
    case "reset":
      return INITIAL_COPY;
    case "progress": {
      const { type: _type, ...progress } = event;
      return { progress, paused: false };
    }
    case "paused":
      return { ...view, paused: true };
    case "resumed":
      return { ...view, paused: false };
  }
}

/** Part faite, de 0 à 1 (une copie vide est faite d'emblée). */
export function progressRatio(progress: Progress | null): number {
  if (!progress) return 0;
  if (progress.bytesTotal === 0) return 1;
  return Math.min(1, progress.bytesDone / progress.bytesTotal);
}
