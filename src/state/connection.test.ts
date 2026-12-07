import { describe, expect, it } from "vitest";
import type { DeviceInfo, DeviceSnapshot } from "../api";
import { connectionView } from "./connection";

const info = (serial: string): DeviceInfo => ({
  serial,
  manufacturer: "Fairphone",
  model: "FP4",
  androidVersion: "13",
  displayName: "Fairphone FP4",
  storageTotal: 100,
  storageFree: 40,
  sdCards: [],
});
const ready = (serial: string): DeviceSnapshot => ({ serial, state: "device", info: info(serial) });

describe("connectionView", () => {
  it("attend sans aide au début, sous macOS comme sous Windows", () => {
    expect(connectionView([], 0, "macos")).toEqual({ kind: "waiting", showGuideHint: false, showDriverHelp: false });
    expect(connectionView([], 0, "windows")).toEqual({ kind: "waiting", showGuideHint: false, showDriverHelp: false });
  });

  it("propose le guide après 30 s, et l'aide pilote seulement sous Windows", () => {
    expect(connectionView([], 30000, "macos")).toEqual({ kind: "waiting", showGuideHint: true, showDriverHelp: false });
    expect(connectionView([], 30000, "windows")).toEqual({ kind: "waiting", showGuideHint: true, showDriverHelp: true });
  });

  it("demande d'autoriser l'ordinateur", () => {
    expect(connectionView([{ serial: "A", state: "unauthorized", info: null }], 0, "macos")).toEqual({
      kind: "unauthorized",
    });
  });

  it("signale offline et no-permissions", () => {
    expect(connectionView([{ serial: "A", state: "offline", info: null }], 0, "macos").kind).toBe("offline");
    expect(connectionView([{ serial: "A", state: "no-permissions", info: null }], 0, "linux").kind).toBe(
      "no-permissions",
    );
  });

  it("est prêt avec un seul téléphone lu", () => {
    const d = ready("A");
    expect(connectionView([d], 50000, "macos")).toEqual({ kind: "ready", device: d });
  });

  it("refuse de choisir entre deux téléphones prêts", () => {
    expect(connectionView([ready("A"), ready("B")], 0, "macos")).toEqual({ kind: "several" });
  });

  it("attend sans aide pendant la lecture d'un téléphone ou une connexion", () => {
    const none = { kind: "waiting", showGuideHint: false, showDriverHelp: false };
    expect(connectionView([{ serial: "A", state: "device", info: null }], 60000, "windows")).toEqual(none);
    expect(connectionView([{ serial: "A", state: "connecting", info: null }], 60000, "windows")).toEqual(none);
  });

  it("préfère un téléphone prêt à un autre non autorisé", () => {
    const d = ready("A");
    expect(connectionView([d, { serial: "B", state: "unauthorized", info: null }], 0, "macos")).toEqual({
      kind: "ready",
      device: d,
    });
  });
});
