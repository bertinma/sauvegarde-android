import { INK, PAPER, SUN } from "./Phone";

export function UsbCable() {
  return (
    <svg viewBox="0 0 320 240" role="img" aria-label="Téléphone relié à l'ordinateur par un câble USB" className="illustration">
      <rect x="150" y="40" width="150" height="100" rx="10" fill={PAPER} stroke={INK} strokeWidth="4" />
      <path d="M135 150 h180 l-12 22 h-156 z" fill={PAPER} stroke={INK} strokeWidth="4" strokeLinejoin="round" />
      <rect x="20" y="60" width="70" height="140" rx="14" fill={PAPER} stroke={INK} strokeWidth="4" />
      <path d="M55 200 v20 q0 10 10 10 h70 q12 0 12 -12 v-36 q0 -8 8 -8 h8" fill="none" stroke={INK} strokeWidth="4" strokeLinecap="round" />
      <rect x="170" y="158" width="18" height="9" rx="2" fill={SUN} stroke={INK} strokeWidth="2" />
    </svg>
  );
}
