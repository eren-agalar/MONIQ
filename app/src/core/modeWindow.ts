// Mod değişince ana pencerenin boyutu: systemInfo'ya geçerken pencere sol kenarı ve yüksekliği sabit kalarak sağa doğru
// mevcut genişliği kadar genişler (ekrana sığmazsa çalışma alanına kırpılır, gerekirse sola kaydırılır);
// systemMonitoring'e dönünce önceki boyut ve konum geri gelir. Pencere büyütülmüş ya da tam ekransa dokunulmaz.
import type { ModeId } from "../brand";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Saved = { x: number; y: number; width: number; height: number };
let saved: Saved | null = null;
let queue: Promise<void> = Promise.resolve();

async function apply(mode: ModeId) {
  const { getCurrentWindow, currentMonitor, PhysicalPosition, PhysicalSize } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (mode === "info") {
    if (saved || (await w.isMaximized()) || (await w.isFullscreen())) return;
    const pos = await w.outerPosition();
    const outer = await w.outerSize();
    const inner = await w.innerSize();
    const m = await currentMonitor();
    const area = m ? (m.workArea ?? { position: m.position, size: m.size }) : null;
    const frame = outer.width - inner.width;
    let outerWidth = outer.width + inner.width;
    let x = pos.x;
    if (area) {
      outerWidth = Math.min(outerWidth, area.size.width);
      const right = area.position.x + area.size.width;
      if (x + outerWidth > right) x = Math.max(area.position.x, right - outerWidth);
    }
    if (outerWidth <= outer.width) return; // genişleyecek yer yok
    saved = { x: pos.x, y: pos.y, width: inner.width, height: inner.height };
    if (x !== pos.x) await w.setPosition(new PhysicalPosition(x, pos.y));
    await w.setSize(new PhysicalSize(outerWidth - frame, inner.height));
  } else if (saved) {
    const s = saved;
    saved = null;
    if ((await w.isMaximized()) || (await w.isFullscreen())) return;
    await w.setSize(new PhysicalSize(s.width, s.height));
    await w.setPosition(new PhysicalPosition(s.x, s.y));
  }
}

/** Çağrılar sırayla işlenir (React'in çift etkisi ya da hızlı mod değişimi yarışmasın). */
export function fitWindowToMode(mode: ModeId): Promise<void> {
  if (!isTauri) return Promise.resolve();
  queue = queue.then(() => apply(mode)).catch(() => {});
  return queue;
}
