// Kalıcı görünüm ayarları (localStorage). Sütun genişlikleri ve katlanmış düğümler dahil; iki modun ayarları ayrı.

import { useEffect, useState } from "react";
import type { ModeId } from "../brand";
import { defaultFormat, type FormatOptions } from "./format";

export type ThemeId = "classic" | "grey-purple" | "grey-orange" | "blue" | "dark";

export const THEMES: { id: ThemeId; label: string }[] = [
  { id: "classic", label: "Classic" },
  { id: "grey-purple", label: "Grey / Purple" },
  { id: "grey-orange", label: "Grey / Orange" },
  { id: "blue", label: "Blue" },
  { id: "dark", label: "Dark" },
];

/** systemInfo görünümü: katlanmış düğümler, seçili düğüm, ağaç ve sütun genişlikleri (px). */
export interface InfoSettings {
  collapsed: string[];
  selected: string | null;
  treeWidth: number;
  keyWidth: number;
}

const infoDefaults: InfoSettings = { collapsed: [], selected: null, treeWidth: 320, keyWidth: 260 };

/** Yardımcı pencereler; sensörler kalıcı kimlikle (SensorDescriptor.id) tutulur. */
export interface OverlaySettings {
  sensors: string[];
  /** Zemin opaklığı 0–1 (yazı her zaman tam opak). */
  opacity: number;
  clickThrough: boolean;
  /** Son konum (fiziksel piksel). */
  pos: [number, number] | null;
}

export interface CompactSettings {
  sensors: string[];
  onTop: boolean;
}

export const OVERLAY_MAX = 12;

/** Bildirim alanı: ana simge her zaman vardır; sensör simgeleri değeri gösterir. */
export interface TraySettings {
  closeToTray: boolean;
  sensors: { id: string; color: string }[];
}

/** Tauri kabuğundaki tray::MAX_SENSORS ile aynı. */
export const TRAY_MAX = 6;
export const TRAY_COLORS = ["#9de511", "#2f80ed", "#eb5757", "#f2994a", "#bb6bd9", "#27ae60", "#f2c94c", "#333333"];

/** Uygulama güncellemesi: yalnızca denetlenir ve haber verilir; kurulum kullanıcı isteyince. */
export interface UpdateSettings {
  check: boolean;
  /** Son otomatik denetim (ms, Date.now()). */
  lastCheck: number;
}

/** Otomatik denetim aralığı. */
export const UPDATE_INTERVAL_MS = 24 * 60 * 60 * 1000;

export interface Settings {
  updates: UpdateSettings;
  mode: ModeId;
  theme: ThemeId;
  statusBar: boolean;
  format: FormatOptions;
  widths: Record<string, number>;
  collapsed: string[];
  info: InfoSettings;
  overlay: OverlaySettings;
  compact: CompactSettings;
  tray: TraySettings;
}

const KEY = "moniq.hwmonitor.v1";
const defaults: Settings = { updates: { check: true, lastCheck: 0 }, mode: "monitor", theme: "classic", statusBar: true, format: defaultFormat, widths: {}, collapsed: [], info: infoDefaults, overlay: { sensors: [], opacity: 0.6, clickThrough: false, pos: null }, compact: { sensors: [], onTop: false }, tray: { closeToTray: false, sensors: [] } };

/** Önceki sürümün systemInfo ayarları (sensör tablosu) farklı alanlar taşır; yalnızca bilinen alanlar alınır. */
function pick(i: Partial<InfoSettings> | undefined): Partial<InfoSettings> {
  if (!i) return {};
  const out: Partial<InfoSettings> = {};
  if (Array.isArray(i.collapsed)) out.collapsed = i.collapsed.filter((x) => typeof x === "string");
  if (typeof i.selected === "string") out.selected = i.selected;
  if (typeof i.treeWidth === "number") out.treeWidth = i.treeWidth;
  if (typeof i.keyWidth === "number") out.keyWidth = i.keyWidth;
  return out;
}

function load(): Settings {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return defaults;
    const s = JSON.parse(raw) as Partial<Settings>;
    const info = { ...infoDefaults, ...pick(s.info) };
    return { ...defaults, ...s, format: { ...defaults.format, ...s.format }, info, overlay: { ...defaults.overlay, ...s.overlay }, compact: { ...defaults.compact, ...s.compact }, tray: { ...defaults.tray, ...s.tray }, updates: { ...defaults.updates, ...s.updates } };
  } catch {
    return defaults;
  }
}

export function useSettings() {
  const [settings, setSettings] = useState<Settings>(load);
  useEffect(() => {
    localStorage.setItem(KEY, JSON.stringify(settings));
  }, [settings]);
  // Pencereler ayarları paylaşır: başka pencerenin yazdığı değişiklik burada da uygulanır.
  useEffect(() => {
    const onStorage = (e: StorageEvent) => e.key === KEY && setSettings(load());
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);
  const update = (patch: Partial<Settings> | ((s: Settings) => Partial<Settings>)) =>
    setSettings((s) => ({ ...s, ...(typeof patch === "function" ? patch(s) : patch) }));
  const updateInfo = (patch: Partial<InfoSettings> | ((i: InfoSettings) => Partial<InfoSettings>)) =>
    setSettings((s) => ({ ...s, info: { ...s.info, ...(typeof patch === "function" ? patch(s.info) : patch) } }));
  return [settings, update, updateInfo] as const;
}
