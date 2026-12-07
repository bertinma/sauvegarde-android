// Faux backend pour regarder l'interface dans un navigateur (développement seulement).
// Chargé par main.tsx quand la page n'est pas ouverte dans Tauri : `npm run dev`, puis
// http://localhost:1420/?telephone=pret|aucun|refuse (&maj=oui|erreur pour le bandeau de mise à jour)
import type { Channel } from "@tauri-apps/api/core";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { CategoryId, CopyReport, DeviceSnapshot, PreparedBackup, RemoteEntry } from "../api";

const GB = 1024 ** 3;
const SERIAL = "FP4-DEMO";
const FOLDERS = ["/Users/marie/Sauvegardes", "/Volumes/CLE_USB_FAT32", "/Volumes/Disque Windows NTFS"];

const SIZES: [CategoryId, number, number][] = [
  ["photos", 8214, 38.2 * GB],
  ["whatsapp", 2390, 4.1 * GB],
  ["documents", 112, 0.3 * GB],
  ["downloads", 64, 1.2 * GB],
  ["music", 0, 0],
  ["sd-card", 950, 12 * GB],
  ["other", 433, 2.6 * GB],
];

function device(): DeviceSnapshot[] {
  const mode = new URLSearchParams(location.search).get("telephone") ?? "pret";
  if (mode === "aucun") return [];
  if (mode === "refuse") return [{ serial: SERIAL, state: "unauthorized", info: null }];
  return [
    {
      serial: SERIAL,
      state: "device",
      info: {
        serial: SERIAL,
        manufacturer: "Fairphone",
        model: "FP4",
        androidVersion: "13",
        displayName: "Fairphone FP4",
        storageTotal: 256 * GB,
        storageFree: 141 * GB,
        sdCards: ["1A2B-3C4D"],
      },
    },
  ];
}

const MB = 1024 ** 2;
const DAY = 86_400;

/** Arborescence inventée : quelques dossiers connus, des photos, des vidéos et des documents. */
const TREE: Record<string, (string | [string, number])[]> = {
  "/sdcard": ["Alarms", "Android", "DCIM", "Documents", "Download", "Music", "Pictures", "Recordings", ["notes.txt", 2_400]],
  "/sdcard/Android": ["media"],
  "/sdcard/Android/media": [],
  "/sdcard/DCIM": ["Camera", "Screenshots"],
  "/sdcard/Documents": [["Contrat location.pdf", 1.2 * MB], ["Recette tarte aux pommes.docx", 48_000], ["Impôts 2025.pdf", 3.4 * MB]],
  "/sdcard/Download": [["facture-corrompue.pdf", 220_000], ["billet-train.pdf", 140_000], ["photos-mariage.zip", 640 * MB]],
  "/sdcard/Music": [["Chanson du dimanche.mp3", 6.1 * MB]],
  "/sdcard/Pictures": ["Screenshots", "WhatsApp"],
  "/sdcard/Pictures/Screenshots": [],
  "/sdcard/Pictures/WhatsApp": [],
  "/sdcard/Recordings": [["Réunion parents.m4a", 12 * MB]],
  "/sdcard/Alarms": [],
  "/storage/1A2B-3C4D": ["DCIM", "Musique"],
  "/storage/1A2B-3C4D/DCIM": [],
  "/storage/1A2B-3C4D/Musique": [["Album vacances.flac", 38 * MB]],
};

function photos(prefix: string, count: number, videoEvery: number): [string, number][] {
  return Array.from({ length: count }, (_, i) => {
    const day = String(1 + (i % 28)).padStart(2, "0");
    return i % videoEvery === videoEvery - 1
      ? [`VID_202508${day}_${1000 + i}.mp4`, 180 * MB]
      : [`${prefix}_202508${day}_${1000 + i}.jpg`, 3.2 * MB];
  });
}
TREE["/sdcard/DCIM/Camera"] = photos("IMG", 60, 9);
TREE["/sdcard/DCIM/Screenshots"] = photos("Screenshot", 12, 999);
TREE["/storage/1A2B-3C4D/DCIM"] = photos("IMG", 24, 7);

function fakeList(dir: string): RemoteEntry[] {
  const children = TREE[dir];
  if (!children) throw { code: "dir-unreadable", detail: dir };
  const base = Date.UTC(2025, 7, 1) / 1000;
  return children
    .map((c, i): RemoteEntry => {
      const [name, size] = typeof c === "string" ? [c, 0] : c;
      return { path: `${dir}/${name}`, name, kind: typeof c === "string" ? "dir" : "file", size: Math.round(size), mtime: base + i * DAY };
    })
    .sort((a, b) => Number(a.kind !== "dir") - Number(b.kind !== "dir") || a.name.localeCompare(b.name, "fr", { sensitivity: "base" }));
}

