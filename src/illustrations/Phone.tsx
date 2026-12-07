// Langage commun des illustrations : un téléphone au trait, des lignes de réglages,
// la ligne à toucher en jaune et un rond pour le doigt.
import type { ReactNode } from "react";

export const INK = "#1e2a22";
export const SUN = "#f4c430";
export const PAPER = "#fafbf7";
export const MUTED = "#c9d3c5";

export function Phone({ children, label }: { children: ReactNode; label: string }) {
  return (
    <svg viewBox="0 0 200 340" role="img" aria-label={label} className="illustration">
      <rect x="20" y="10" width="160" height="320" rx="26" fill={PAPER} stroke={INK} strokeWidth="4" />
      <rect x="80" y="22" width="40" height="6" rx="3" fill={INK} />
      {children}
    </svg>
  );
}

/** Une ligne de réglage ; `highlight` la met en jaune. */
export function Row({ y, text, highlight = false }: { y: number; text: string; highlight?: boolean }) {
  return (
    <g>
      <rect x="34" y={y} width="132" height="30" rx="8" fill={highlight ? SUN : "none"} stroke={highlight ? INK : "none"} strokeWidth="2" />
      <text x="44" y={y + 19} fontSize="11" fontWeight={highlight ? 700 : 400} fill={INK}>
        {text}
      </text>
    </g>
  );
}

export function GreyRow({ y }: { y: number }) {
  return <rect x="44" y={y + 11} width="90" height="8" rx="4" fill={MUTED} />;
}

/** Le doigt qui touche. */
export function Tap({ x, y }: { x: number; y: number }) {
  return (
    <g>
      <circle cx={x} cy={y} r="13" fill="none" stroke={INK} strokeWidth="3" />
      <circle cx={x} cy={y} r="4" fill={INK} />
    </g>
  );
}
