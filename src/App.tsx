import { useEffect, useMemo, useReducer, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  api,
  CATEGORY_ORDER,
  onCopyEvent,
  onCopyFinished,
  onDevicesChanged,
  onScanProgress,
  onWatchError,
  type CategoryId,
  type CopyReport,
  type DeviceSnapshot,
  type Os,
  type PreparedBackup,
  type RemoteEntry,
  type Selection,
} from "./api";
import { errorMessage } from "./errors";
import { fr } from "./i18n/fr";
import { BrowseScreen } from "./screens/BrowseScreen";
import { DestinationPanel } from "./screens/DestinationPanel";
import { DoneScreen } from "./screens/DoneScreen";
import { GuideScreen } from "./screens/GuideScreen";
import { HomeScreen, type Sizes } from "./screens/HomeScreen";
import { NotCoveredScreen } from "./screens/NotCoveredScreen";
import { PhoneNameDialog } from "./screens/PhoneNameDialog";
import { RecapScreen } from "./screens/RecapScreen";
import { SetupScreen } from "./screens/SetupScreen";
import { TransferScreen } from "./screens/TransferScreen";
import { UpdateBanner } from "./screens/UpdateBanner";
import { connectionView } from "./state/connection";
import { copyReducer, INITIAL_COPY } from "./state/copy";
import { destinationStatus, selectedEstimate, useDestination } from "./state/destination";

type Phase = "loading" | "setup" | "running";
type Screen = "home" | "browse" | "not-covered" | "recap" | "transfer" | "done";
type From = "home" | "browse";

/** Où en est « Parcourir » pour un téléphone : dossier ouvert et éléments choisis (par chemin). */
type Browse = { serial: string; path: string; selected: ReadonlyMap<string, RemoteEntry> };
const NOTHING_SELECTED: ReadonlyMap<string, RemoteEntry> = new Map();

/** Suit les téléphones vus par adb, et depuis quand on attend sans téléphone. */
function useDevices(enabled: boolean) {
  const [devices, setDevices] = useState<DeviceSnapshot[]>([]);
  const [waitingSince, setWaitingSince] = useState(() => Date.now());
  const [now, setNow] = useState(() => Date.now());
  const [watchError, setWatchError] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled) return;
    const unlisten = [
      onDevicesChanged((list) => {
        setDevices(list);
        setWatchError(null);
        if (list.length > 0) setWaitingSince(Date.now());
      }),
      onWatchError((e) => setWatchError(errorMessage(e))),
    ];
    api
      .startWatch()
      .then(() => api.currentDevices())
      .then(setDevices)
      .catch((e) => setWatchError(errorMessage(e)));
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => {
      clearInterval(timer);
      unlisten.forEach((u) => void u.then((f) => f()));
    };
  }, [enabled]);

  const waitingMs = devices.length === 0 ? now - waitingSince : 0;
  return { devices, waitingMs, watchError };
}