/** Aperçu inventé : un dégradé dont la teinte dépend du nom. */
function fakeThumbnail(entry: RemoteEntry): string {
  let hue = 0;
  for (const ch of entry.name) hue = (hue * 31 + ch.charCodeAt(0)) % 360;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="192"><defs><linearGradient id="g" x2="1" y2="1">` +
    `<stop offset="0" stop-color="hsl(${hue} 45% 72%)"/><stop offset="1" stop-color="hsl(${(hue + 50) % 360} 40% 42%)"/>` +
    `</linearGradient></defs><rect width="256" height="192" fill="url(#g)"/>` +
    `<circle cx="190" cy="52" r="22" fill="hsl(48 90% 80%)"/><path d="M0 192 L80 110 L140 160 L190 120 L256 192Z" fill="hsl(${hue} 30% 28%)"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

/** Copie simulée : 8 s, débranchement entre 3 et 5 s. `?fin=plein` : disque plein à 70 %. */
function simulateCopy(prepared: PreparedBackup, dest: string, cancelled: () => boolean): void {
  const total = prepared.toCopyBytes;
  const files = prepared.toCopyFiles;
  const diskFull = new URLSearchParams(location.search).get("fin") === "plein";
  const started = Date.now();
  let paused = false;
  const finish = (report: Partial<CopyReport>, ratio: number) =>
    void emit("copy-finished", {
      copiedFiles: Math.round(files * ratio),
      copiedBytes: Math.round(total * ratio),
      alreadyPresent: prepared.skippedFiles,
      failed: [],
      cancelled: false,
      stopped: null,
      phoneRoot: `${dest}/${prepared.phoneFolder}`,
      ...report,
    });
  const timer = setInterval(() => {
    const t = (Date.now() - started) / 1000;
    const ratio = Math.min(1, t < 3 ? t / 8 : t < 5 ? 3 / 8 : (t - 2) / 8);
    if (cancelled()) {
      clearInterval(timer);
      finish({ cancelled: true }, ratio);
      return;
    }
    if (diskFull && ratio >= 0.7) {
      clearInterval(timer);
      finish({ stopped: "dest-full" }, ratio);
      return;
    }
    if (t >= 3 && t < 5) {
      if (!paused) void emit("copy-event", { type: "paused" });
      paused = true;
      return;
    }
    if (paused) void emit("copy-event", { type: "resumed" });
    paused = false;
    void emit("copy-event", {
      type: "progress",
      bytesDone: Math.round(total * ratio),
      bytesTotal: total,
      filesDone: Math.round(files * ratio),
      filesTotal: files,
      currentFile: `/sdcard/DCIM/Camera/IMG_2025${String(Math.round(ratio * 9999)).padStart(4, "0")}.jpg`,
      bytesPerSec: t < 1 ? 0 : Math.round(41.5 * 1024 * 1024),
      etaSecs: t < 1 ? null : Math.round((1 - ratio) * 1400),
    });
    if (ratio >= 1) {
      clearInterval(timer);
      finish(
        {
          copiedFiles: files - 2,
          failed: [
            { remote: "/sdcard/Download/facture-corrompue.pdf", reason: "read-failed" },
            { remote: "/sdcard/DCIM/Camera/VID_20250801_mariage.mp4", reason: "device-gone" },
          ],
        },
        1,
      );
    }
  }, 250);
}

/** Mise à jour inventée : `?maj=oui` en annonce une, `?maj=erreur` la fait échouer au téléchargement. */
const UPDATE = new URLSearchParams(location.search).get("maj");

async function fakeUpdateDownload(send: (event: unknown) => void) {
  if (UPDATE === "erreur") throw "réseau coupé";
  const total = 9 * MB;
  send({ event: "Started", data: { contentLength: total } });
  for (let done = 0; done < total; done += MB) {
    await new Promise((r) => setTimeout(r, 300));
    send({ event: "Progress", data: { chunkLength: MB } });
  }
  send({ event: "Finished" });
  return 2;
}

export function installFakeBackend() {
  const names = new Map<string, string>();
  let picks = 0;
  let lastPrepared: { result: PreparedBackup; dest: string } | null = null;
  let cancel = false;
  const later = <T>(ms: number, value: T) => new Promise<T>((r) => setTimeout(() => r(value), ms));

  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "setup_status":
          return { installed: true };
        case "platform":
          return "macos";
        case "start_watch":
          return null;
        case "current_devices":
          return device();
        case "scan_categories":
          SIZES.forEach(([id, files, bytes], i) => {
            setTimeout(() => void emit("scan-progress", { serial: SERIAL, id, files, bytes: Math.round(bytes), done: true }), 400 * (i + 1));
          });
          return null;
        case "list_dir":
          return later(250, null).then(() => fakeList(String(a.path)));
        case "get_thumbnail":
          return later(150 + Math.random() * 250, fakeThumbnail(a.entry as RemoteEntry));
        case "plugin:dialog|open":
          return FOLDERS[picks++ % FOLDERS.length];
        case "destination_info": {
          const dest = String(a.dest);
          return {
            free: dest.includes("FAT") ? 28 * GB : 812 * GB,
            fsKind: dest.includes("FAT") ? "fat" : dest.includes("NTFS") ? "ntfs" : "apfs",
            phoneFolder: names.get(dest) ?? null,
            writable: !dest.includes("NTFS"),
          };
        }
        case "set_phone_name":
          names.set(String(a.dest), String(a.name));
          return String(a.name);
        case "prepare_backup": {
          const dest = String(a.dest);
          const selection = a.selection as { kind: string; paths?: string[] };
          if (selection.kind === "paths") {
            const picked = selection.paths ?? [];
            const result: PreparedBackup = {
              toCopyFiles: picked.length * 3,
              toCopyBytes: Math.round(picked.length * 9.6 * MB),
              skippedFiles: 0,
              skippedBytes: 0,
              rejected: [],
              preflight: { needed: Math.round(picked.length * 9.6 * MB), available: 812 * GB, enoughSpace: true, tooBigForFat: [] },
              phoneFolder: names.get(dest) ?? "Fairphone FP4",
            };
            lastPrepared = { result, dest };
            return later(600, result);
          }
          const fat = dest.includes("FAT");
          const result: PreparedBackup = {
            toCopyFiles: fat ? 11_160 : 12_163,
            toCopyBytes: Math.round(fat ? 44.1 * GB : 58.4 * GB),
            skippedFiles: 4_210,
            skippedBytes: Math.round(17 * GB),
            rejected: fat
              ? [
                  { remote: "/sdcard/Movies/grosse-video.mp4", reason: "too-big-for-fat" },
                  { remote: "/sdcard/DCIM/Camera/VID_20250801_mariage.mp4", reason: "too-big-for-fat" },
                ]
              : [],
            preflight: {
              needed: Math.round(fat ? 44.1 * GB : 58.4 * GB),
              available: fat ? 28 * GB : 812 * GB,
              enoughSpace: !fat,
              tooBigForFat: [],
            },
            phoneFolder: names.get(dest) ?? "Fairphone FP4",
          };
          lastPrepared = { result, dest };
          return later(900, result);
        }
        case "start_backup":
          if (!lastPrepared) throw { code: "internal", detail: "rien de préparé" };
          cancel = false;
          simulateCopy(lastPrepared.result, lastPrepared.dest, () => cancel);
          return null;
        case "cancel_backup":
          cancel = true;
          return null;
        case "retry_failed": {
          const dest = String(a.dest);
          const result: PreparedBackup = {
            toCopyFiles: 2,
            toCopyBytes: 2_400_000_000,
            skippedFiles: 0,
            skippedBytes: 0,
            rejected: [],
            preflight: { needed: 2_400_000_000, available: 812 * GB, enoughSpace: true, tooBigForFat: [] },
            phoneFolder: names.get(dest) ?? "Fairphone FP4",
          };
          lastPrepared = { result, dest };
          return later(600, result);
        }
        case "plugin:updater|check":
          return later(800, UPDATE ? { rid: 1, currentVersion: "0.1.0", version: "0.2.0", rawJson: {} } : null);
        case "plugin:updater|download":
          return fakeUpdateDownload((a.onEvent as Channel<unknown>).onmessage);
        case "plugin:updater|install":
          return later(500, null);
        case "plugin:process|restart":
          location.reload();
          return null;
        case "plugin:resources|close":
          return null;
        case "plugin:opener|reveal_item_in_dir":
          console.info("faux backend : ouverture du dossier", args);
          return null;
        default:
          console.warn("faux backend : commande inconnue", cmd, args);
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
