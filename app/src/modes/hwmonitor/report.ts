// "Save Monitoring Data" metin raporu: cihaz ağacı, değerler ve sağlayıcı durumları.

import { formatValue, type FormatOptions } from "../../core/format";
import type { Snapshot } from "../../core/types";
import type { TreeNode } from "../../core/tree";

export function buildReport(snap: Snapshot, tree: TreeNode[], fmt: FormatOptions, product: string, version: string, now: Date): string {
  const lines: string[] = [];
  lines.push(`${product} ${version} — izleme verisi`);
  lines.push(`Tarih: ${now.toLocaleString()}`);
  lines.push(`Servis çalışma süresi: ${Math.floor(snap.uptime_s / 60)} dk, tik ${snap.tick}`);
  lines.push("");
  const pad = (s: string, n: number) => (s.length >= n ? s.slice(0, n - 1) + " " : s + " ".repeat(n - s.length));
  lines.push(pad("Sensor", 48) + pad("Value", 14) + pad("Min", 14) + "Max");
  const walk = (n: TreeNode, depth: number) => {
    const name = "  ".repeat(depth) + n.label;
    if (n.sensor === undefined) {
      lines.push(name);
    } else {
      const s = snap.sensors[n.sensor];
      const f = (v: number | null) => formatValue(v, s.desc.unit, s.desc.kind, fmt) || "—";
      const cur = s.sample.stale ? `(${f(s.sample.value)})` : f(s.sample.value);
      lines.push(pad(name, 48) + pad(cur, 14) + pad(f(s.sample.min), 14) + f(s.sample.max));
    }
    n.children.forEach((c) => walk(c, depth + 1));
  };
  tree.forEach((t) => walk(t, 0));
  lines.push("");
  lines.push("Kaynaklar:");
  for (const p of snap.providers) {
    lines.push(`  ${p.name}: ${p.status === "Active" ? "etkin" : p.status === "Disabled" ? "ayarlardan kapatıldı" : `kullanılamıyor — ${p.status.Unavailable}`}`);
    p.notes.forEach((n) => lines.push(`    - ${n}`));
  }
  lines.push("");
  lines.push("(parantez içindeki değer: son okumada alınamadı, son geçerli değer)");
  return lines.join("\r\n") + "\r\n";
}
