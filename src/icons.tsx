// Petites icônes au trait, dans la palette de l'application (papier + encre).
import type { FileIcon } from "./state/browse";

const stroke = { fill: "var(--papier)", stroke: "var(--encre)", strokeWidth: 2, strokeLinejoin: "round" } as const;
const line = { fill: "none", stroke: "var(--encre)", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;

export function FolderIcon({ className = "folder-icon" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 32 26" aria-hidden="true">
      <path d="M2 5a2 2 0 0 1 2-2h8l3 3h13a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" {...stroke} />
    </svg>
  );
}

/** Icône d'un fichier sans aperçu, d'après son type. */
export function TypeIcon({ kind, className }: { kind: FileIcon; className?: string }) {
  return (
    <svg className={className} viewBox="0 0 40 40" aria-hidden="true">
      {kind === "image" && (
        <>
          <rect x="5" y="8" width="30" height="24" rx="3" {...stroke} />
          <path d="M8 29l8-9 6 6 4-4 6 7" {...line} />
          <circle cx="27" cy="15" r="2.5" {...line} />
        </>
      )}
      {kind === "video" && (
        <>
          <rect x="5" y="8" width="30" height="24" rx="3" {...stroke} />
          <path d="M17 14.5v11l9-5.5z" fill="var(--encre)" />
        </>
      )}
      {kind === "audio" && (
        <>
          <path d="M16 28V11l14-3v17" {...line} />
          <ellipse cx="12.5" cy="28" rx="4" ry="3.2" {...stroke} />
          <ellipse cx="26.5" cy="25" rx="4" ry="3.2" {...stroke} />
        </>
      )}
      {kind === "file" && (
        <>
          <path d="M10 5h14l7 7v23H10z" {...stroke} />
          <path d="M24 5v7h7M15 19h11M15 24h11M15 29h7" {...line} />
        </>
      )}
    </svg>
  );
}
