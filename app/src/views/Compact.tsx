// Compact Sensor View: tek sütun, kategorisiz, sabitlenmiş sensör listesi (ad + değer + küçük çizgi grafik).
// Çizgi grafik açılışta servisin geçmişiyle doldurulur, sonra her okuma aralığında bir nokta eklenir.
// Ekran kenarına (çalışma alanının soluna/sağına, tam yükseklik) yapıştırılabilir.

import { useEffect, useRef, useState } from "react";
import { formatValue } from "../core/format";
import { useSettings } from "../core/settings";
import { transport } from "../core/transport";
import type { Snapshot } from "../core/types";
import { isTauri, resolvePinned, useLive, useSubscription, useTheme, type Pinned } from "./auxWindow";

const POINTS = 60;

function Sparkline({ values }: { values: (number | null)[] }) {
  const nums = values.filter((v): v is number => v !== null);
  if (nums.length < 2) return <svg className="spark" viewBox="0 0 60 16" aria-hidden="true" />;
  const lo = Math.min(...nums);
  const hi = Math.max(...nums);
  const span = hi - lo || 1;
  const step = 60 / (POINTS - 1);
  const off = POINTS - values.length;
  // Eksik örnekte çizgi kesilir (değer uydurulmaz).
  let d = "";
  let pen = false;
  values.forEach((v, i) => {
    if (v === null) return void (pen = false);
    const x = (off + i) * step;
    const y = 15 - ((v - lo) / span) * 14;
    d += `${pen ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)} `;
    pen = true;
  });
  return (
    <svg className="spark" viewBox="0 0 60 16" aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" strokeWidth="1.2" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

/** Her sensör için son POINTS değer: geçmişten başlar, okuma aralığında örneklenir. */
function useSeries(snap: Snapshot | null, pinned: Pinned[]) {
  const [series, setSeries] = useState<Record<string, (number | null)[]>>({});
  const snapRef = useRef(snap);
  snapRef.current = snap;
  const epoch = snap?.epoch;
  const key = pinned.map((p) => `${p.id}@${p.index}`).join(",");

  // Yeni sabitlenen sensörleri servis geçmişiyle doldur.
  useEffect(() => {
    if (epoch === undefined) return;
    let cancelled = false;
    for (const p of pinned) {
      if (p.index === null) continue;
      transport
        .history(p.index, POINTS)
        .then((values) => !cancelled && setSeries((s) => ({ ...s, [p.id]: values.slice(-POINTS) })))
        .catch(() => {});
    }
    return () => void (cancelled = true);
  }, [key, epoch]); // pinned, key ile temsil edilir

  // Okuma aralığında güncel değeri ekle (bayat değer boşluk olarak).
  const interval = snap?.interval_ms ?? 1000;
  useEffect(() => {
    const t = window.setInterval(() => {
      const sn = snapRef.current;
      if (!sn) return;
      setSeries((s) => {
        const next: Record<string, (number | null)[]> = {};
        for (const p of pinned) {
          const smp = p.index !== null ? sn.sensors[p.index]?.sample : undefined;
          const v = smp && !smp.stale ? smp.value : null;
          next[p.id] = [...(s[p.id] ?? []), v].slice(-POINTS);
        }
        return next;
      });
    }, interval);
    return () => window.clearInterval(t);
  }, [key, interval]);
  return series;
}

async function snap(edge: "left" | "right") {
  const { getCurrentWindow, currentMonitor, PhysicalPosition, PhysicalSize } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  const m = await currentMonitor();
  if (!m) return;
  const area = m.workArea ?? { position: m.position, size: m.size };
  const outer = await w.outerSize();
  const inner = await w.innerSize();
  const x = edge === "left" ? area.position.x : area.position.x + area.size.width - outer.width;
  await w.setPosition(new PhysicalPosition(x, area.position.y));
  await w.setSize(new PhysicalSize(inner.width, area.size.height - (outer.height - inner.height)));
}

export function Compact() {
  const state = useLive();
  const [settings, update] = useSettings();
  const c = settings.compact;
  const sn = state.snapshot;
  const pinned = resolvePinned(sn, c.sensors);
  const series = useSeries(sn, pinned);
  useSubscription(sn, pinned);
  useTheme(settings.theme);

  useEffect(() => {
    if (!isTauri) return;
    void import("@tauri-apps/api/window").then(({ getCurrentWindow }) => getCurrentWindow().setAlwaysOnTop(c.onTop));
  }, [c.onTop]);

  const remove = (id: string) => update((s) => ({ compact: { ...s.compact, sensors: s.compact.sensors.filter((x) => x !== id) } }));
  const offline = state.link.state !== "connected";

  return (
    <div className="compact">
      <div className="cv-bar" role="toolbar" aria-label="Compact View">
        <button className={c.onTop ? "on" : ""} aria-pressed={c.onTop} title="Her zaman üstte" onClick={() => update((s) => ({ compact: { ...s.compact, onTop: !s.compact.onTop } }))}>
          📌
        </button>
        <button title="Sol kenara yapıştır" disabled={!isTauri} onClick={() => void snap("left")}>
          ⇤
        </button>
        <button title="Sağ kenara yapıştır" disabled={!isTauri} onClick={() => void snap("right")}>
          ⇥
        </button>
        {offline && <span className="cv-warn">Servis bağlantısı yok</span>}
      </div>
      <div className="cv-list">
        {pinned.length === 0 && <div className="empty">Sensör sabitlenmedi. Ana pencerede sensöre sağ tık → Compact View'a ekle.</div>}
        {pinned.map((p) => {
          const s = p.index !== null ? sn?.sensors[p.index] : undefined;
          const text = s ? formatValue(s.sample.value, s.desc.unit, s.desc.kind, settings.format) : "";
          return (
            <div key={p.id} className="cv-row" title={s ? `${s.desc.label}\nKaynak: ${s.owner}` : `${p.id}\nBu sensör şu an yayınlanmıyor`}>
              <span className="cv-label">{p.label}</span>
              <Sparkline values={series[p.id] ?? []} />
              <span className={`cv-value ${!s || s.sample.stale || offline ? "stale" : ""}`}>{s ? text || "—" : "yok"}</span>
              <button className="cv-remove" title="Kaldır" aria-label={`${p.label} kaldır`} onClick={() => remove(p.id)}>
                ×
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
