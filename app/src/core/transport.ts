// Veri kaynağı: Tauri kabuğu (uygulama) ya da geliştirme sunucusundaki köprü (tarayıcı önizlemesi).
// İkisi de aynı servise (named pipe) bağlanır; arayüz motoru doğrudan çağırmaz.

import type { Link, Snapshot, SystemInfo, Update } from "./types";

export interface Handlers {
  link(l: Link): void;
  snapshot(s: Snapshot): void;
  update(u: Update): void;
}

export interface Transport {
  start(h: Handlers): () => void;
  resetStats(): Promise<void>;
  /** Metni dosyaya kaydeder; kullanıcı vazgeçerse null. */
  saveText(defaultName: string, text: string): Promise<string | null>;
  /** CSV logu açar ve başlığı yazar; kullanıcı vazgeçerse null. */
  openLog(defaultName: string, header: string): Promise<LogSink | null>;
  /** Yardımcı pencere: yalnızca bu sensörlerin güncellemelerini al. */
  subscribe(indices: number[]): Promise<void>;
  /** Servis geçmişi (en eskiden en yeniye). */
  history(index: number, samples: number): Promise<(number | null)[]>;
  openAux(kind: AuxKind): Promise<void>;
  closeAux(kind: AuxKind): Promise<void>;
  /** Servis ayarları (tüm istemcilere ortak, servis saklar). */
  getServiceConfig(): Promise<ServiceConfigReply>;
  setServiceConfig(config: ServiceConfig): Promise<ServiceConfigReply>;
  /** systemInfo bilgi ağacı (servis istek üzerine toplar). */
  systemInfo(): Promise<SystemInfo>;
  /** Masaüstüne özgü: tarayıcı önizlemesinde `desktop` false, bu çağrılar hata verir ya da etkisizdir. */
  desktop: boolean;
  getAutostart(): Promise<Autostart>;
  setAutostart(enabled: boolean): Promise<Autostart>;
  setCloseToTray(enabled: boolean): Promise<void>;
  setTraySensors(sensors: TraySensor[], fahrenheit: boolean): Promise<void>;
  /** GitHub Releases'ta yeni sürüm var mı; yoksa null. */
  checkUpdate(): Promise<UpdateInfo | null>;
  /** Bulunan sürümü indirir, imzasını doğrular ve kurucuyu başlatır. */
  installUpdate(): Promise<void>;
}

export interface UpdateInfo {
  version: string;
  current: string;
  notes: string | null;
  date: string | null;
}

export interface ServiceConfig {
  interval_ms: number;
  disabled_providers: string[];
  /** GPU kod adı veri tabanını ayda bir pci-ids.ucw.cz'den güncelle (varsayılan kapalı). */
  pci_ids_update: boolean;
}

export interface ServiceConfigReply {
  config: ServiceConfig;
  /** Servisin bildiği tüm sağlayıcılar. */
  providers: string[];
}

export interface Autostart {
  enabled: boolean;
  /** Kayıtlı komut bu uygulamayı göstermiyor (taşınmış olabilir). */
  stale: boolean;
}

export interface TraySensor {
  id: string;
  color: string;
}

export type AuxKind = "overlay" | "compact";

