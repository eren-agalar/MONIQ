// Ana pencere: mod çubuğu (systemMonitoring / systemInfo), menü, aktif mod görünümü, durum çubuğu, log ve iletişim kutuları.

import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import logoUrl from "../brand/moniq-logo.png";
import markUrl from "../brand/moniq-mark-64.png";
import { MODE_LABELS, PRODUCT_NAME, PRODUCT_VERSION, type ModeId } from "./brand";
import { Dialog } from "./components/Dialog";
import { MenuBar, type Menu, type MenuItem } from "./components/MenuBar";
import { csvHeader, csvRow } from "./core/logger";
import { OVERLAY_MAX, THEMES, TRAY_COLORS, TRAY_MAX, UPDATE_INTERVAL_MS, useSettings } from "./core/settings";
import { fitWindowToMode } from "./core/modeWindow";
import { createStore } from "./core/store";
import { transport, type LogSink, type UpdateInfo } from "./core/transport";
import type { SystemInfo } from "./core/types";
import { branchIds } from "./core/tree";
import { HwMonitorView } from "./modes/hwmonitor/HwMonitorView";
import { buildTree } from "./modes/hwmonitor/model";
import { buildReport } from "./modes/hwmonitor/report";
import { branchNodeIds, defaultCollapsed, findNode, infoReport } from "./modes/sysinfo/model";
import { SysInfoView } from "./modes/sysinfo/SysInfoView";
import { Preferences } from "./views/Preferences";

const store = createStore();
const isTauri = "__TAURI_INTERNALS__" in window;

/** Dosya adı için yerel zaman damgası: 2026-12-05-07-47-24. */
function stamp(d = new Date()) {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}-${p(d.getMinutes())}-${p(d.getSeconds())}`;
}

function formatUptime(s: number) {
  return `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

/** Logodaki "M" işareti (app/brand/, logodan üretilir). */
function BrandMark() {
  return <img className="brand-mark" src={markUrl} alt="" aria-hidden="true" />;
}

