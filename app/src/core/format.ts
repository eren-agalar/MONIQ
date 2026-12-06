// Birimli değer biçimlendirme (crates/moniq-model/src/sensor.rs Unit::symbol/decimals ile aynı kurallar).

import type { SensorKind, Unit } from "./types";

export interface FormatOptions {
  fahrenheit: boolean;
  /** Kullanım yüzdelerini %100 ile sınırla (HWMonitor seçeneği). */
  clampLoad: boolean;
}

export const defaultFormat: FormatOptions = { fahrenheit: false, clampLoad: false };

const SYMBOL: Record<Unit, string> = {
  Celsius: "°C",
  Volt: "V",
  Ampere: "A",
  Watt: "W",
  MegaHertz: "MHz",
  Percent: "%",
  Rpm: "RPM",
  MegaByte: "MB",
  GigaByte: "GB",
  MegaBytePerSecond: "MB/s",
  MegaBitPerSecond: "Mbps",
  GigaTransferPerSecond: "GT/s",
  Count: "",
  None: "",
};

const DECIMALS: Record<Unit, number> = {
  Volt: 3,
  Celsius: 1,
  Watt: 1,
  Percent: 1,
  Ampere: 1,
  MegaHertz: 0,
  Rpm: 0,
  MegaByte: 0,
  Count: 0,
  GigaByte: 1,
  MegaBytePerSecond: 2,
  MegaBitPerSecond: 2,
  GigaTransferPerSecond: 2,
  None: 2,
};

export function formatValue(v: number | null, unit: Unit, kind: SensorKind, o: FormatOptions): string {
  if (v === null || !Number.isFinite(v)) return "";
  let x = v;
  let sym = SYMBOL[unit];
  if (unit === "Celsius" && o.fahrenheit) {
    x = (v * 9) / 5 + 32;
    sym = "°F";
  }
  if (o.clampLoad && kind === "Load" && unit === "Percent") x = Math.min(x, 100);
  const text = x.toFixed(DECIMALS[unit]);
  return sym ? `${text} ${sym}` : text;
}
