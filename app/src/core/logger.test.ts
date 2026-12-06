import { describe, expect, it } from "vitest";
import { defaultFormat } from "./format";
import { csvHeader, csvRow } from "./logger";
import type { Snapshot } from "./types";

const snap: Snapshot = {
  epoch: 1,
  tick: 1,
  interval_ms: 1000,
  uptime_s: 1,
  inventory: { devices: [{ id: "cpu/0", kind: "Cpu", name: "Ryzen, 8C", parent: null, properties: [] }], issues: [] },
  sensors: [
    { desc: { id: "a", device: "cpu/0", kind: "Temperature", unit: "Celsius", label: "Tctl", group: null, priority: 0 }, owner: "t", sample: { value: 50.04, stale: false, min: 1, max: 1, avg: 1 } },
    { desc: { id: "b", device: "cpu/0", kind: "Other", unit: "Count", label: "Errors", group: null, priority: 0 }, owner: "t", sample: { value: 3, stale: true, min: 1, max: 1, avg: 1 } },
  ],
  providers: [],
};

describe("csv", () => {
  it("başlık birim içerir ve virgüllü adları tırnaklar", () => {
    expect(csvHeader(snap, [0, 1], (i) => snap.sensors[i].desc.label, defaultFormat)).toBe('Date,Time,"Ryzen, 8C / Tctl [°C]","Ryzen, 8C / Errors"\r\n');
  });
  it("satır: bayat değer boş, °F dönüşümü uygulanır", () => {
    const at = new Date(2026, 11, 5, 7, 3, 9);
    expect(csvRow(snap, [0, 1], at, defaultFormat)).toBe("2026-12-05,07:03:09,50.0,\r\n");
    expect(csvRow(snap, [0], at, { ...defaultFormat, fahrenheit: true })).toBe("2026-12-05,07:03:09,122.1\r\n");
  });
});
