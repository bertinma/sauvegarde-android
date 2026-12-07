import { formatBytes } from "../format";
import { FolderIcon } from "../icons";
import { fr } from "../i18n/fr";
import type { DestinationStatus } from "../state/destination";

const t = fr.destination;

type Props = {
  path: string | null;
  status: DestinationStatus;
  onChoose: () => void;
};

/** Dernier dossier du chemin, pour l'afficher en gros. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

function StatusLine({ status }: { status: DestinationStatus }) {
  switch (status.kind) {
    case "none":
      return null;
    case "loading":
      return (
        <p className="destination-status muted">
          <span className="spinner" aria-hidden="true" /> {t.loading}
        </p>
      );
    case "error":
      return (
        <p className="destination-status">
          <span className="mark mark-bad" aria-hidden="true">✗</span> {status.message}
        </p>
      );
    case "read-only":
      return (
        <p className="destination-status">
          <span className="mark mark-bad" aria-hidden="true">✗</span> {t.readOnly}
        </p>
      );
    case "ok":
    case "maybe-short":
      return (
        <>
          {status.kind === "ok" ? (
            <p className="destination-status">
              <span className="mark mark-ok" aria-hidden="true">✓</span> {t.free(formatBytes(status.free))}
            </p>
          ) : (
            <p className="destination-status">
              <span className="mark mark-warn" aria-hidden="true">!</span>{" "}
              {t.maybeShort(formatBytes(status.free), formatBytes(status.estimate))}
            </p>
          )}
          {status.fat && <p className="destination-note muted">{t.fat}</p>}
        </>
      );
  }
}

export function DestinationPanel({ path, status, onChoose }: Props) {
  return (
    <section className="destination" aria-labelledby="destination-title">
      <h2 id="destination-title" className="destination-title">
        {t.title}
      </h2>
      {path ? (
        <div className="destination-row">
          <FolderIcon />
          <div className="destination-path">
            <span className="destination-name">{folderName(path)}</span>
            <span className="muted destination-full">{path}</span>
            <button type="button" className="btn btn-small destination-change" onClick={onChoose}>
              {t.change}
            </button>
          </div>
        </div>
      ) : (
        <>
          <p className="muted">{t.none}</p>
          <button type="button" className="btn btn-small" onClick={onChoose}>
            {t.choose}
          </button>
        </>
      )}
      <StatusLine status={status} />
    </section>
  );
}
