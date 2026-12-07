import { GreyRow, INK, MUTED, PAPER, Phone, Tap } from "./Phone";

/** Le même écran que l'activation, interrupteur « Débogage USB » remis sur arrêt. */
export function DisableDebugging() {
  return (
    <Phone label="Options pour les développeurs, « Débogage USB » désactivé">
      <text x="40" y="54" fontSize="12" fontWeight="800">
        <tspan x="40">Options pour</tspan>
        <tspan x="40" dy="15">les développeurs</tspan>
      </text>
      {[80, 112, 144].map((y) => <GreyRow key={y} y={y} />)}
      <rect x="34" y="190" width="132" height="34" rx="8" fill="none" stroke={INK} strokeWidth="2" />
      <text x="44" y="211" fontSize="11" fontWeight="700">Débogage USB</text>
      <rect x="124" y="198" width="32" height="18" rx="9" fill={PAPER} stroke={INK} strokeWidth="2" />
      <circle cx="133" cy="207" r="6" fill={MUTED} stroke={INK} strokeWidth="2" />
      <Tap x={140} y={232} />
      {[256, 288].map((y) => <GreyRow key={y} y={y} />)}
    </Phone>
  );
}
