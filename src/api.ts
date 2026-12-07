// Types partagés avec le Rust et appels aux commandes Tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Os = "macos" | "windows" | "linux";

export type SetupProgress = {
  phase: "download" | "verify" | "extract";
  downloaded: number;
  total: number | null;
};

export const api = {
  setupStatus: () => invoke<{ installed: boolean }>("setup_status"),
  installTools: (acceptTerms: boolean) => invoke<void>("install_tools", { acceptTerms }),
  platform: () => invoke<Os>("platform"),
};

export function onSetupProgress(cb: (p: SetupProgress) => void): Promise<UnlistenFn> {
  return listen<SetupProgress>("setup-progress", (e) => cb(e.payload));
}
