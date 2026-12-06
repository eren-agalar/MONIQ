// Sensör logu (CSV): sütun kümesi log başlarken sabitlenir; her tik bir satır.
// Değer yoksa ya da son okuma başarısızsa hücre boş bırakılır (son değer tekrar yazılmaz).

import { formatValue, type FormatOptions } from "./format";
import type { Snapshot } from "./types";

const quote = (s: string) => (/[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s);

/** Başlık: Date,Time,<Cihaz> / <Sensör> [birim],… */
export function csvHeader(snap: Snapshot, indices: number[], labelOf: (i: number) => string, o: FormatOptions): string {
  const cols = indices.map((i) => {
    const s = snap.sensors[i];
    const dev = snap.inventory.devices.find((d) => d.id === s.desc.device)?.name ?? s.desc.device;
    const unit = formatValue(0, s.desc.unit, s.desc.kind, o).split(" ")[1];
    return quote(`${dev} / ${labelOf(i)}${unit ? ` [${unit}]` : ""}`);
  });
  return ["Date", "Time", ...cols].join(",") + "\r\n";
}

export function csvRow(snap: Snapshot, indices: number[], at: Date, o: FormatOptions): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  const date = `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`;
  const time = `${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`;
  const cells = indices.map((i) => {
    const s = snap.sensors[i];
    if (!s || s.sample.stale) return "";
    return formatValue(s.sample.value, s.desc.unit, s.desc.kind, o).split(" ")[0];
  });
  return [date, time, ...cells].join(",") + "\r\n";
}
