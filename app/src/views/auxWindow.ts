// Yardımcı pencerelerin (overlay, compact) ortak parçaları: canlı veri, abonelik ve sensör çözümleme.

import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { createStore } from "../core/store";
import { transport } from "../core/transport";
import type { Snapshot } from "../core/types";

export const isTauri = "__TAURI_INTERNALS__" in window;

export function useLive() {
  const [store] = useState(createStore);
  useEffect(() => transport.start(store.handlers), [store]);
  return useSyncExternalStore(store.subscribe, store.get);
}

export interface Pinned {
  /** SensorDescriptor.id */
  id: string;
  /** Anlık görüntüdeki indeks; sensör şu an yayınlanmıyorsa null (değer gösterilmez). */
  index: number | null;
  label: string;
}

/** Kalıcı kimlikleri anlık görüntüdeki sensörlere çevirir. */
export function resolvePinned(snap: Snapshot | null, ids: string[]): Pinned[] {
  const byId = new Map(snap?.sensors.map((s, i) => [s.desc.id, i]) ?? []);
  return ids.map((id) => {
    const index = byId.get(id) ?? null;
    const fallback = index !== null ? snap!.sensors[index].desc.label : (id.split("/").pop() ?? id);
    return { id, index, label: fallback };
  });
}

/** Kabuğa yalnızca bu sensörlerin güncellemelerini göndermesini söyler (servis yeniden başlarsa yeniden). */
export function useSubscription(snap: Snapshot | null, pinned: Pinned[]) {
  const key = useMemo(() => pinned.map((p) => p.index ?? -1).join(","), [pinned]);
  const epoch = snap?.epoch;
  useEffect(() => {
    if (epoch === undefined) return;
    const indices = key ? key.split(",").map(Number).filter((i) => i >= 0) : [];
    transport.subscribe(indices).catch(() => {});
  }, [key, epoch]);
}

export function useTheme(theme: string) {
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
}
