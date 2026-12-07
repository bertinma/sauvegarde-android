import type { PreparedBackup } from "../api";
import { formatBytes } from "../format";
import { fr } from "../i18n/fr";

const t = fr.recap;
const SHOWN_REJECTED = 8;

type Props = {
  prepared: PreparedBackup;
  destination: string;
  onStart: () => void;
  onBack: () => void;
  error?: string | null;
};

/** Chemin lisible : « DCIM/Camera/IMG_1.jpg » plutôt que « /sdcard/DCIM/… ». */
function shortRemote(remote: string): string {
  return remote.replace(/^\/sdcard\//, "");
}

export function RecapScreen({ prepared, destination, onStart, onBack, error = null }: Props) {
  const { preflight, rejected } = prepared;
  const sep = destination.includes("\\") ? "\\" : "/";
  const target = `${destination.replace(/[\\/]+$/, "")}${sep}${prepared.phoneFolder}`;
  const nothing = prepared.toCopyFiles === 0;
  const fatRejected = rejected.filter((r) => r.reason === "too-big-for-fat");

  return (
    <main className="screen recap">
      <h1>{t.title}</h1>
      {nothing ? (
        <p className="lead">{t.nothingToDo}</p>
      ) : (
        <p className="lead recap-count">{t.toCopy(prepared.toCopyFiles, formatBytes(prepared.toCopyBytes))}</p>
      )}
      {prepared.skippedFiles > 0 && <p className="muted">{t.alreadyThere(prepared.skippedFiles)}</p>}

      <p className="recap-target">
        <span className="muted">{t.into}</span>
        <span className="recap-path">{target}</span>
      </p>

      {!nothing && !preflight.enoughSpace && (
        <p className="error" role="alert">
          {t.notEnough(formatBytes(preflight.needed), formatBytes(preflight.available))}
        </p>
      )}

      {fatRejected.length > 0 && (
        <div className="callout">
          <p className="callout-title">{t.fatTitle(fatRejected.length)}</p>
          <ul>
            {fatRejected.slice(0, SHOWN_REJECTED).map((r) => (
              <li key={r.remote}>{shortRemote(r.remote)}</li>
            ))}
            {fatRejected.length > SHOWN_REJECTED && <li>…</li>}
          </ul>
        </div>
      )}

      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}

      <div className="actions">
        {!nothing && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={!preflight.enoughSpace}
            onClick={onStart}
          >
            {t.start}
          </button>
        )}
        <button type="button" className="btn" onClick={onBack}>
          {t.back}
        </button>
      </div>
    </main>
  );
}
