// Canlı sensör deposu: anlık görüntü + delta güncellemeler. React'e useSyncExternalStore ile bağlanır.

import type { Link, ProviderInfo, Sample, Snapshot, Update } from "./types";

export interface State {
  link: Link;
  snapshot: Snapshot | null;
  /** Her güncellemede artar; tablo yeniden çizimi için. */
  version: number;
}

export function applyUpdate(s: Snapshot, u: Update): Snapshot | null {
  if (u.epoch !== s.epoch) return null; // servis yeniden başladı: yeni anlık görüntü gerekir
  const sensors = s.sensors.slice();
  for (const [i, sample] of u.changed) {
    const cur = sensors[i];
    if (cur) sensors[i] = { ...cur, sample: sample as Sample };
  }
  const providers: ProviderInfo[] = u.providers ?? s.providers;
  return { ...s, sensors, providers, tick: u.tick, uptime_s: u.uptime_s };
}

export function createStore() {
  let state: State = { link: { state: "connecting" }, snapshot: null, version: 0 };
  const listeners = new Set<() => void>();
  const set = (next: State) => {
    state = next;
    listeners.forEach((l) => l());
  };
  return {
    get: () => state,
    subscribe(l: () => void) {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    handlers: {
      link: (link: Link) => set({ ...state, link }),
      snapshot: (snapshot: Snapshot) => set({ ...state, snapshot, version: state.version + 1 }),
      update: (u: Update) => {
        if (!state.snapshot) return;
        const next = applyUpdate(state.snapshot, u);
        if (next) set({ ...state, snapshot: next, version: state.version + 1 });
      },
    },
  };
}

export type Store = ReturnType<typeof createStore>;
