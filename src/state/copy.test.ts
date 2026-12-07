import { describe, expect, it } from "vitest";
import type { EngineEvent } from "../api";
import { copyReducer, INITIAL_COPY, progressRatio } from "./copy";

const progress = (bytesDone: number, bytesTotal = 100): EngineEvent => ({
  type: "progress",
  bytesDone,
  bytesTotal,
  filesDone: 1,
  filesTotal: 4,
  currentFile: "/sdcard/DCIM/a.jpg",
  bytesPerSec: 10,
  etaSecs: 5,
});

describe("copyReducer", () => {
  it("keeps the latest progress without its type tag", () => {
    const view = copyReducer(INITIAL_COPY, progress(40));
    expect(view.progress?.bytesDone).toBe(40);
    expect(view.progress).not.toHaveProperty("type");
    expect(view.paused).toBe(false);
  });

  it("pauses and resumes, keeping the last progress", () => {
    let view = copyReducer(INITIAL_COPY, progress(40));
    view = copyReducer(view, { type: "paused" });
    expect(view.paused).toBe(true);
    expect(view.progress?.bytesDone).toBe(40);
    view = copyReducer(view, { type: "resumed" });
    expect(view.paused).toBe(false);
  });

  it("starts over on reset", () => {
    const view = copyReducer(copyReducer(INITIAL_COPY, progress(40)), { type: "paused" });
    expect(copyReducer(view, { type: "reset" })).toEqual(INITIAL_COPY);
  });

  it("a progress after a pause means the copy goes on", () => {
    const view = copyReducer(copyReducer(INITIAL_COPY, { type: "paused" }), progress(50));
    expect(view.paused).toBe(false);
  });
});

describe("progressRatio", () => {
  it("is between 0 and 1, and 0 before anything is known", () => {
    expect(progressRatio(null)).toBe(0);
    expect(progressRatio(copyReducer(INITIAL_COPY, progress(25)).progress)).toBe(0.25);
    expect(progressRatio(copyReducer(INITIAL_COPY, progress(0, 0)).progress)).toBe(1);
  });
});
