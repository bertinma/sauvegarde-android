// Types partagés avec le Rust et appels aux commandes Tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppError } from "./errors";
import type { ErrorCode } from "./i18n/fr";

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

export type EntryKind = "file" | "dir" | "symlink" | "other";
export type RemoteEntry = { path: string; name: string; kind: EntryKind; size: number; mtime: number };

export type FsKind = "fat" | "ex-fat" | "ntfs" | "apfs" | "hfs-plus" | { other: string };
export type DestinationInfo = { free: number; fsKind: FsKind; phoneFolder: string | null; writable: boolean };
export type Selection = { kind: "categories"; ids: CategoryId[] } | { kind: "paths"; paths: string[] };
export type Rejected = { remote: string; reason: ErrorCode };
export type Preflight = { needed: number; available: number; enoughSpace: boolean; tooBigForFat: string[] };
export type PreparedBackup = {
  toCopyFiles: number;
  toCopyBytes: number;
  skippedFiles: number;
  skippedBytes: number;
  rejected: Rejected[];
  preflight: Preflight;
  phoneFolder: string;
};

export type Progress = {
  bytesDone: number;
  bytesTotal: number;
  filesDone: number;
  filesTotal: number;
  currentFile: string;
  bytesPerSec: number;
  etaSecs: number | null;
};
export type EngineEvent = ({ type: "progress" } & Progress) | { type: "paused" } | { type: "resumed" };
export type FailedFile = { remote: string; reason: ErrorCode };
export type CopyReport = {
  copiedFiles: number;
  copiedBytes: number;
  alreadyPresent: number;
  failed: FailedFile[];
  cancelled: boolean;
  stopped: ErrorCode | null;
  phoneRoot: string;
};

export const api = {
  setupStatus: () => invoke<{ installed: boolean }>("setup_status"),
  installTools: (acceptTerms: boolean) => invoke<void>("install_tools", { acceptTerms }),
  platform: () => invoke<Os>("platform"),
  startWatch: () => invoke<void>("start_watch"),
  currentDevices: () => invoke<DeviceSnapshot[]>("current_devices"),
  scanCategories: (serial: string) => invoke<void>("scan_categories", { serial }),
  listDir: (serial: string, path: string) => invoke<RemoteEntry[]>("list_dir", { serial, path }),
  getThumbnail: (serial: string, entry: RemoteEntry) => invoke<string>("get_thumbnail", { serial, entry }),
  destinationInfo: (dest: string, serial: string) => invoke<DestinationInfo>("destination_info", { dest, serial }),
  setPhoneName: (dest: string, serial: string, name: string) =>
    invoke<string>("set_phone_name", { dest, serial, name }),
  prepareBackup: (serial: string, dest: string, selection: Selection) =>
    invoke<PreparedBackup>("prepare_backup", { serial, dest, selection }),
  startBackup: () => invoke<void>("start_backup"),
  cancelBackup: () => invoke<void>("cancel_backup"),
  retryFailed: (serial: string, dest: string) => invoke<PreparedBackup>("retry_failed", { serial, dest }),
};

const on =
  <T,>(event: string) =>
  (cb: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (e) => cb(e.payload));

export const onSetupProgress = on<SetupProgress>("setup-progress");
export const onDevicesChanged = on<DeviceSnapshot[]>("devices-changed");
export const onScanProgress = on<ScanEvent>("scan-progress");
export const onWatchError = on<AppError>("watch-error");
export const onCopyEvent = on<EngineEvent>("copy-event");
export const onCopyFinished = on<CopyReport>("copy-finished");
