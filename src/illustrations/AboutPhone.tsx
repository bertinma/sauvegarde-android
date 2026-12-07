import { GreyRow, Phone, Row, Tap } from "./Phone";

export function AboutPhone() {
  return (
    <Phone label="Paramètres, ligne « À propos du téléphone »">
      <text x="40" y="62" fontSize="16" fontWeight="800">Paramètres</text>
      {[80, 112, 144, 176, 208].map((y) => <GreyRow key={y} y={y} />)}
      <Row y={260} text="À propos du téléphone" highlight />
      <Tap x={150} y={275} />
    </Phone>
  );
}
