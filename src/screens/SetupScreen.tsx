import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, onSetupProgress, type SetupProgress } from "../api";
import { errorMessage } from "../errors";
import { formatBytes } from "../format";
import { fr } from "../i18n/fr";

const TERMS_URL = "https://developer.android.com/studio/terms";

function progressLabel(p: SetupProgress): string {
  if (p.phase === "verify") return fr.setup.verifying;
  if (p.phase === "extract") return fr.setup.extracting;
  return fr.setup.downloading(formatBytes(p.downloaded), p.total ? formatBytes(p.total) : null);
}

export function SetupScreen({ onInstalled }: { onInstalled: () => void }) {
  const [accepted, setAccepted] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<SetupProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const unlisten = onSetupProgress(setProgress);
    return () => void unlisten.then((f) => f());
  }, []);

  async function install() {
    setBusy(true);
    setError(null);
    setProgress(null);
    try {
      await api.installTools(accepted);
      onInstalled();
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  const percent =
    progress?.phase === "download" && progress.total
      ? Math.round((progress.downloaded / progress.total) * 100)
      : null;

  return (
    <main className="screen">
      <h1>{fr.setup.title}</h1>
      <p className="lead">{fr.setup.intro}</p>
      <p>
        <button type="button" className="link" onClick={() => openUrl(TERMS_URL)}>
          {fr.setup.termsLink}
        </button>
      </p>

      <label className="check">
        <input
          type="checkbox"
          checked={accepted}
          disabled={busy}
          onChange={(e) => setAccepted(e.target.checked)}
        />
        {fr.setup.accept}
      </label>

      {busy ? (
        <div aria-live="polite">
          <div
            className={percent === null ? "progress progress-indeterminate" : "progress"}
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent ?? undefined}
          >
            <div className="progress-fill" style={percent === null ? undefined : { width: `${percent}%` }} />
          </div>
          <p className="muted">{progress ? progressLabel(progress) : fr.setup.downloading(formatBytes(0), null)}</p>
        </div>
      ) : (
        <div>
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          <button type="button" className="btn btn-primary" disabled={!accepted} onClick={install}>
            {error ? fr.setup.retry : fr.setup.download}
          </button>
        </div>
      )}
    </main>
  );
}
