import { CATEGORY_ORDER, type CategoryId, type CategorySize, type DeviceInfo } from "../api";
import { formatBytes } from "../format";
import { fr } from "../i18n/fr";

const t = fr.home;
const count = (n: number) => n.toLocaleString("fr-FR");

export type Sizes = Partial<Record<CategoryId, CategorySize>>;

type Props = {
  info: DeviceInfo;
  sizes: Sizes;
  selected: Set<CategoryId>;
  onToggle: (id: CategoryId) => void;
  onBackup: () => void;
  onBrowse: () => void;
  onShowNotCovered: () => void;
  /** Préparation de la sauvegarde en cours. */
  busy?: boolean;
  error?: string | null;
  destination?: React.ReactNode;
};

function sizeText(size: CategorySize | undefined): string {
  if (!size || !size.done) return t.counting(count(size?.files ?? 0));
  if (size.files === 0) return t.empty;
  return t.size(count(size.files), formatBytes(size.bytes));
}

export function HomeScreen({
  info,
  sizes,
  selected,
  onToggle,
  onBackup,
  onBrowse,
  onShowNotCovered,
  busy = false,
  error = null,
  destination,
}: Props) {
  const categories = CATEGORY_ORDER.filter((id) => id !== "sd-card" || info.sdCards.length > 0);
  const used = Math.max(0, info.storageTotal - info.storageFree);
  const allSelected = categories.every((id) => selected.has(id));
  const nothingSelected = !categories.some((id) => selected.has(id));

  return (
    <main className="screen screen-wide">
      <div className="home">
        <section className="home-phone">
          <h1>{info.displayName}</h1>
          <p className="muted">{t.androidVersion(info.androidVersion)}</p>
          {info.storageTotal > 0 && (
            <>
              <div className="meter" aria-hidden="true">
                <div className="meter-fill" style={{ width: `${Math.round((used / info.storageTotal) * 100)}%` }} />
              </div>
              <p className="muted">{t.storage(formatBytes(used), formatBytes(info.storageTotal))}</p>
            </>
          )}
          {destination}
          <div className="actions actions-stack">
            <button type="button" className="btn btn-primary" disabled={nothingSelected || busy} onClick={onBackup}>
              {busy ? (
                <span className="status">
                  <span className="spinner" aria-hidden="true" /> {fr.destination.preparing}
                </span>
              ) : allSelected ? (
                t.backupAll
              ) : (
                t.backupSelected
              )}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={onBrowse}>
              {t.browse}
            </button>
          </div>
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          <p>
            <button type="button" className="link" onClick={onShowNotCovered}>
              {t.notCoveredLink}
            </button>
          </p>
        </section>

        <section className="home-categories" aria-labelledby="categories-title">
          <h2 id="categories-title">{t.categoriesTitle}</h2>
          <ul className="categories">
            {categories.map((id) => {
              const size = sizes[id];
              const { label, hint } = t.categories[id];
              return (
                <li key={id}>
                  <label className="category">
                    <input type="checkbox" checked={selected.has(id)} onChange={() => onToggle(id)} />
                    <span className="category-text">
                      <span className="category-label">{label}</span>
                      {hint && <span className="muted category-hint">{hint}</span>}
                    </span>
                    <span className="category-size">
                      {!size?.done && <span className="spinner" aria-hidden="true" />}
                      {sizeText(size)}
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        </section>
      </div>
    </main>
  );
}
