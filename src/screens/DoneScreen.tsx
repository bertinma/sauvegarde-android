import type { CopyReport } from "../api";
import { errorMessage } from "../errors";
import { formatBytes } from "../format";
import { fr } from "../i18n/fr";
import { DisableDebugging } from "../illustrations/DisableDebugging";

const t = fr.done;

type Props = {
  report: CopyReport;
  /** Absent quand il n'y a rien à réessayer. */
  onRetry?: () => void;
  retrying: boolean;
  error: string | null;
  onOpen: () => void;
  onHome: () => void;
};

function shortRemote(remote: string): string {
  return remote.replace(/^\/sdcard\//, "");
}

export function DoneScreen({ report, onRetry, retrying, error, onOpen, onHome }: Props) {
  const title = report.stopped ? t.titleStopped : report.cancelled ? t.titleCancelled : t.title;
  const failed = report.failed;

  return (
    <main className="screen screen-wide done">
      <div className="guide">
        <div>
          <h1>{title}</h1>
          {report.stopped && (
            <p className="error" role="alert">
              {errorMessage({ code: report.stopped, detail: "" })}
            </p>
          )}

          {(report.cancelled || report.stopped) && <p>{t.resumeHint}</p>}

          <ul className="done-summary">
            <li>
              <span className="mark mark-ok" aria-hidden="true">✓</span>
              {t.copied(report.copiedFiles, formatBytes(report.copiedBytes))}
            </li>
            {report.alreadyPresent > 0 && (
              <li>
                <span className="mark mark-same" aria-hidden="true">=</span>
                {t.alreadyThere(report.alreadyPresent)}
              </li>
            )}
            {failed.length > 0 && (
              <li>
                <span className="mark mark-bad" aria-hidden="true">✗</span>
                <details className="done-failed">
                  <summary>
                    {t.failed(failed.length)} · <span className="link">{t.failedList}</span>
                  </summary>
                  <ul>
                    {failed.map((f) => (
                      <li key={f.remote}>
                        <span className="done-file">{shortRemote(f.remote)}</span>
                        <span className="muted">{errorMessage({ code: f.reason, detail: "" })}</span>
                      </li>
                    ))}
                  </ul>
                </details>
              </li>
            )}
          </ul>

          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}

          <div className="actions">
            <button type="button" className="btn btn-primary" onClick={onOpen}>
              {t.open}
            </button>
            {onRetry && (
              <button type="button" className="btn" disabled={retrying} onClick={onRetry}>
                {retrying ? fr.destination.preparing : t.retry}
              </button>
            )}
            <button type="button" className="link" onClick={onHome}>
              {t.home}
            </button>
          </div>

          <div className="callout done-reminder">
            <p className="callout-title">{t.debugTitle}</p>
            <p>{t.debugText}</p>
          </div>
        </div>
        <div className="guide-art">
          <DisableDebugging />
        </div>
      </div>
    </main>
  );
}
