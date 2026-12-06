import { describe, expect, it } from "vitest";
import type { Snapshot, SensorKind, Unit } from "../../core/types";
import { flatten } from "../../core/tree";
import { buildTree } from "./model";

const sensor = (device: string, kind: SensorKind, unit: Unit, label: string, group: string | null = null) => ({
  desc: { id: `${device}/${kind}/${label}`, device, kind, unit, label, group, priority: 0 },
  owner: "test",
  sample: { value: 1, stale: false, min: 1, max: 1, avg: 1 },
});

const snap: Snapshot = {
  epoch: 1,
  tick: 1,
  interval_ms: 1000,
  uptime_s: 1,
  inventory: {
    devices: [
      { id: "computer", kind: "Computer", name: "PC", parent: null, properties: [] },
      { id: "cpu/0", kind: "Cpu", name: "CPU", parent: "computer", properties: [] },
      { id: "gpu/x", kind: "Gpu", name: "GPU", parent: "computer", properties: [] },
      { id: "disk/a", kind: "Storage", name: "Disk", parent: "computer", properties: [] },
    ],
    issues: [],
  },
  sensors: [
    sensor("cpu/0", "Load", "Percent", "Thread #10 Usage"),
    sensor("cpu/0", "Temperature", "Celsius", "Tctl"),
    sensor("cpu/0", "Load", "Percent", "Thread #2 Usage"),
    sensor("cpu/0", "Voltage", "Volt", "SoC"),
    sensor("disk/a", "Other", "Count", "Power-On Hours"),
    sensor("disk/a", "Other", "MegaBytePerSecond", "Read Rate", "Speed"),
    sensor("disk/a", "Data", "GigaByte", "Available Capacity (c:)"),
  ],
  providers: [],
};

describe("HWMonitor tree", () => {
  it("orders categories, sorts naturally and hides empty devices", () => {
    const [root] = buildTree(snap);
    expect(root.label).toBe("PC");
    expect(root.children.map((c) => c.label)).toEqual(["CPU", "Disk"]);
    const cpu = root.children[0];
    expect(cpu.children.map((c) => c.label)).toEqual(["Voltages", "Temperatures", "Utilization"]);
    expect(cpu.children[2].children.map((c) => c.label)).toEqual(["Thread #2 Usage", "Thread #10 Usage"]);
    expect(root.children[1].children.map((c) => c.label)).toEqual(["Counters", "Utilization", "Speed"]);
  });

  it("filters and flattens with collapsed nodes", () => {
    const t = buildTree(snap, "tctl");
    expect(flatten(t, new Set()).map((r) => r.node.label)).toEqual(["PC", "CPU", "Temperatures", "Tctl"]);
    expect(flatten(buildTree(snap), new Set(["d:cpu/0"])).map((r) => r.node.label)).toEqual(["PC", "CPU", "Disk", "Counters", "Power-On Hours", "Utilization", "Available Capacity (c:)", "Speed", "Read Rate"]);
  });
});
