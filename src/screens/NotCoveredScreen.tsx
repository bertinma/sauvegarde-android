import { fr } from "../i18n/fr";

const t = fr.notCovered;

export function NotCoveredScreen({ onBack }: { onBack: () => void }) {
  return (
    <main className="screen">
      <h1>{t.title}</h1>
      <p className="lead">{t.intro}</p>
      <dl className="not-covered">
        {t.items.map((item) => (
          <div key={item.title}>
            <dt>{item.title}</dt>
            <dd>{item.text}</dd>
          </div>
        ))}
      </dl>
      <div className="actions">
        <button type="button" className="btn" onClick={onBack}>
          {t.back}
        </button>
      </div>
    </main>
  );
}
