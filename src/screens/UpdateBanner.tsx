import { useEffect, useRef, useState } from "react";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { fr } from "../i18n/fr";
import { downloadStep, findUpdate, NOT_STARTED, percent, type Download } from "../state/update";

const t = fr.update;

type Status = "available" | "downloading" | "restarting" | "ready" | "failed";

/**
 * Bandeau « Une nouvelle version est disponible ». La recherche se fait une fois, au démarrage.
 * Pendant une copie, le bandeau se cache et l'application ne redémarre pas : si le
 * téléchargement finit à ce moment-là, la mise à jour attend un clic sur « Redémarrer ».
 */
export function UpdateBanner({ busy }: { busy: boolean }) {
  const [update, setUpdate] = useState<Update | null>(null);
  const [status, setStatus] = useState<Status>("available");
  const [progress, setProgress] = useState<Download>(NOT_STARTED);
  const [dismissed, setDismissed] = useState(false);
  const busyRef = useRef(busy);
  useEffect(() => {
    busyRef.current = busy;
  }, [busy]);

  useEffect(() => {
    let alive = true;
    void findUpdate(check).then((u) => alive && setUpdate(u));
    return () => {
      alive = false;
    };
  }, []);

  async function restart(u: Update) {
    setStatus("restarting");
    try {
      await u.install(); // Sous Windows, l'installateur prend la main et ferme l'application.
      await relaunch();
    } catch (e) {
      console.warn("installation de la mise à jour impossible", e);
      setStatus("failed");
    }
  }

  async function download(u: Update) {
    setStatus("downloading");
    setProgress(NOT_STARTED);
    try {
      await u.download((event) => setProgress((p) => downloadStep(p, event)));
    } catch (e) {
      console.warn("téléchargement de la mise à jour impossible", e);
      setStatus("failed");
      return;
    }
    if (busyRef.current) setStatus("ready");
    else await restart(u);
  }

  if (!update || dismissed || busy) return null;

  let text: string;
  let actions = null;
  if (status === "available") {
    text = t.available;
    actions = (
      <>
        <button type="button" className="btn btn-primary btn-small" onClick={() => void download(update)}>
          {t.install}
        </button>
        <button type="button" className="link" onClick={() => setDismissed(true)}>
          {t.later}
        </button>
      </>
    );
  } else if (status === "downloading") text = t.downloading(percent(progress));
  else if (status === "restarting") text = t.ready;
  else if (status === "ready") {
    text = t.readyWaiting;
    actions = (
      <button type="button" className="btn btn-primary btn-small" onClick={() => void restart(update)}>
        {t.restart}
      </button>
    );
  } else {
    text = t.failed;
    actions = (
      <>
        <button type="button" className="btn btn-small" onClick={() => void download(update)}>
          {t.retry}
        </button>
        <button type="button" className="link" onClick={() => setDismissed(true)}>
          {t.later}
        </button>
      </>
    );
  }

  return (
    <div className="update-banner" role="status">
      <p>
        {(status === "downloading" || status === "restarting") && <span className="spinner" aria-hidden="true" />}{" "}
        {text}
      </p>
      {actions && <div className="update-actions">{actions}</div>}
    </div>
  );
}
