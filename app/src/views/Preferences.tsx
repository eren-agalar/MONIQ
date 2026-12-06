// Ayarlar ekranı (Tools → Options…). Sekmeler:
// - Genel: tema, sıcaklık birimi, kullanım sınırı, durum çubuğu, overlay opaklığı (localStorage, anında).
// - Başlangıç ve tepsi: Windows ile başlat (kayıt defteri), kapatınca tepsiye küçült, tepsi sensör simgeleri.
// - Servis: okuma aralığı ve sağlayıcı aç/kapat (servis saklar, "Uygula" ile gönderilir).

import { useEffect, useMemo, useState } from "react";
import { Dialog } from "../components/Dialog";
import { THEMES, TRAY_COLORS, type Settings } from "../core/settings";
import { transport, type Autostart, type ServiceConfig, type ServiceConfigReply } from "../core/transport";
import type { ProviderStatus, Snapshot } from "../core/types";

type Tab = "general" | "startup" | "service";
const TABS: { id: Tab; label: string }[] = [
  { id: "general", label: "Genel" },
  { id: "startup", label: "Başlangıç ve tepsi" },
  { id: "service", label: "Servis" },
];

export const INTERVALS = [250, 500, 1000, 2000, 3000, 5000, 10000];

/** Sağlayıcı adlarının açıklaması; bilinmeyen ad olduğu gibi gösterilir. */
const PROVIDER_LABELS: Record<string, string> = {
  nvml: "NVIDIA NVML — GPU sıcaklık, saat, güç",
  "os-cpu": "Windows performans sayaçları — CPU yük ve saat",
  "os-memory": "Windows — bellek kullanımı",
  d3dkmt: "D3DKMT — GPU kullanımı ve bellek",
  smart: "S.M.A.R.T. — disk sağlığı ve sıcaklık",
  lhm: "LibreHardwareMonitor köprüsü — sıcaklık, voltaj, fan",
};

function statusText(s: ProviderStatus | undefined) {
  if (s === undefined) return "durum bilinmiyor";
  if (s === "Active") return "etkin";
  if (s === "Disabled") return "kapalı";
  return `kullanılamıyor: ${s.Unavailable}`;
}

interface Props {
  settings: Settings;
  update(patch: Partial<Settings> | ((s: Settings) => Partial<Settings>)): void;
  snapshot: Snapshot | null;
  offline: boolean;
  onClose(): void;
}

