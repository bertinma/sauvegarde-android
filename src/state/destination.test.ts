import { describe, expect, it } from "vitest";
import type { DestinationInfo } from "../api";
import { destinationStatus, selectedEstimate, SPACE_MARGIN } from "./destination";

const GB = 1024 ** 3;
const info = (over: Partial<DestinationInfo> = {}): DestinationInfo => ({
  free: 100 * GB,
  fsKind: "apfs",
  phoneFolder: null,
  writable: true,
  ...over,
});

describe("destinationStatus", () => {
  it("asks for a folder when none is chosen", () => {
    expect(destinationStatus(null, null, null, 0)).toEqual({ kind: "none" });
  });

  it("waits for the folder information", () => {
    expect(destinationStatus("/d", null, null, 0)).toEqual({ kind: "loading" });
  });

  it("reports an unreachable folder", () => {
    expect(destinationStatus("/d", null, "Le dossier…", 0)).toEqual({ kind: "error", message: "Le dossier…" });
  });

  it("reports a read-only disk", () => {
    expect(destinationStatus("/d", info({ writable: false }), null, 0)).toEqual({ kind: "read-only" });
  });

  it("is fine with enough room, and flags FAT32", () => {
    expect(destinationStatus("/d", info(), null, 10 * GB)).toEqual({ kind: "ok", free: 100 * GB, fat: false });
    expect(destinationStatus("/d", info({ fsKind: "fat" }), null, 0)).toMatchObject({ kind: "ok", fat: true });
  });

  it("warns when the estimate plus the margin does not fit", () => {
    const free = 10 * GB;
    expect(destinationStatus("/d", info({ free }), null, free - SPACE_MARGIN)).toMatchObject({ kind: "ok" });
    expect(destinationStatus("/d", info({ free }), null, free - SPACE_MARGIN + 1)).toEqual({
      kind: "maybe-short",
      free,
      estimate: free - SPACE_MARGIN + 1,
      fat: false,
    });
  });
});

describe("selectedEstimate", () => {
  it("adds up the sizes of the ticked categories, counted so far", () => {
    const sizes = {
      photos: { id: "photos" as const, files: 3, bytes: 300, done: true },
      music: { id: "music" as const, files: 1, bytes: 50, done: false },
      documents: { id: "documents" as const, files: 2, bytes: 20, done: true },
    };
    expect(selectedEstimate(sizes, new Set(["photos", "music"]))).toBe(350);
    expect(selectedEstimate(sizes, new Set())).toBe(0);
  });
});
