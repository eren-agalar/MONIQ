// moniq-model ve moniq-ipc JSON şemasının TypeScript karşılığı (crates/moniq-ipc/src/lib.rs ile aynı tutulmalı).

export type DeviceKind = "Computer" | "Motherboard" | "Cpu" | "Memory" | "MemoryModule" | "Gpu" | "Storage" | "Network";
export type SensorKind = "Temperature" | "Voltage" | "Current" | "Power" | "Clock" | "Load" | "Fan" | "FanControl" | "Data" | "Other";
export type Unit = "Celsius" | "Volt" | "Ampere" | "Watt" | "MegaHertz" | "Percent" | "Rpm" | "MegaByte" | "GigaByte" | "MegaBytePerSecond" | "MegaBitPerSecond" | "GigaTransferPerSecond" | "Count" | "None";

export interface Property {
  key: string;
  value: string;
}

export interface Device {
  id: string;
  kind: DeviceKind;
  name: string;
  parent: string | null;
  properties: Property[];
}

export interface Inventory {
  devices: Device[];
  issues: { source: string; message: string }[];
}

/** systemInfo bilgi ağacı (moniq-model info.rs). */
export interface InfoSection {
  title: string;
  rows: Property[];
}

export interface InfoNode {
  id: string;
  label: string;
  kind: string;
  sections: InfoSection[];
  children: InfoNode[];
}

export interface SystemInfo {
  root: InfoNode;
  issues: { source: string; message: string }[];
  elapsed_ms: number;
}

export interface SensorDescriptor {
  id: string;
  device: string;
  kind: SensorKind;
  unit: Unit;
  label: string;
  group: string | null;
  priority: number;
}

export interface Sample {
  value: number | null;
  stale: boolean;
  min: number | null;
  max: number | null;
  avg: number | null;
}

export interface SensorInfo {
  desc: SensorDescriptor;
  owner: string;
  sample: Sample;
}

export type ProviderStatus = "Active" | "Disabled" | { Unavailable: string };

export interface ProviderInfo {
  name: string;
  status: ProviderStatus;
  notes: string[];
}

export interface Snapshot {
  epoch: number;
  tick: number;
  interval_ms: number;
  uptime_s: number;
  inventory: Inventory;
  sensors: SensorInfo[];
  providers: ProviderInfo[];
}

export interface Update {
  epoch: number;
  tick: number;
  uptime_s: number;
  changed: [number, Sample][];
  providers: ProviderInfo[] | null;
}

/** Servis bağlantısının durumu (kabuk tarafından bildirilir). */
export type Link = { state: "connecting" } | { state: "connected"; service_version: string } | { state: "disconnected"; error: string };