export function Preferences({ settings, update, snapshot, offline, onClose }: Props) {
  const [tab, setTab] = useState<Tab>("general");
  return (
    <Dialog title="Options" onClose={onClose}>
      <div className="tabs" role="tablist">
        {TABS.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={tab === t.id ? "active" : ""} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      <div className="tab-panel">
        {tab === "general" && <General settings={settings} update={update} />}
        {tab === "startup" && <Startup settings={settings} update={update} snapshot={snapshot} />}
        {tab === "service" && <Service snapshot={snapshot} offline={offline} />}
      </div>
    </Dialog>
  );
}

function General({ settings, update }: Pick<Props, "settings" | "update">) {
  return (
    <>
      <label>
        Tema{" "}
        <select value={settings.theme} onChange={(e) => update({ theme: e.target.value as Settings["theme"] })}>
          {THEMES.map((t) => (
            <option key={t.id} value={t.id}>
              {t.label}
            </option>
          ))}
        </select>
      </label>
      <fieldset>
        <legend>Sıcaklık birimi</legend>
        <label>
          <input type="radio" name="temp" checked={!settings.format.fahrenheit} onChange={() => update((s) => ({ format: { ...s.format, fahrenheit: false } }))} />
          Celsius (°C)
        </label>
        <label>
          <input type="radio" name="temp" checked={settings.format.fahrenheit} onChange={() => update((s) => ({ format: { ...s.format, fahrenheit: true } }))} />
          Fahrenheit (°F)
        </label>
      </fieldset>
      <label>
        <input type="checkbox" checked={settings.format.clampLoad} onChange={(e) => update((s) => ({ format: { ...s.format, clampLoad: e.target.checked } }))} />
        Kullanım değerlerini %100 ile sınırla
      </label>
      <label>
        <input type="checkbox" checked={settings.statusBar} onChange={(e) => update({ statusBar: e.target.checked })} />
        Durum çubuğunu göster
      </label>
      <label>
        <input type="checkbox" checked={settings.updates.check} onChange={(e) => update((s) => ({ updates: { ...s.updates, check: e.target.checked } }))} />
        Yeni sürümleri denetle (günde bir kez GitHub'a bakar, yalnızca haber verir)
      </label>
      <label>
        Overlay zemin opaklığı
        <input
          type="range"
          min={0}
          max={1}
          step={0.05}
          value={settings.overlay.opacity}
          onChange={(e) => update((s) => ({ overlay: { ...s.overlay, opacity: Number(e.target.value) } }))}
        />
        {Math.round(settings.overlay.opacity * 100)}%
      </label>
    </>
  );
}

function Startup({ settings, update, snapshot }: Pick<Props, "settings" | "update" | "snapshot">) {
  const [auto, setAuto] = useState<Autostart | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!transport.desktop) return;
    transport.getAutostart().then(setAuto, (e) => setError(String(e)));
  }, []);
  const setAutostart = (on: boolean) => transport.setAutostart(on).then((a) => (setAuto(a), setError(null)), (e) => setError(String(e)));

  const names = useMemo(() => new Map(snapshot?.sensors.map((s) => [s.desc.id, s.desc.label]) ?? []), [snapshot]);
  const sensors = settings.tray.sensors;
  const setSensors = (f: (l: Settings["tray"]["sensors"]) => Settings["tray"]["sensors"]) => update((s) => ({ tray: { ...s.tray, sensors: f(s.tray.sensors) } }));
  const desktopHint = transport.desktop ? undefined : "Yalnızca masaüstü uygulamasında";

  return (
    <>
      <label title={desktopHint}>
        <input type="checkbox" disabled={!auto} checked={auto?.enabled ?? false} onChange={(e) => void setAutostart(e.target.checked)} />
        Windows ile başlat (tepside küçültülmüş)
      </label>
      {auto?.stale && (
        <div className="warn-text">
          Kayıtlı başlangıç komutu bu uygulamayı göstermiyor (uygulama taşınmış olabilir).{" "}
          <button onClick={() => void setAutostart(true)}>Güncelle</button>
        </div>
      )}
      {error && <div className="warn-text">{error}</div>}
      {!transport.desktop && <div className="muted">Başlangıç ve tepsi ayarları yalnızca masaüstü uygulamasında çalışır.</div>}
      <label title={desktopHint}>
        <input type="checkbox" checked={settings.tray.closeToTray} onChange={(e) => update((s) => ({ tray: { ...s.tray, closeToTray: e.target.checked } }))} />
        Kapatınca tepsiye küçült (çıkış tepsi menüsünden)
      </label>
      <fieldset>
        <legend>Tepsi sensör simgeleri</legend>
        {sensors.length === 0 ? (
          <div className="muted">Sensöre sağ tıklayıp "Tepside göster" ile eklenir.</div>
        ) : (
          <ul className="item-list">
            {sensors.map((t) => (
              <li key={t.id}>
                <span title={t.id}>{names.get(t.id) ?? `${t.id} (bulunamadı)`}</span>
                <select
                  aria-label="Simge rengi"
                  value={t.color}
                  style={{ background: t.color }}
                  onChange={(e) => setSensors((l) => l.map((x) => (x.id === t.id ? { ...x, color: e.target.value } : x)))}
                >
                  {[...new Set([t.color, ...TRAY_COLORS])].map((c) => (
                    <option key={c} value={c} style={{ background: c }}>
                      {c}
                    </option>
                  ))}
                </select>
                <button onClick={() => setSensors((l) => l.filter((x) => x.id !== t.id))}>Kaldır</button>
              </li>
            ))}
          </ul>
        )}
      </fieldset>
    </>
  );
}

