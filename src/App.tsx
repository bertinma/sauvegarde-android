import { useEffect, useMemo, useState } from "react";
import {
  api,
  CATEGORY_ORDER,
  onDevicesChanged,
  onScanProgress,
  onWatchError,
  type CategoryId,
  type DeviceSnapshot,
  type Os,
} from "./api";
import { errorMessage } from "./errors";
import { fr } from "./i18n/fr";
import { GuideScreen } from "./screens/GuideScreen";
import { HomeScreen, type Sizes } from "./screens/HomeScreen";
import { NotCoveredScreen } from "./screens/NotCoveredScreen";
import { SetupScreen } from "./screens/SetupScreen";
import { connectionView } from "./state/connection";

type Phase = "loading" | "setup" | "running";
type Screen = "home" | "not-covered";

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

  // Tailles des catégories : une analyse par téléphone prêt.
  useEffect(() => {
    if (!readySerial) return;
    const unlisten = onScanProgress(({ serial, ...size }) =>
      setSizes((all) => ({ ...all, [serial]: { ...all[serial], [size.id]: size } })),
    );
    api.scanCategories(readySerial).catch((e) => console.warn("analyse interrompue", e));
    return () => void unlisten.then((f) => f());
  }, [readySerial]);

  function toggle(id: CategoryId) {
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  let content = null;
  if (phase === "setup") content = <SetupScreen onInstalled={() => setPhase("running")} />;
  else if (phase === "running") {
    if (screen === "not-covered") content = <NotCoveredScreen onBack={() => setScreen("home")} />;
    else if (view.kind === "ready" && view.device.info)
      content = (
        <HomeScreen
          info={view.device.info}
          sizes={sizes[view.device.serial] ?? {}}
          selected={selected}
          onToggle={toggle}
          onBackup={() => {}}
          onBrowse={() => {}}
          onShowNotCovered={() => setScreen("not-covered")}
        />
      );
    else content = <GuideScreen view={view} watchError={watchError} />;
  }

  return (
    <>
      <header className="app-bar">{fr.appName}</header>
      {content}
    </>
  );
}
