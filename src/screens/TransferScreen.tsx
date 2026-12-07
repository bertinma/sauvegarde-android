import { useState } from "react";
import type { Progress } from "../api";
import { formatBytes, formatDuration } from "../format";
import { fr } from "../i18n/fr";
import { progressRatio } from "../state/copy";

const t = fr.transfer;

type Props = {
  progress: Progress | null;
  paused: boolean;
  onCancel: () => void;
};

function shortRemote(remote: string): string {
  return remote.replace(/^\/sdcard\//, "").replace(/^\/storage\/[^/]+\//, "");
}

export function TransferScreen({ progress, paused, onCancel }: Props) {
  const [confirming, setConfirming] = useState(false);
  const ratio = progressRatio(progress);

  return (
    <main className="screen transfer">
      <h1>{t.title}</h1>

      {paused && (
        <div className="callout callout-warn" role="status">
          <p className="status">
            <span className="spinner" aria-hidden="true" /> {t.paused}
          </p>
        </div>
      )}

      <div
        className="progress progress-big"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(ratio * 100)}
      >
        <div className="progress-fill" style={{ width: `${ratio * 100}%` }} />
      </div>

      {progress ? (
        <>
          <p className="transfer-bytes">
            {t.bytes(formatBytes(progress.bytesDone), formatBytes(progress.bytesTotal))}
          </p>
          <p className="muted">
            {t.files(progress.filesDone, progress.filesTotal)}
            {!paused && progress.bytesPerSec > 0 && <> · {t.rate(formatBytes(progress.bytesPerSec))}</>}
          </p>
          {!paused && <p>{progress.etaSecs !== null ? t.eta(formatDuration(progress.etaSecs)) : t.etaUnknown}</p>}
          {progress.currentFile && (
            <p className="transfer-current">
              <span className="muted">{t.current}</span>
              <span className="transfer-file">{shortRemote(progress.currentFile)}</span>
            </p>
          )}
        </>
      ) : (
        <p className="status">
          <span className="spinner" aria-hidden="true" /> {t.starting}
        </p>
      )}

      <p className="muted transfer-note">{t.keepPlugged}</p>

      {confirming ? (
        <div className="callout" role="alertdialog" aria-labelledby="confirm-cancel">
          <p id="confirm-cancel">{t.confirmCancel}</p>
          <div className="actions">
            <button type="button" className="btn btn-danger" onClick={onCancel}>
              {t.confirmYes}
            </button>
            <button type="button" className="btn" autoFocus onClick={() => setConfirming(false)}>
              {t.confirmNo}
            </button>
          </div>
        </div>
      ) : (
        <div className="actions">
          <button type="button" className="btn" onClick={() => setConfirming(true)}>
            {t.cancel}
          </button>
        </div>
      )}
    </main>
  );
}
