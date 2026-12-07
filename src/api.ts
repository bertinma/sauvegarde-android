// Types partagés avec le Rust et appels aux commandes Tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppError } from "./errors";

export type Os = "macos" | "windows" | "linux";

export type SetupProgress = {
  phase: "download" | "verify" | "extract";
  downloaded: number;
  total: number | null;
};

export type DeviceState = "device" | "unauthorized" | "offline" | "no-permissions" | "connecting" | { other: string };

export type DeviceInfo = {
  serial: string;
  manufacturer: string;
  model: string;
  androidVersion: string;
  displayName: string;
  storageTotal: number;
  storageFree: number;
  sdCards: string[];
};

export type DeviceSnapshot = { serial: string; state: DeviceState; info: DeviceInfo | null };

export type CategoryId = "photos" | "whatsapp" | "documents" | "downloads" | "music" | "sd-card" | "other";
export const CATEGORY_ORDER: CategoryId[] = ["photos", "whatsapp", "documents", "downloads", "music", "sd-card", "other"];

export type CategorySize = { id: CategoryId; files: number; bytes: number; done: boolean };
export type ScanEvent = CategorySize & { serial: string };

export const api = {
  setupStatus: () => invoke<{ installed: boolean }>("setup_status"),
  installTools: (acceptTerms: boolean) => invoke<void>("install_tools", { acceptTerms }),
  platform: () => invoke<Os>("platform"),
  startWatch: () => invoke<void>("start_watch"),
  currentDevices: () => invoke<DeviceSnapshot[]>("current_devices"),
  scanCategories: (serial: string) => invoke<void>("scan_categories", { serial }),
};

const on =
  <T,>(event: string) =>
  (cb: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (e) => cb(e.payload));

export const onSetupProgress = on<SetupProgress>("setup-progress");
export const onDevicesChanged = on<DeviceSnapshot[]>("devices-changed");
export const onScanProgress = on<ScanEvent>("scan-progress");
export const onWatchError = on<AppError>("watch-error");
