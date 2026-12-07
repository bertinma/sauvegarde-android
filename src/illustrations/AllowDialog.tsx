import { INK, Phone, SUN } from "./Phone";

export function AllowDialog() {
  return (
    <Phone label="Fenêtre « Autoriser le débogage USB ? » avec « Toujours autoriser » coché">
      <rect x="32" y="110" width="136" height="150" rx="12" fill="white" stroke={INK} strokeWidth="2" />
      <text x="44" y="134" fontSize="11" fontWeight="800">Autoriser le débogage</text>
      <text x="44" y="149" fontSize="11" fontWeight="800">USB ?</text>
      <rect x="44" y="170" width="14" height="14" rx="3" fill={INK} />
      <path d="M47 177 l3 3 l6 -7" stroke="white" strokeWidth="2" fill="none" />
      <text x="64" y="181" fontSize="9">Toujours autoriser</text>
      <text x="64" y="192" fontSize="9">sur cet ordinateur</text>
      <rect x="96" y="220" width="62" height="26" rx="13" fill={SUN} stroke={INK} strokeWidth="2" />
      <text x="127" y="237" fontSize="10" fontWeight="700" textAnchor="middle">Autoriser</text>
    </Phone>
  );
}