export function App() {
  const state = useSyncExternalStore(store.subscribe, store.get);
  const [settings, update, updateInfo] = useSettings();
  const [filter, setFilter] = useState("");
  const [dialog, setDialog] = useState<"options" | "about" | "update" | null>(null);
  const [available, setAvailable] = useState<UpdateInfo | null>(null);
  const [updateState, setUpdateState] = useState<{ busy: boolean; error: string | null }>({ busy: false, error: null });
  const log = useRef<{ sink: LogSink; indices: number[]; epoch: number; tick: number } | null>(null);
  const [logging, setLogging] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [info, setInfo] = useState<{ data: SystemInfo | null; loading: boolean; error: string | null }>({ data: null, loading: false, error: null });

  useEffect(() => transport.start(store.handlers), []);
  // Güncelleme: günde en çok bir kez otomatik denetlenir; bulunursa yalnızca durum çubuğunda haber verilir.
  const autoCheck = settings.updates.check;
  useEffect(() => {
    if (!isTauri || !autoCheck) return;
    const tick = () => {
      const last = JSON.parse(localStorage.getItem("moniq.hwmonitor.v1") ?? "{}")?.updates?.lastCheck ?? 0;
      if (Date.now() - last < UPDATE_INTERVAL_MS) return;
      update((s) => ({ updates: { ...s.updates, lastCheck: Date.now() } }));
      transport.checkUpdate().then(setAvailable, () => {});
    };
    const first = window.setTimeout(tick, 10_000);
    const every = window.setInterval(tick, 60 * 60 * 1000);
    return () => (window.clearTimeout(first), window.clearInterval(every));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoCheck]);
  const checkNow = async () => {
    flash("Güncelleme denetleniyor…");
    try {
      const u = await transport.checkUpdate();
      update((s) => ({ updates: { ...s.updates, lastCheck: Date.now() } }));
      setAvailable(u);
      if (u) setDialog("update");
      else flash(`${PRODUCT_NAME} güncel (${PRODUCT_VERSION}).`);
    } catch (e) {
      flash(`Güncelleme denetlenemedi: ${e}`);
    }
  };
  const installNow = async () => {
    setUpdateState({ busy: true, error: null });
    try {
      await transport.installUpdate(); // Windows'ta kurucu başlar ve uygulama kapanır.
    } catch (e) {
      setUpdateState({ busy: false, error: String(e) });
    }
  };
  useEffect(() => {
    document.documentElement.dataset.theme = settings.theme;
  }, [settings.theme]);
  // Tepsi: kabuk ayarları bellekte tutar; her açılışta ve değişiklikte yeniden bildirilir.
  useEffect(() => {
    transport.setCloseToTray(settings.tray.closeToTray).catch(() => {});
  }, [settings.tray.closeToTray]);
  useEffect(() => {
    transport.setTraySensors(settings.tray.sensors, settings.format.fahrenheit).catch((e) => flash(`Tepsi simgesi ayarlanamadı: ${e}`));
  }, [settings.tray.sensors, settings.format.fahrenheit]);

  const snap = state.snapshot;
  const mode = settings.mode;
  // systemInfo'da pencere sağa doğru genişler, systemMonitoring'de eski boyutuna döner.
  useEffect(() => {
    void fitWindowToMode(mode);
  }, [mode]);

  // systemInfo: servis istek üzerine toplar; görünüm ilk açıldığında ve "Yenile" ile istenir.
  const loadInfo = async () => {
    setInfo((i) => ({ ...i, loading: true }));
    try {
      const data = await transport.systemInfo();
      setInfo({ data, loading: false, error: null });
      // İlk açılışta (ya da saklı seçim artık ağaçta yoksa) kök seçili, PCI/USB gibi derin dallar kapalı.
      updateInfo((s) => (findNode(data.root, s.selected) ? {} : { selected: data.root.id, collapsed: defaultCollapsed(data.root) }));
    } catch (e) {
      setInfo((i) => ({ ...i, loading: false, error: String(e) }));
    }
  };
  const connected = state.link.state === "connected";
  useEffect(() => {
    if (mode === "info" && connected && !info.data && !info.loading) void loadInfo();
  }, [mode, connected]);
  const tree = useMemo(() => (snap && mode === "monitor" ? buildTree(snap, filter) : []), [snap, filter, mode]);
  const offline = state.link.state !== "connected";

  const flash = (m: string) => {
    setMessage(m);
    window.setTimeout(() => setMessage((cur) => (cur === m ? null : cur)), 4000);
  };

  const save = async () => {
    const now = new Date();
    const name = `${PRODUCT_NAME}-${mode === "info" ? "sysinfo-" : ""}${stamp(now)}.txt`;
    let text: string;
    if (mode === "info") {
      if (!info.data) return flash("Kaydedilecek donanım bilgisi yok");
      text = infoReport(info.data.root, `${PRODUCT_NAME} ${PRODUCT_VERSION} — System Information — ${now.toLocaleString()}`);
    } else {
      if (!snap) return flash("Kaydedilecek veri yok");
      text = buildReport(snap, buildTree(snap), settings.format, PRODUCT_NAME, PRODUCT_VERSION, now);
    }
    try {
      const path = await transport.saveText(name, text);
      if (path) flash(`Kaydedildi: ${path}`);
    } catch (e) {
      flash(`Kaydedilemedi: ${e}`);
    }
  };

  const clearMinMax = async () => {
    try {
      await transport.resetStats();
      flash("Min/Max sıfırlandı");
    } catch (e) {
      flash(`Sıfırlanamadı: ${e}`);
    }
  };

  const expandAll = (expand: boolean) => {
    if (mode === "monitor") update({ collapsed: expand ? [] : tree.flatMap((t) => branchIds(t)).filter((id) => !id.startsWith("c:")) });
    else updateInfo({ collapsed: expand || !info.data ? [] : branchNodeIds(info.data.root) });
  };

  // CSV logu: sütunlar (o anda yayınlanan tüm sensörler) başlarken sabitlenir.
  const stopLog = async (why?: string) => {
    const l = log.current;
    if (!l) return;
    log.current = null;
    setLogging(null);
    try {
      await l.sink.close();
      flash(why ?? `Log durduruldu: ${l.sink.path}`);
    } catch (e) {
      flash(`Log kapatılamadı: ${e}`);
    }
  };
  const startLog = async () => {
    if (!snap) return flash("Loglanacak veri yok");
    const indices = snap.sensors.map((_, i) => i);
    const labelOf = (i: number) => snap.sensors[i].desc.label;
    const name = `${PRODUCT_NAME}-log-${stamp()}.csv`;
    try {
      const sink = await transport.openLog(name, csvHeader(snap, indices, labelOf, settings.format));
      if (!sink) return;
      log.current = { sink, indices, epoch: snap.epoch, tick: -1 };
      setLogging(sink.path);
      flash(`Loglanıyor (${indices.length} sensör): ${sink.path}`);
    } catch (e) {
      flash(`Log başlatılamadı: ${e}`);
    }
  };
  const toggleLog = () => void (log.current ? stopLog() : startLog());

  useEffect(() => {
    const l = log.current;
    if (!l || !snap || snap.tick === l.tick) return;
    if (snap.epoch !== l.epoch) return void stopLog("Servis yeniden başladı; log durduruldu (sensör listesi değişmiş olabilir)");
    l.tick = snap.tick;
    l.sink.append(csvRow(snap, l.indices, new Date(), settings.format)).catch((e) => void stopLog(`Log yazılamadı, durduruldu: ${e}`));
  }, [snap]);

  const setMode = (m: ModeId) => update({ mode: m });

  // Overlay / Compact View: sensörler kalıcı kimlikle saklanır, ekleyince pencere açılır.
  const openAux = (kind: "overlay" | "compact") => transport.openAux(kind).catch((e) => flash(`Pencere açılamadı: ${e}`));
  const pinItems = (nodeIds: string[]): MenuItem[] => {
    const ids = nodeIds.filter((id) => id.startsWith("s:")).map((id) => id.slice(2));
    const has = (list: string[]) => ids.length > 0 && ids.every((id) => list.includes(id));
    const inOverlay = has(settings.overlay.sensors);
    const inCompact = has(settings.compact.sensors);
    const toggleOverlay = () => {
      if (inOverlay) return update((s) => ({ overlay: { ...s.overlay, sensors: s.overlay.sensors.filter((x) => !ids.includes(x)) } }));
      const next = [...new Set([...settings.overlay.sensors, ...ids])];
      if (next.length > OVERLAY_MAX) return flash(`Overlay en çok ${OVERLAY_MAX} sensör gösterir (şu an ${settings.overlay.sensors.length})`);
      update((s) => ({ overlay: { ...s.overlay, sensors: next } }));
      void openAux("overlay");
    };
    const toggleCompact = () => {
      if (inCompact) return update((s) => ({ compact: { ...s.compact, sensors: s.compact.sensors.filter((x) => !ids.includes(x)) } }));
      update((s) => ({ compact: { ...s.compact, sensors: [...new Set([...s.compact.sensors, ...ids])] } }));
      void openAux("compact");
    };
    const tray = settings.tray.sensors.map((t) => t.id);
    const inTray = has(tray);
    const toggleTray = () => {
      if (inTray) return update((s) => ({ tray: { ...s.tray, sensors: s.tray.sensors.filter((t) => !ids.includes(t.id)) } }));
      const add = ids.filter((id) => !tray.includes(id));
      if (tray.length + add.length > TRAY_MAX) return flash(`Tepside en çok ${TRAY_MAX} sensör simgesi olabilir (şu an ${tray.length})`);
      update((s) => ({ tray: { ...s.tray, sensors: [...s.tray.sensors, ...add.map((id, i) => ({ id, color: TRAY_COLORS[(tray.length + i) % TRAY_COLORS.length] }))] } }));
    };
    return [
      { label: "Overlay'de göster", checked: inOverlay, disabled: ids.length === 0, action: toggleOverlay },
      { label: "Compact View'da göster", checked: inCompact, disabled: ids.length === 0, action: toggleCompact },
      {
        label: "Tepside göster",
        checked: inTray,
        disabled: ids.length === 0 || !transport.desktop,
        hint: transport.desktop ? undefined : "Yalnızca masaüstü uygulamasında",
        action: toggleTray,
      },
    ];
  };

  const exit = async () => {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().close();
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void save();
      } else if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
      } else if (e.ctrlKey && (e.key === "1" || e.key === "2")) {
        e.preventDefault();
        setMode(e.key === "1" ? "monitor" : "info");
      } else if (e.key === "F5") {
        e.preventDefault(); // web görünümünün yeniden yüklemesini engelle
        toggleLog();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const later = "Sonraki bir aşamada eklenecek";
  const menus: Menu[] = [
    {
      label: "File",
      items: [
        mode === "info"
          ? { label: "Save System Information…", shortcut: "Ctrl+S", disabled: !info.data, action: () => void save() }
          : { label: "Save Monitoring Data…", shortcut: "Ctrl+S", disabled: !snap, action: () => void save() },
        { type: "separator" },
        { label: "Exit", disabled: !isTauri, hint: isTauri ? undefined : "Tarayıcı önizlemesinde yok", action: () => void exit() },
      ],
    },
    {
      label: "View",
      items: [
        { label: "Clear Min/Max", disabled: offline, action: () => void clearMinMax() },
        { label: "Expand All", action: () => expandAll(true) },
        { label: "Collapse All", action: () => expandAll(false) },
        { type: "separator" },
        ...THEMES.map((t) => ({ label: `Theme: ${t.label}`, checked: settings.theme === t.id, action: () => update({ theme: t.id }) })),
        { type: "separator" },
        ...(Object.keys(MODE_LABELS) as ModeId[]).map((m, i) => ({ label: MODE_LABELS[m], shortcut: `Ctrl+${i + 1}`, checked: mode === m, action: () => setMode(m) })),
        { type: "separator" },
        { label: "Mini Overlay", action: () => void openAux("overlay") },
        {
          label: "Overlay: Tıklama Geçirgen",
          checked: settings.overlay.clickThrough,
          hint: "Açıkken overlay fareyi alttaki pencereye geçirir; buradan kapatılır",
          action: () => update((s) => ({ overlay: { ...s.overlay, clickThrough: !s.overlay.clickThrough } })),
        },
        { label: "Overlay'i Kapat", disabled: !isTauri, action: () => void transport.closeAux("overlay") },
        { label: "Compact View", action: () => void openAux("compact") },
        { type: "separator" },
        { label: "Status Bar", checked: settings.statusBar, action: () => update((s) => ({ statusBar: !s.statusBar })) },
        { label: "Graphs Window", disabled: true, hint: later, action: () => {} },
      ],
    },
    {
      label: "Tools",
      items: [
        { label: logging ? "Stop Logging" : "Start Logging", shortcut: "F5", disabled: !snap && !logging, action: toggleLog },
        { label: "Refresh System Information", disabled: offline || info.loading, action: () => void loadInfo() },
        { label: "Options…", action: () => setDialog("options") },
      ],
    },
    {
      label: "Help",
      items: [
        { label: "Güncellemeleri denetle…", disabled: !isTauri, hint: isTauri ? undefined : "Tarayıcı önizlemesinde yok", action: () => void checkNow() },
        { label: `About ${PRODUCT_NAME}…`, action: () => setDialog("about") },
      ],
    },
  ];

  const unavailable = snap?.providers.filter((p) => typeof p.status === "object") ?? [];
  const linkText =
    state.link.state === "connected" ? "Ready" : state.link.state === "connecting" ? "Servise bağlanılıyor…" : `Servis bağlantısı yok: ${state.link.error}`;

  return (
    <div className="app">
      <header className="topbar">
        <BrandMark />
        <span className="product">{PRODUCT_NAME}</span>
        <div className="mode-switch" role="tablist" aria-label="Görünüm modu">
          {(Object.keys(MODE_LABELS) as ModeId[]).map((m, i) => (
            <button key={m} role="tab" aria-selected={mode === m} className={mode === m ? "active" : ""} title={`${MODE_LABELS[m]} (Ctrl+${i + 1})`} onClick={() => setMode(m)}>
              {MODE_LABELS[m]}
            </button>
          ))}
        </div>
        <input
          ref={searchRef}
          className="search"
          type="search"
          placeholder="Ara (Ctrl+F)"
          aria-label={mode === "info" ? "Donanım bilgisinde ara" : "Sensör ara"}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => e.key === "Escape" && setFilter("")}
        />
      </header>
      <MenuBar menus={menus} />
      <main className="content">
        {offline && (
          <div className="banner" role="status">
            {state.link.state === "disconnected" ? (
              <>
                <strong>Sensör servisine bağlanılamıyor.</strong> {state.link.error}
                {snap ? " Son alınan değerler gri gösteriliyor." : ""} Servis çalışmıyorsa: <code>moniq-service console</code> ya da kurulu servisi başlatın. Yeniden
                deneniyor…
              </>
            ) : (
              "Servise bağlanılıyor…"
            )}
          </div>
        )}
        {mode === "info" ? (
          <SysInfoView
            info={info.data}
            loading={info.loading}
            error={info.error ?? (offline && !info.data ? "servis bağlı değil" : null)}
            filter={filter}
            settings={settings.info}
            onChange={updateInfo}
            onRefresh={() => void loadInfo()}
            onMessage={flash}
          />
        ) : snap ? (
          tree.length > 0 ? (
            <HwMonitorView
              snapshot={snap}
              tree={tree}
              format={settings.format}
              collapsed={settings.collapsed}
              widths={settings.widths}
              offline={offline}
              onCollapsedChange={(collapsed) => update({ collapsed })}
              onWidthChange={(k, w) => update((s) => ({ widths: { ...s.widths, [k]: w } }))}
              pinItems={pinItems}
            />
          ) : (
            <div className="empty">{filter ? `"${filter}" ile eşleşen sensör yok.` : "Servis hiç sensör bildirmedi."}</div>
          )
        ) : null}
      </main>
      {settings.statusBar && (
        <footer className="statusbar">
          <span className="status-main" role="status">
            {message ?? linkText}
          </span>
          {logging && (
            <span className="status-log" title={logging}>
              ● LOG
            </span>
          )}
          {unavailable.length > 0 && (
            <span
              className="status-warn"
              title={unavailable.map((p) => `${p.name}: ${typeof p.status === "string" ? "" : p.status.Unavailable}`).join("\n")}
            >
              ⚠ {unavailable.length} kaynak kullanılamıyor
            </span>
          )}
          {available && (
            <button className="status-update" title={`Yeni sürüm: ${available.version} (kurulu: ${available.current})`} onClick={() => setDialog("update")}>
              ⬆ {available.version} mevcut
            </button>
          )}
          {snap && <span className="status-cell">{snap.sensors.length} sensör</span>}
          {snap && (
            <span className="status-cell" title="Son Min/Max sıfırlamasından (ya da servis başlangıcından) bu yana">
              {formatUptime(snap.uptime_s)}
            </span>
          )}
        </footer>
      )}

      {dialog === "options" && (
        <Preferences settings={settings} update={update} snapshot={snap} offline={offline} onClose={() => setDialog(null)} />
      )}
      {dialog === "update" && available && (
        <Dialog title="Güncelleme" onClose={() => setDialog(null)}>
          <div className="update-dialog">
            <p>
              <strong>
                {PRODUCT_NAME} {available.version}
              </strong>{" "}
              yayımlandı{available.date ? ` (${available.date})` : ""}. Kurulu sürüm: {available.current}.
            </p>
            {available.notes && <pre className="update-notes">{available.notes}</pre>}
            <p className="muted">
              Paket GitHub Releases'tan indirilir ve imzası doğrulanmadan kurulmaz. Kurulum yönetici onayı ister; uygulama ve servis kurulum sırasında
              yeniden başlar.
            </p>
            {updateState.error && <div className="warn-text">{updateState.error}</div>}
            <div className="row-end">
              <button disabled={updateState.busy} onClick={() => setDialog(null)}>
                Sonra
              </button>
              <button disabled={updateState.busy} onClick={() => void installNow()}>
                {updateState.busy ? "İndiriliyor…" : "İndir ve kur"}
              </button>
            </div>
          </div>
        </Dialog>
      )}
      {dialog === "about" && (
        <Dialog title={`About ${PRODUCT_NAME}`} onClose={() => setDialog(null)}>
          <div className="about">
            <img className="about-logo" src={logoUrl} alt={`${PRODUCT_NAME} logosu`} />
            <div>
              <div className="about-name">
                {PRODUCT_NAME} {PRODUCT_VERSION}
              </div>
              <p>Donanım sensör izleme. Değerler yerel sensör servisinden okunur; desteklenmeyen sensörler gösterilmez.</p>
              <p>Bileşenler: LibreHardwareMonitorLib (MPL-2.0, ayrı süreçte), PawnIO sürücüsü (ayrıca kurulur), Tauri, React.</p>
              <p>
                Copyright (C) 2026 MONIQ. Bu program özgür yazılımdır: GNU Genel Kamu Lisansı sürüm 3 ya da (seçiminize göre) daha
                sonraki bir sürümün koşullarıyla dağıtabilir ve değiştirebilirsiniz. HİÇBİR GARANTİSİ YOKTUR. Lisans metni kurulum
                klasöründeki LICENSE.txt dosyasındadır; üçüncü taraf bileşenler THIRD-PARTY-NOTICES.txt dosyasındadır.
              </p>
            </div>
          </div>
        </Dialog>
      )}
    </div>
  );
}