export default function App() {
  const [phase, setPhase] = useState<Phase>("loading");
  const [os, setOs] = useState<Os>("macos");
  const [screen, setScreen] = useState<Screen>("home");
  const [sizes, setSizes] = useState<Record<string, Sizes>>({});
  const [selected, setSelected] = useState<Set<CategoryId>>(() => new Set(CATEGORY_ORDER));
  const { devices, waitingMs, watchError } = useDevices(phase === "running");

  useEffect(() => {
    api.platform().then(setOs).catch(() => {});
    api
      .setupStatus()
      .then((s) => setPhase(s.installed ? "running" : "setup"))
      .catch(() => setPhase("setup"));
  }, []);

  const view = useMemo(() => connectionView(devices, waitingMs, os), [devices, waitingMs, os]);
  const readySerial = view.kind === "ready" ? view.device.serial : null;
  const readyInfo = view.kind === "ready" ? view.device.info : null;

  const destination = useDestination(readySerial);
  const [askName, setAskName] = useState<Selection | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [prepError, setPrepError] = useState<string | null>(null);
  const [prepared, setPrepared] = useState<{ result: PreparedBackup; dest: string; serial: string } | null>(null);
  const [copy, dispatchCopy] = useReducer(copyReducer, INITIAL_COPY);
  const [report, setReport] = useState<CopyReport | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [retrying, setRetrying] = useState(false);
  const [from, setFrom] = useState<From>("home");
  const [browse, setBrowse] = useState<Browse | null>(null);
  // Un autre téléphone repart de zéro ; le même, rebranché, retrouve sa sélection.
  const browsing = browse && browse.serial === readySerial ? browse : null;
  const browsePath = browsing?.path ?? "/sdcard";
  const browseSelected = browsing?.selected ?? NOTHING_SELECTED;

  // Événements du moteur de copie.
  useEffect(() => {
    if (phase !== "running") return;
    const unlisten = [
      onCopyEvent(dispatchCopy),
      onCopyFinished((r) => {
        setReport(r);
        setScreen("done");
      }),
    ];
    return () => unlisten.forEach((u) => void u.then((f) => f()));
  }, [phase]);

  // Tailles des catégories : une analyse par téléphone prêt.
  useEffect(() => {
    if (!readySerial) return;
    const unlisten = onScanProgress(({ serial, ...size }) =>
      setSizes((all) => ({ ...all, [serial]: { ...all[serial], [size.id]: size } })),
    );
    api.scanCategories(readySerial).catch((e) => console.warn("analyse interrompue", e));
    return () => void unlisten.then((f) => f());
  }, [readySerial]);

  async function prepare(serial: string, dest: string, selection: Selection) {
    setPreparing(true);
    try {
      const result = await api.prepareBackup(serial, dest, selection);
      setPrepared({ result, dest, serial });
      setScreen("recap");
    } catch (e) {
      setPrepError(errorMessage(e));
    } finally {
      setPreparing(false);
    }
  }

  /** Destination → nom du téléphone (une seule fois) → préparation → récapitulatif. */
  async function backup(selection: Selection, origin: From) {
    if (!readySerial || preparing) return;
    setPrepError(null);
    setFrom(origin);
    let dest = destination.path ?? (await destination.choose());
    if (!dest) return;
    let info = await destination.refresh(dest);
    if (!info || !info.writable) {
      // Dossier inaccessible ou en lecture seule : en choisir un autre.
      dest = await destination.choose();
      if (!dest) return;
      info = await destination.refresh(dest);
      if (!info || !info.writable) return;
    }
    if (!info.phoneFolder) {
      setAskName(selection);
      return;
    }
    await prepare(readySerial, dest, selection);
  }

  async function confirmName(name: string) {
    const selection = askName;
    setAskName(null);
    const dest = destination.path;
    if (!selection || !dest || !readySerial) return;
    try {
      await api.setPhoneName(dest, readySerial, name);
      void destination.refresh(dest);
    } catch (e) {
      setPrepError(errorMessage(e));
      return;
    }
    await prepare(readySerial, dest, selection);
  }

  async function startCopy() {
    setActionError(null);
    dispatchCopy({ type: "reset" });
    // D'abord l'écran : une petite copie peut finir avant la réponse de start_backup.
    setScreen("transfer");
    try {
      await api.startBackup();
      // Copie lancée : la sélection de « Parcourir » a servi.
      if (from === "browse") updateBrowse({ selected: NOTHING_SELECTED });
    } catch (e) {
      setActionError(errorMessage(e));
      setScreen("recap");
    }
  }

  async function retryFailed() {
    if (!prepared) return;
    setActionError(null);
    setRetrying(true);
    try {
      const result = await api.retryFailed(prepared.serial, prepared.dest);
      setPrepared({ ...prepared, result });
      setScreen("recap");
    } catch (e) {
      setActionError(errorMessage(e));
    } finally {
      setRetrying(false);
    }
  }

  function updateBrowse(change: Partial<Omit<Browse, "serial">>) {
    if (!readySerial) return;
    setBrowse((b) => {
      const same = b?.serial === readySerial;
      return {
        serial: readySerial,
        path: same ? b.path : "/sdcard",
        selected: same ? b.selected : NOTHING_SELECTED,
        ...change,
      };
    });
  }

  /** Choisir un dossier remplace ce qui était choisi à l'intérieur : il le contient déjà. */
  function selectEntries(entries: RemoteEntry[], on: boolean) {
    const next = new Map(browseSelected);
    for (const e of entries) {
      if (!on) next.delete(e.path);
      else {
        next.set(e.path, e);
        if (e.kind === "dir") for (const p of [...next.keys()]) if (p.startsWith(`${e.path}/`)) next.delete(p);
      }
    }
    updateBrowse({ selected: next });
  }

  function goTo(next: Screen) {
    setPrepError(null);
    setActionError(null);
    setScreen(next);
  }

  function toggle(id: CategoryId) {
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  const currentSizes = readySerial ? (sizes[readySerial] ?? {}) : {};
  const destStatus = destinationStatus(
    destination.path,
    destination.info,
    destination.error,
    selectedEstimate(currentSizes, selected),
  );

  let content = null;
  if (phase === "setup") content = <SetupScreen onInstalled={() => setPhase("running")} />;
  else if (phase === "running") {
    // Pendant la copie et à la fin, on reste sur ces écrans même si le téléphone est débranché.
    if (screen === "transfer")
      content = (
        <TransferScreen progress={copy.progress} paused={copy.paused} onCancel={() => void api.cancelBackup()} />
      );
    else if (screen === "done" && report)
      content = (
        <DoneScreen
          report={report}
          onRetry={report.failed.length > 0 && prepared ? () => void retryFailed() : undefined}
          retrying={retrying}
          error={actionError}
          onOpen={() => void revealItemInDir(report.phoneRoot).catch((e) => setActionError(errorMessage(e)))}
          onHome={() => {
            setActionError(null);
            setScreen("home");
          }}
        />
      );
    else if (screen === "not-covered") content = <NotCoveredScreen onBack={() => setScreen("home")} />;
    else if (readySerial && readyInfo && screen === "recap" && prepared?.serial === readySerial)
      content = (
        <RecapScreen
          prepared={prepared.result}
          destination={prepared.dest}
          error={actionError}
          onStart={() => void startCopy()}
          onBack={() => goTo(from)}
        />
      );
    else if (readySerial && readyInfo && screen === "browse")
      content = (
        <BrowseScreen
          serial={readySerial}
          sdCards={readyInfo.sdCards}
          path={browsePath}
          onNavigate={(path) => updateBrowse({ path })}
          selected={browseSelected}
          onSelect={selectEntries}
          onClear={() => updateBrowse({ selected: NOTHING_SELECTED })}
          onCopy={() => void backup({ kind: "paths", paths: [...browseSelected.keys()] }, "browse")}
          onBack={() => goTo("home")}
          busy={preparing}
          error={prepError}
        />
      );
    else if (readySerial && readyInfo)
      content = (
        <HomeScreen
          info={readyInfo}
          sizes={currentSizes}
          selected={selected}
          onToggle={toggle}
          onBackup={() =>
            void backup({ kind: "categories", ids: CATEGORY_ORDER.filter((id) => selected.has(id)) }, "home")
          }
          onBrowse={() => goTo("browse")}
          onShowNotCovered={() => setScreen("not-covered")}
          busy={preparing}
          error={prepError}
          destination={
            <DestinationPanel
              path={destination.path}
              status={destStatus}
              onChoose={() => void destination.choose()}
            />
          }
        />
      );
    else content = <GuideScreen view={view} watchError={watchError} />;
  }

  return (
    <>
      <header className="app-bar">{fr.appName}</header>
      <UpdateBanner busy={screen === "transfer"} />
      {content}
      {askName && readyInfo && (
        <PhoneNameDialog
          defaultName={readyInfo.displayName}
          onConfirm={(name) => void confirmName(name)}
          onCancel={() => setAskName(null)}
        />
      )}
    </>
  );
}
