import { describe, expect, it } from "vitest";
import { formatBytes, formatDuration } from "./format";

describe("formatBytes", () => {
  it("formate les tailles en français, base 1024", () => {
    expect(formatBytes(0)).toBe("0 o");
    expect(formatBytes(1536)).toBe("1,5 Ko");
    expect(formatBytes(1.25 * 1024 ** 3)).toBe("1,3 Go"); // 1 décimale sous 10
    expect(formatBytes(38 * 1024 ** 3)).toBe("38 Go"); // aucune décimale à partir de 10
  });
});

describe("formatDuration", () => {
  it("donne une durée approximative lisible", () => {
    expect(formatDuration(45)).toBe("moins d'une minute");
    expect(formatDuration(190)).toBe("environ 3 min");
    expect(formatDuration(3 * 3600 + 20 * 60)).toBe("environ 3 h 20");
  });
});
