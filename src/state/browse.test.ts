import { describe, expect, it } from "vitest";
import { fileIcon, isPreviewable, rootsFor, thumbQueue, trail } from "./browse";

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((r) => (resolve = r));
  return { promise, resolve };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("thumbQueue", () => {
  it("runs at most two jobs at a time, in order", async () => {
    const q = thumbQueue(2);
    const started: number[] = [];
    const gates = [deferred(), deferred(), deferred()];
    gates.forEach((g, i) =>
      q.add(() => {
        started.push(i);
        return g.promise;
      }),
    );
    expect(started).toEqual([0, 1]);
    gates[0].resolve();
    await tick();
    expect(started).toEqual([0, 1, 2]);
  });

  it("drops a job cancelled before it starts", async () => {
    const q = thumbQueue(1);
    const started: string[] = [];
    const gate = deferred();
    q.add(() => {
      started.push("a");
      return gate.promise;
    });
    const cancelB = q.add(async () => void started.push("b"));
    q.add(async () => void started.push("c"));
    expect(cancelB()).toBe(true);
    gate.resolve();
    await tick();
    expect(started).toEqual(["a", "c"]);
  });

  it("cannot cancel a job that already started, and survives a failing job", async () => {
    const q = thumbQueue(1);
    const started: string[] = [];
    const cancelA = q.add(() => Promise.reject(new Error("débranché")));
    q.add(async () => void started.push("b"));
    expect(cancelA()).toBe(false);
    await tick();
    expect(started).toEqual(["b"]);
  });
});

describe("files", () => {
  it("knows which images get a preview", () => {
    expect(isPreviewable("IMG_1.JPG")).toBe(true);
    expect(isPreviewable("photo.webp")).toBe(true);
    expect(isPreviewable("photo.heic")).toBe(false);
    expect(isPreviewable(".jpg")).toBe(false);
  });

  it("picks an icon by extension", () => {
    expect(fileIcon("VID_1.mp4")).toBe("video");
    expect(fileIcon("note.M4A")).toBe("audio");
    expect(fileIcon("IMG_1.heic")).toBe("image");
    expect(fileIcon("facture.pdf")).toBe("file");
    expect(fileIcon("README")).toBe("file");
  });
});

describe("places", () => {
  it("lists the phone memory then each SD card", () => {
    expect(rootsFor([])).toEqual([{ path: "/sdcard", label: "Mémoire du téléphone" }]);
    expect(rootsFor(["1A2B-3C4D"])[1]).toEqual({ path: "/storage/1A2B-3C4D", label: "Carte SD" });
    expect(rootsFor(["A", "B"]).map((r) => r.label)).toEqual(["Mémoire du téléphone", "Carte SD A", "Carte SD B"]);
  });

  it("builds the breadcrumb from the root", () => {
    const roots = rootsFor(["1A2B-3C4D"]);
    expect(trail("/sdcard/DCIM/Camera", roots)).toEqual([
      { path: "/sdcard", label: "Mémoire du téléphone" },
      { path: "/sdcard/DCIM", label: "DCIM" },
      { path: "/sdcard/DCIM/Camera", label: "Camera" },
    ]);
    expect(trail("/storage/1A2B-3C4D", roots)).toEqual([{ path: "/storage/1A2B-3C4D", label: "Carte SD" }]);
  });
});