function Service({ snapshot, offline }: Pick<Props, "snapshot" | "offline">) {
  const [reply, setReply] = useState<ServiceConfigReply | null>(null);
  const [draft, setDraft] = useState<ServiceConfig | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (offline) return;
    transport.getServiceConfig().then(
      (r) => (setReply(r), setDraft(r.config), setError(null)),
      (e) => setError(String(e)),
    );
  }, [offline]);

  if (offline) return <div className="warn-text">Servis bağlı değil; servis ayarları okunamıyor ve değiştirilemiyor.</div>;
  if (!reply || !draft) return <div className="muted">{error ?? "Servis ayarları okunuyor…"}</div>;

  const sameSet = (a: string[], b: string[]) => a.length === b.length && a.every((x) => b.includes(x));
  const providersChanged = !sameSet(draft.disabled_providers, reply.config.disabled_providers);
  const changed = providersChanged || draft.interval_ms !== reply.config.interval_ms || draft.pci_ids_update !== reply.config.pci_ids_update;
  const status = new Map(snapshot?.providers.map((p) => [p.name, p.status]) ?? []);
  const intervals = INTERVALS.includes(draft.interval_ms) ? INTERVALS : [...INTERVALS, draft.interval_ms].sort((a, b) => a - b);

  const apply = async () => {
    setBusy(true);
    try {
      const r = await transport.setServiceConfig(draft);
      setReply(r);
      setDraft(r.config);
      setError(null);
      setNote(providersChanged ? "Uygulandı. Sensörler yeniden algılanıyor…" : "Uygulandı.");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <label>
        Okuma aralığı{" "}
        <select value={draft.interval_ms} onChange={(e) => setDraft({ ...draft, interval_ms: Number(e.target.value) })}>
          {intervals.map((ms) => (
            <option key={ms} value={ms}>
              {ms < 1000 ? `${ms} ms` : `${ms / 1000} s`}
            </option>
          ))}
        </select>
      </label>
      <div className="muted">Kısa aralık daha çok işlemci zamanı kullanır. Aralık değişince grafik geçmişi temizlenir.</div>
      <fieldset>
        <legend>Sensör sağlayıcıları</legend>
        <ul className="provider-list">
          {reply.providers.map((name) => {
            const on = !draft.disabled_providers.includes(name);
            return (
              <li key={name}>
                <label>
                  <input
                    type="checkbox"
                    checked={on}
                    onChange={() =>
                      setDraft({ ...draft, disabled_providers: on ? [...draft.disabled_providers, name] : draft.disabled_providers.filter((x) => x !== name) })
                    }
                  />
                  {PROVIDER_LABELS[name] ?? name}
                </label>
                <span className="muted">{statusText(status.get(name))}</span>
              </li>
            );
          })}
        </ul>
      </fieldset>
      <label>
        <input type="checkbox" checked={draft.pci_ids_update ?? false} onChange={(e) => setDraft({ ...draft, pci_ids_update: e.target.checked })} />
        GPU kod adı veri tabanını ayda bir güncelle (pci-ids.ucw.cz)
      </label>
      <div className="muted">Kapalıyken servis internete bağlanmaz; uygulamayla gelen veri tabanı kullanılır.</div>
      <div className="muted">
        Ayarlar servis tarafından saklanır ve tüm pencerelere uygulanır. Sağlayıcı değişikliği sensörleri yeniden algılar; Min/Max/Ortalama sıfırlanır.
      </div>
      {error && <div className="warn-text">{error}</div>}
      {note && !changed && <div className="ok-text">{note}</div>}
      <div className="row-end">
        <button disabled={!changed || busy} onClick={() => setDraft(reply.config)}>
          Geri al
        </button>
        <button disabled={!changed || busy} onClick={() => void apply()}>
          Uygula
        </button>
      </div>
    </>
  );
}
