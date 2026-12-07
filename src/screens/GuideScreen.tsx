import { useEffect, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { fr } from "../i18n/fr";
import type { ConnectionView } from "../state/connection";
import { AboutPhone } from "../illustrations/AboutPhone";
import { AllowDialog } from "../illustrations/AllowDialog";
import { BuildNumber } from "../illustrations/BuildNumber";
import { DevOptions } from "../illustrations/DevOptions";
import { UsbCable } from "../illustrations/UsbCable";

const DRIVER_URL = "https://developer.android.com/studio/run/oem-usb";
const ILLUSTRATIONS = [AboutPhone, BuildNumber, DevOptions, UsbCable, AllowDialog];
const t = fr.guide;

function Layout({ art, children }: { art: ReactNode; children: ReactNode }) {
  return (
    <main className="screen screen-wide">
      <div className="guide">
        <div className="guide-text">{children}</div>
        <div className="guide-art">{art}</div>
      </div>
    </main>
  );
}

/** Texte d'état en direct, pour les étapes 4 et 5 du guide. */
function liveStatus(view: ConnectionView): string {
  switch (view.kind) {
    case "unauthorized":
      return t.unauthorizedMissing;
    case "offline":
      return t.offlineText;
    case "several":
      return t.severalText;
    case "no-permissions":
      return t.noPermissionsText;
    default:
      return t.waitingStatus;
  }
}

function Steps({ view, onClose }: { view: ConnectionView; onClose: () => void }) {
  const [step, setStep] = useState(0);
  const last = t.steps.length - 1;
  // Le téléphone demande l'autorisation : on passe à la dernière étape.
  useEffect(() => {
    if (view.kind === "unauthorized" && step >= 3) setStep(last);
  }, [view.kind, step, last]);

  const s = t.steps[step];
  const Art = ILLUSTRATIONS[step];
  return (
    <Layout art={<Art />}>
      <p className="muted step-count">{t.stepOf(step + 1, t.steps.length)}</p>
      <h1>{s.title}</h1>
      <p className="lead">{s.text}</p>
      {"variants" in s && s.variants && (
        <div className="callout">
          <p className="callout-title">{s.variantsTitle}</p>
          <ul>
            {s.variants.map((v) => (
              <li key={v}>{v}</li>
            ))}
          </ul>
        </div>
      )}
      {step >= 3 && (
        <p className="status" aria-live="polite">
          <span className="spinner" aria-hidden="true" /> {liveStatus(view)}
        </p>
      )}
      <div className="actions">
        {step > 0 && (
          <button type="button" className="btn" onClick={() => setStep(step - 1)}>
            {t.previous}
          </button>
        )}
        {step < last && (
          <button type="button" className="btn btn-primary" onClick={() => setStep(step + 1)}>
            {t.next}
          </button>
        )}
        <button type="button" className="link" onClick={onClose}>
          {t.close}
        </button>
      </div>
    </Layout>
  );
}

export function GuideScreen({ view, watchError }: { view: ConnectionView; watchError: string | null }) {
  const [showSteps, setShowSteps] = useState(false);
  if (showSteps) return <Steps view={view} onClose={() => setShowSteps(false)} />;

  const error = watchError && (
    <p className="error" role="alert">
      {watchError}
    </p>
  );

  switch (view.kind) {
    case "unauthorized":
      return (
        <Layout art={<AllowDialog />}>
          <h1>{t.unauthorizedTitle}</h1>
          <p className="lead">{t.unauthorizedText}</p>
          <p className="muted">{t.unauthorizedMissing}</p>
        </Layout>
      );
    case "offline":
    case "no-permissions":
    case "several": {
      const [title, text] =
        view.kind === "offline"
          ? [t.offlineTitle, t.offlineText]
          : view.kind === "several"
            ? [t.severalTitle, t.severalText]
            : [t.noPermissionsTitle, t.noPermissionsText];
      return (
        <Layout art={<UsbCable />}>
          <h1>{title}</h1>
          <p className="lead">{text}</p>
          {error}
        </Layout>
      );
    }
    default:
      return (
        <Layout art={<UsbCable />}>
          <h1>{t.waitingTitle}</h1>
          <p className="lead">{t.waitingText}</p>
          <p className="status" aria-live="polite">
            <span className="spinner" aria-hidden="true" /> {t.waitingStatus}
          </p>
          {error}
          {view.kind === "waiting" && view.showGuideHint ? (
            <div className="callout">
              <p>{t.hint}</p>
              <button type="button" className="btn btn-primary" onClick={() => setShowSteps(true)}>
                {t.hintButton}
              </button>
            </div>
          ) : (
            <p>
              <button type="button" className="link" onClick={() => setShowSteps(true)}>
                {t.openGuide}
              </button>
            </p>
          )}
          {view.kind === "waiting" && view.showDriverHelp && (
            <div className="callout">
              <p className="callout-title">{t.driverTitle}</p>
              <p>{t.driverText}</p>
              <button type="button" className="link" onClick={() => openUrl(DRIVER_URL)}>
                {t.driverLink}
              </button>
            </div>
          )}
        </Layout>
      );
  }
}
