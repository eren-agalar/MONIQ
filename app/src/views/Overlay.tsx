// Mini Overlay: çerçevesiz, her zaman üstte, sürüklenebilir küçük pencere. Pencere boyutu içeriğe göre ayarlanır.
// Tıklama-geçirgen kipte fare olayları alttaki pencereye geçer; kip ana pencereden (View menüsü) kapatılır.
// Tam ekran (exclusive) oyunların üstüne çizmez; kenarlıksız pencereli oyunlarda görünür.

import { useEffect, useLayoutEffect, useRef } from "react";
import { formatValue } from "../core/format";
import { useSettings } from "../core/settings";
import { isTauri, resolvePinned, useLive, useSubscription, useTheme } from "./auxWindow";

export function Overlay() {
  const state = useLive();
  const [settings, update] = useSettings();
  const o = settings.overlay;
  const snap = state.snapshot;
  const pinned = resolvePinned(snap, o.sensors);
  const ref = useRef<HTMLDivElement>(null);
  useSubscription(snap, pinned);
  useTheme(settings.theme);

  useEffect(() => {
    document.body.classList.add("overlay-body");
  }, []);

  // Tıklama geçirgenliği.
  useEffect(() => {
    if (!isTauri) return;
    void import("@tauri-apps/api/window").then(({ getCurrentWindow }) => getCurrentWindow().setIgnoreCursorEvents(o.clickThrough));
  }, [o.clickThrough]);

  // Kayıtlı konum ve taşınınca kaydetme.
  useEffect(() => {
    if (!isTauri) return;
    let off: (() => void) | undefined;
    let timer = 0;
    void (async () => {
      const { getCurrentWindow, PhysicalPosition } = await import("@tauri-apps/api/window");
      const w = getCurrentWindow();
      if (o.pos) await w.setPosition(new PhysicalPosition(o.pos[0], o.pos[1]));
      off = await w.onMoved(({ payload }) => {
        window.clearTimeout(timer);
        timer = window.setTimeout(() => update((s) => ({ overlay: { ...s.overlay, pos: [payload.x, payload.y] } })), 400);
      });
    })();
    return () => off?.();
  }, []); // konum yalnızca açılışta uygulanır; sonraki değişiklikler zaten bu pencereden gelir

  // Pencereyi içeriğe sığdır.
  const rowsKey = pinned.map((p) => p.label).join("|") + (state.link.state === "connected");
  useLayoutEffect(() => {
    if (!isTauri || !ref.current) return;
    const r = ref.current.getBoundingClientRect();
    void import("@tauri-apps/api/window").then(({ getCurrentWindow, LogicalSize }) =>
      getCurrentWindow().setSize(new LogicalSize(Math.ceil(r.width), Math.ceil(r.height))),
    );
  }, [rowsKey]);

  const offline = state.link.state !== "connected";
  return (
    <div ref={ref} className={`overlay ${o.clickThrough ? "click-through" : ""}`} data-tauri-drag-region style={{ ["--ov-alpha" as string]: o.opacity }}>
      {pinned.length === 0 ? (
        <div className="ov-hint">Sensör seçilmedi. Ana pencerede sensöre sağ tık → Overlay'e ekle.</div>
      ) : (
        pinned.map((p) => {
          const s = p.index !== null ? snap?.sensors[p.index] : undefined;
          const text = s ? formatValue(s.sample.value, s.desc.unit, s.desc.kind, settings.format) : "";
          const missing = !s;
          return (
            <div key={p.id} className="ov-row">
              <span className="ov-label">{p.label}</span>
              <span className={`ov-value ${missing || s?.sample.stale || offline ? "dim" : ""}`}>{missing ? "yok" : text || "—"}</span>
            </div>
          );
        })
      )}
      {offline && <div className="ov-hint">Servis bağlantısı yok</div>}
    </div>
  );
}