export interface LogSink {
  path: string;
  append(text: string): Promise<void>;
  close(): Promise<void>;
}

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function tauriTransport(): Transport {
  return {
    start(h) {
      let disposed = false;
      const unlisten: (() => void)[] = [];
      void (async () => {
        // Modüller ve dinleyiciler paralel kurulur (açılışta sıralı IPC gidiş-dönüşlerini önler).
        const [{ getCurrentWebviewWindow }, { invoke }] = await Promise.all([import("@tauri-apps/api/webviewWindow"), import("@tauri-apps/api/core")]);
        // Pencereye özel dinleyici: kabuk güncellemeleri pencere etiketine göre süzer (overlay yalnızca kendi sensörlerini alır).
        const win = getCurrentWebviewWindow();
        unlisten.push(
          ...(await Promise.all([
            win.listen<Link>("moniq://link", (e) => h.link(e.payload)),
            win.listen<Snapshot>("moniq://snapshot", (e) => h.snapshot(e.payload)),
            win.listen<Update>("moniq://update", (e) => h.update(e.payload)),
          ])),
        );
        // Dinleyiciler kurulmadan önce gelmiş durumu al.
        const st = await invoke<{ link: Link; snapshot: Snapshot | null }>("current_state");
        if (disposed) return;
        h.link(st.link);
        if (st.snapshot) h.snapshot(st.snapshot);
      })();
      return () => {
        disposed = true;
        unlisten.forEach((u) => u());
      };
    },
    async resetStats() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("reset_stats");
    },
    async saveText(defaultName, text) {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({ defaultPath: defaultName, filters: [{ name: "Text", extensions: ["txt"] }] });
      if (!path) return null;
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("write_text_file", { path, contents: text });
      return path;
    },
    async openLog(defaultName, header) {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({ defaultPath: defaultName, filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (!path) return null;
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("write_text_file", { path, contents: header });
      return {
        path,
        append: (contents) => invoke("append_text_file", { path, contents }),
        close: async () => {},
      };
    },
    async subscribe(indices) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_subscription", { sensors: indices });
    },
    async history(index, samples) {
      const { invoke } = await import("@tauri-apps/api/core");
      return (await invoke<{ values: (number | null)[] }>("history", { index, samples })).values;
    },
    async openAux(kind) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("open_aux", { kind });
    },
    async closeAux(kind) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("close_aux", { kind });
    },
    async getServiceConfig() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<ServiceConfigReply>("get_service_config");
    },
    async setServiceConfig(config) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<ServiceConfigReply>("set_service_config", { config });
    },
    async systemInfo() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SystemInfo>("system_info");
    },
    desktop: true,
    async getAutostart() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<Autostart>("get_autostart");
    },
    async setAutostart(enabled) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<Autostart>("set_autostart", { enabled });
    },
    async setCloseToTray(enabled) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_close_to_tray", { enabled });
    },
    async setTraySensors(sensors, fahrenheit) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_tray_sensors", { sensors, fahrenheit });
    },
    async checkUpdate() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<UpdateInfo | null>("check_update");
    },
    async installUpdate() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("install_update");
    },
  };
}

/** Geliştirme köprüsü (dev/service-bridge.ts): SSE ile olaylar, POST ile komutlar. */
function download(name: string, text: string, type: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type }));
  a.download = name;
  a.click();
  URL.revokeObjectURL(a.href);
}

function devTransport(): Transport {
  return {
    start(h) {
      const es = new EventSource("/__moniq/events");
      es.addEventListener("link", (e) => h.link(JSON.parse((e as MessageEvent).data)));
      es.addEventListener("snapshot", (e) => h.snapshot(JSON.parse((e as MessageEvent).data)));
      es.addEventListener("update", (e) => h.update(JSON.parse((e as MessageEvent).data)));
      es.onerror = () => h.link({ state: "disconnected", error: "geliştirme köprüsüne ulaşılamıyor" });
      return () => es.close();
    },
    async resetStats() {
      const r = await fetch("/__moniq/reset", { method: "POST" });
      if (!r.ok) throw new Error(await r.text());
    },
    async saveText(defaultName, text) {
      download(defaultName, text, "text/plain;charset=utf-8");
      return defaultName;
    },
    // Tarayıcı dosyaya ekleme yapamaz: log bellekte toplanır, durdurulunca indirilir.
    async openLog(defaultName, header) {
      const parts = [header];
      return {
        path: defaultName,
        append: async (t) => void parts.push(t),
        close: async () => download(defaultName, parts.join(""), "text/csv;charset=utf-8"),
      };
    },
    // Önizlemede süzme yok: tarayıcı tüm güncellemeleri alır, görünüm kendi sensörlerini seçer.
    async subscribe() {},
    async history(index, samples) {
      const r = await fetch(`/__moniq/history?index=${index}&samples=${samples}`);
      if (!r.ok) throw new Error(await r.text());
      return (await r.json()).values;
    },
    async openAux(kind) {
      window.open(`/?view=${kind}`, `moniq-${kind}`, kind === "overlay" ? "width=230,height=150" : "width=300,height=480");
    },
    async closeAux() {},
    async getServiceConfig() {
      const r = await fetch("/__moniq/config");
      if (!r.ok) throw new Error(await r.text());
      return r.json();
    },
    async setServiceConfig(config) {
      const r = await fetch("/__moniq/config", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(config) });
      if (!r.ok) throw new Error(await r.text());
      return r.json();
    },
    async systemInfo() {
      const r = await fetch("/__moniq/sysinfo");
      if (!r.ok) throw new Error(await r.text());
      return r.json();
    },
    desktop: false,
    async getAutostart() {
      throw new Error(DESKTOP_ONLY);
    },
    async setAutostart() {
      throw new Error(DESKTOP_ONLY);
    },
    async setCloseToTray() {},
    async setTraySensors() {},
    async checkUpdate() {
      throw new Error(DESKTOP_ONLY);
    },
    async installUpdate() {
      throw new Error(DESKTOP_ONLY);
    },
  };
}

const DESKTOP_ONLY = "yalnızca masaüstü uygulamasında";

export const transport: Transport = isTauri ? tauriTransport() : devTransport();
