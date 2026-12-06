// HWMonitor Mode ağacı: Bilgisayar → Cihaz → Kategori → Sensör.
// Kategori adları ve sırası referans uygulamanın sınıflarından; boş kategori ve sensörsüz cihaz gösterilmez.

import type { Snapshot, SensorDescriptor } from "../../core/types";
import { naturalCompare, type TreeNode } from "../../core/tree";

export interface Category {
  key: string;
  label: string;
  order: number;
}

const CATEGORIES: Record<string, Category> = {
  voltages: { key: "voltages", label: "Voltages", order: 0 },
  temperatures: { key: "temperatures", label: "Temperatures", order: 1 },
  fans: { key: "fans", label: "Fans", order: 2 },
  fanspwm: { key: "fanspwm", label: "Fans PWM", order: 3 },
  powers: { key: "powers", label: "Powers", order: 4 },
  currents: { key: "currents", label: "Currents", order: 5 },
  counters: { key: "counters", label: "Counters", order: 6 },
  levels: { key: "levels", label: "Levels", order: 7 },
  clocks: { key: "clocks", label: "Clocks", order: 8 },
  utilization: { key: "utilization", label: "Utilization", order: 9 },
  performance: { key: "performance", label: "Performance", order: 10 },
  speed: { key: "speed", label: "Speed", order: 11 },
  other: { key: "other", label: "Other", order: 12 },
};

/** Sağlayıcının verdiği grup adı bu kategorilerden biriyse türün önüne geçer (ör. NVMe "Health Status" → Counters). */
const GROUP_CATEGORIES: Record<string, Category> = {
  Performance: CATEGORIES.performance,
  Counters: CATEGORIES.counters,
  Speed: CATEGORIES.speed,
};

export function categoryOf(d: SensorDescriptor): Category {
  const byGroup = d.group ? GROUP_CATEGORIES[d.group] : undefined;
  if (byGroup) return byGroup;
  switch (d.kind) {
    case "Voltage":
      return CATEGORIES.voltages;
    case "Temperature":
      return CATEGORIES.temperatures;
    case "Fan":
      return CATEGORIES.fans;
    case "FanControl":
      return CATEGORIES.fanspwm;
    case "Current":
      return CATEGORIES.currents;
    case "Power":
      return CATEGORIES.powers;
    case "Clock":
      return CATEGORIES.clocks;
    // Referans düzende bellek/disk miktarları (GB, MB) kullanım altında listelenir.
    case "Load":
    case "Data":
      return CATEGORIES.utilization;
    default:
      if (d.unit === "Percent") return CATEGORIES.levels;
      if (d.unit === "Count") return CATEGORIES.counters;
      return CATEGORIES.other;
  }
}

export function matches(filter: string, ...texts: string[]): boolean {
  const f = filter.trim().toLowerCase();
  return f === "" || texts.some((t) => t.toLowerCase().includes(f));
}

/** Arama filtresi sensör, kategori ya da cihaz adında geçen sensörleri tutar. */
export function buildTree(snap: Snapshot, filter = ""): TreeNode[] {
  const devices = snap.inventory.devices;
  const byDevice = new Map<string, number[]>();
  snap.sensors.forEach((s, i) => {
    const dev = devices.find((d) => d.id === s.desc.device);
    if (!matches(filter, s.desc.label, categoryOf(s.desc).label, dev?.name ?? "")) return;
    const list = byDevice.get(s.desc.device) ?? [];
    list.push(i);
    byDevice.set(s.desc.device, list);
  });

  const deviceNode = (devId: string): TreeNode | null => {
    const dev = devices.find((d) => d.id === devId);
    const idx = byDevice.get(devId);
    if (!dev || !idx) return null;
    const cats = new Map<string, { cat: Category; items: number[] }>();
    for (const i of idx) {
      const cat = categoryOf(snap.sensors[i].desc);
      const e = cats.get(cat.key) ?? { cat, items: [] };
      e.items.push(i);
      cats.set(cat.key, e);
    }
    const children = [...cats.values()]
      .sort((a, b) => a.cat.order - b.cat.order)
      .map(({ cat, items }) => ({
        id: `k:${devId}:${cat.key}`,
        label: cat.label,
        type: `category:${cat.key}`,
        children: items
          .sort((a, b) => naturalCompare(snap.sensors[a].desc.label, snap.sensors[b].desc.label))
          .map((i) => ({ id: `s:${snap.sensors[i].desc.id}`, label: snap.sensors[i].desc.label, type: "sensor", sensor: i, children: [] })),
      }));
    return { id: `d:${devId}`, label: dev.name, type: `device:${dev.kind}`, children };
  };

  // Sensörü olan her cihaz, bilgisayar kökünün altında düz listelenir (alt cihazlar da).
  const roots = devices.filter((d) => d.kind === "Computer");
  const devNodes = devices.filter((d) => d.kind !== "Computer").map((d) => deviceNode(d.id)).filter((n): n is TreeNode => n !== null);
  if (roots.length === 0) return devNodes;
  return [{ id: `c:${roots[0].id}`, label: roots[0].name, type: "computer", children: devNodes }];
}
