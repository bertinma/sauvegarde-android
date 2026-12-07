import { GreyRow, INK, Phone, SUN } from "./Phone";

export function DevOptions() {
  return (
    <Phone label="Options pour les développeurs, « Débogage USB » activé">
      <text x="40" y="54" fontSize="12" fontWeight="800">
        <tspan x="40">Options pour</tspan>
        <tspan x="40" dy="15">les développeurs</tspan>
      </text>
      {[80, 112, 144].map((y) => <GreyRow key={y} y={y} />)}
      <rect x="34" y="190" width="132" height="34" rx="8" fill="none" stroke={INK} strokeWidth="2" />
      <text x="44" y="211" fontSize="11" fontWeight="700">Débogage USB</text>
      <rect x="124" y="198" width="32" height="18" rx="9" fill={SUN} stroke={INK} strokeWidth="2" />
      <circle cx="147" cy="207" r="6" fill={INK} />
      {[240, 272].map((y) => <GreyRow key={y} y={y} />)}
    </Phone>
  );
}
