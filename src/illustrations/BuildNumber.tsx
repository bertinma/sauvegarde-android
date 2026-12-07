import { GreyRow, INK, Phone, Row, SUN, Tap } from "./Phone";

export function BuildNumber() {
  return (
    <Phone label="« Numéro de build » touché sept fois">
      <text x="40" y="62" fontSize="13" fontWeight="800">À propos du téléphone</text>
      {[80, 112, 144].map((y) => <GreyRow key={y} y={y} />)}
      <Row y={190} text="Numéro de build" highlight />
      <Tap x={150} y={205} />
      <g>
        <rect x="112" y="232" width="54" height="30" rx="15" fill={SUN} stroke={INK} strokeWidth="2" />
        <text x="139" y="252" fontSize="14" fontWeight="800" textAnchor="middle">× 7</text>
      </g>
      <GreyRow y={280} />
    </Phone>
  );
}
