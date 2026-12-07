import { describe, expect, it } from "vitest";
import { downloadStep, findUpdate, NOT_STARTED, percent } from "./update";

describe("findUpdate", () => {
  it("renvoie la mise à jour annoncée", async () => {
    expect(await findUpdate(async () => ({ version: "0.2.0" }))).toEqual({ version: "0.2.0" });
  });

  it("renvoie null quand il n'y en a pas", async () => {
    expect(await findUpdate(async () => null)).toBeNull();
  });

  it("renvoie null sans internet ou sans version publiée, sans erreur visible", async () => {
    expect(await findUpdate(() => Promise.reject(new Error("404")))).toBeNull();
  });
});

describe("downloadStep", () => {
  it("additionne les morceaux reçus", () => {
    let d = downloadStep(NOT_STARTED, { event: "Started", data: { contentLength: 1000 } });
    d = downloadStep(d, { event: "Progress", data: { chunkLength: 300 } });
    d = downloadStep(d, { event: "Progress", data: { chunkLength: 200 } });
    expect(d).toEqual({ done: 500, total: 1000 });
    expect(percent(d)).toBe(50);
    expect(percent(downloadStep(d, { event: "Finished" }))).toBe(100);
  });

  it("sans taille annoncée, pas de pourcentage", () => {
    const d = downloadStep(NOT_STARTED, { event: "Started", data: {} });
    expect(percent(downloadStep(d, { event: "Progress", data: { chunkLength: 10 } }))).toBeNull();
  });

  it("ne dépasse jamais 100 %", () => {
    const d = { done: 1200, total: 1000 };
    expect(percent(d)).toBe(100);
  });
});
