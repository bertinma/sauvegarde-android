import type { DeviceSnapshot, Os } from "../api";

export type ConnectionView =
  | { kind: "waiting"; showGuideHint: boolean; showDriverHelp: boolean }
  | { kind: "unauthorized" }
  | { kind: "offline" }
  | { kind: "no-permissions" }
  | { kind: "several" }
  | { kind: "ready"; device: DeviceSnapshot };

/** Délai sans téléphone avant de proposer de l'aide. */
export const HELP_AFTER_MS = 30000;

/** Ce que l'écran de connexion doit montrer, d'après les appareils vus par adb. */
export function connectionView(devices: DeviceSnapshot[], waitingMs: number, os: Os): ConnectionView {
  const ready = devices.filter((d) => d.state === "device" && d.info !== null);
  if (ready.length > 1) return { kind: "several" };
  if (ready.length === 1) return { kind: "ready", device: ready[0] };
  for (const kind of ["unauthorized", "offline", "no-permissions"] as const) {
    if (devices.some((d) => d.state === kind)) return { kind };
  }
  const busy = devices.some((d) => d.state === "connecting" || d.state === "device");
  const late = !busy && waitingMs >= HELP_AFTER_MS;
  return { kind: "waiting", showGuideHint: late, showDriverHelp: late && os === "windows" };
}
