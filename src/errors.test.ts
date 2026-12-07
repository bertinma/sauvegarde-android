import { describe, expect, it } from "vitest";
import { errorMessage } from "./errors";
import { fr } from "./i18n/fr";

describe("errorMessage", () => {
  it("traduit un code connu", () => {
    expect(errorMessage({ code: "dest-full", detail: "No space left" })).toBe(fr.errors["dest-full"]);
  });
  it("ne montre jamais le détail technique d'un code inconnu", () => {
    expect(errorMessage({ code: "???", detail: "adb: error" })).toBe(fr.errors.internal);
    expect(errorMessage("panic in thread")).toBe(fr.errors.internal);
  });
  it("a un texte pour chaque code envoyé par le Rust", () => {
    const codes = ["terms-not-accepted", "network", "checksum", "extract", "adb-start", "device-gone",
      "read-failed", "dest-unavailable", "dest-full", "too-big-for-fat", "too-big", "internal"];
    for (const c of codes) expect(fr.errors[c as keyof typeof fr.errors]).toBeTruthy();
  });
});
