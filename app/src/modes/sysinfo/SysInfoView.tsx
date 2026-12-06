// systemInfo görünümü: solda donanım ağacı, sağda seçili düğümün "Feature / Description" tablosu,
// altta ağaç yolu. Veri servisten istek üzerine gelir (canlı değer yoktur); "Yenile" yeniden toplar.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from "react";
import { ContextMenu } from "../../components/ContextMenu";
import { Icon } from "../../components/icons";
import type { MenuItem } from "../../components/MenuBar";
import type { InfoSettings } from "../../core/settings";
import type { InfoNode, InfoSection, SystemInfo } from "../../core/types";
import { branchNodeIds, filterTree, findNode, flattenInfo, nodeText, pathTo, sectionText, visibleSections } from "./model";

interface Props {
  info: SystemInfo | null;
  loading: boolean;
  error: string | null;
  filter: string;
  settings: InfoSettings;
  onChange(patch: Partial<InfoSettings>): void;
  onRefresh(): void;
  onMessage(m: string): void;
}

/** Tür adı → simge (components/icons.tsx). */
const ICONS: Record<string, string> = {
  computer: "computer",
  "category:cpu": "device:Cpu",
  cpu: "device:Cpu",
  "category:motherboard": "device:Motherboard",
  motherboard: "device:Motherboard",
  "category:memory": "device:Memory",
  "memory-module": "device:MemoryModule",
  "category:video": "device:Gpu",
  gpu: "device:Gpu",
  "category:drives": "device:Storage",
  drive: "device:Storage",
  "category:bus": "info:bus",
  bus: "info:bus",
  pci: "info:bus",
  "category:monitor": "info:monitor",
  monitor: "info:monitor",
  "category:audio": "info:audio",
  audio: "info:audio",
  "category:network": "info:network",
  network: "info:network",
  "category:ports": "info:usb",
  usb: "info:usb",
  port: "info:usb",
  "category:battery": "info:battery",
};

/** Pano API'si izin vermezse (bazı web görünümleri) gizli metin alanıyla eski kopyalama yolu denenir. */
function legacyCopy(text: string) {
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  const ok = document.execCommand("copy");
  ta.remove();
  return ok;
}

function copy(text: string, onMessage: (m: string) => void, what: string) {
  navigator.clipboard.writeText(text).then(
    () => onMessage(`${what} panoya kopyalandı`),
    (e) => onMessage(legacyCopy(text) ? `${what} panoya kopyalandı` : `Kopyalanamadı: ${e}`),
  );
}

/** Sürüklenerek genişlik değiştiren ayraç. */
function useDrag(onMove: (dx: number) => void) {
  return (e: ReactMouseEvent) => {
    e.preventDefault();
    const x0 = e.clientX;
    const move = (ev: MouseEvent) => onMove(ev.clientX - x0);
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("col-resizing");
    };
    document.body.classList.add("col-resizing");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
}

export function SysInfoView({ info, loading, error, filter, settings, onChange, onRefresh, onMessage }: Props) {
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const treeRef = useRef<HTMLDivElement>(null);

  const root = useMemo(() => (info ? filterTree(info.root, filter) : null), [info, filter]);
  // Arama varken eşleşmeler görünsün diye katlanmış düğümler açılır.
  const collapsed = useMemo(() => new Set(filter.trim() ? [] : settings.collapsed), [settings.collapsed, filter]);
  const rows = useMemo(() => (root ? flattenInfo(root, collapsed) : []), [root, collapsed]);
  const selected = (root && findNode(root, settings.selected)) ?? root;
  const path = root && selected ? pathTo(root, selected.id) : [];

  useEffect(() => {
    treeRef.current?.querySelector(".si-node.selected")?.scrollIntoView({ block: "nearest" });
  }, [selected?.id]);
  const dragTree = useDragWidth(settings.treeWidth, 180, 900, (treeWidth) => onChange({ treeWidth }));
  const dragKey = useDragWidth(settings.keyWidth, 120, 700, (keyWidth) => onChange({ keyWidth }));

  if (!info) {
    return (
      <div className="empty">
        {loading ? "Donanım bilgisi toplanıyor…" : error ? `Donanım bilgisi alınamadı: ${error}` : "Donanım bilgisi yok."}
        {!loading && (
          <>
            {" "}
            <button onClick={onRefresh}>Yeniden dene</button>
          </>
        )}
      </div>
    );
  }
  if (!root || !selected) return null;

  const select = (id: string) => onChange({ selected: id });
  const toggle = (n: InfoNode) => {
    if (n.children.length === 0) return;
    const set = new Set(settings.collapsed);
    if (set.has(n.id)) set.delete(n.id);
    else set.add(n.id);
    onChange({ collapsed: [...set] });
  };
  const expandAll = (expand: boolean) => onChange({ collapsed: expand ? [] : branchNodeIds(info.root) });

  const onTreeKey = (e: ReactKeyboardEvent) => {
    const i = rows.findIndex((r) => r.node.id === selected.id);
    const row = rows[i];
    if (!row) return;
    if (e.key === "ArrowDown" && i < rows.length - 1) select(rows[i + 1].node.id);
    else if (e.key === "ArrowUp" && i > 0) select(rows[i - 1].node.id);
    else if (e.key === "ArrowRight") {
      if (row.node.children.length && !row.expanded) toggle(row.node);
      else if (row.expanded) select(row.node.children[0].id);
    } else if (e.key === "ArrowLeft") {
      if (row.expanded) toggle(row.node);
      else if (path.length > 1) select(path[path.length - 2].id);
    } else if (e.key === "Home") select(rows[0].node.id);
    else if (e.key === "End") select(rows[rows.length - 1].node.id);
    else if (e.key === "Enter") toggle(row.node);
    else return;
    e.preventDefault();
  };

  const treeMenu = (e: ReactMouseEvent, n: InfoNode) => {
    e.preventDefault();
    select(n.id);
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Copy", action: () => copy(nodeText(n), onMessage, `"${n.label}"`) },
        { type: "separator" },
        { label: "Expand All", action: () => expandAll(true) },
        { label: "Collapse All", action: () => expandAll(false) },
        { type: "separator" },
        { label: "Refresh", action: onRefresh },
      ],
    });
  };

  const rowMenu = (e: ReactMouseEvent, s: InfoSection, key: string, value: string) => {
    e.preventDefault();
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Copy Line", action: () => copy(`${key}\t${value}`, onMessage, "Satır") },
        { label: "Copy Value", action: () => copy(value, onMessage, "Değer") },
        { label: "Copy Section", action: () => copy(sectionText(s), onMessage, `"${s.title}" bölümü`) },
        { label: "Copy All", action: () => copy(nodeText(selected), onMessage, `"${selected.label}"`) },
      ],
    });
  };

  const sections = visibleSections(selected, filter);

  return (
    <div className="si-view">
      <div className="si-panes" style={{ gridTemplateColumns: `${settings.treeWidth}px 5px minmax(0, 1fr)` }}>
        <div ref={treeRef} className="si-tree" role="tree" aria-label="Donanım ağacı" tabIndex={0} onKeyDown={onTreeKey}>
          {rows.map(({ node, depth, expanded }) => (
            <div
              key={node.id}
              role="treeitem"
              aria-level={depth + 1}
              aria-selected={node.id === selected.id}
              aria-expanded={node.children.length ? expanded : undefined}
              className={`si-node ${node.id === selected.id ? "selected" : ""} ${depth === 1 ? "category" : ""}`}
              style={{ paddingLeft: 4 + depth * 16 }}
              title={node.label}
              onClick={() => select(node.id)}
              onDoubleClick={() => toggle(node)}
              onContextMenu={(e) => treeMenu(e, node)}
            >
              <span
                className={`twisty ${node.children.length ? (expanded ? "open" : "closed") : ""}`}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(node);
                }}
              />
              <Icon name={ICONS[node.kind] ?? "category:other"} />
              <span className="si-label">{node.label}</span>
            </div>
          ))}
        </div>
        <div className="si-split" role="separator" aria-orientation="vertical" aria-label="Ağaç genişliği" onMouseDown={dragTree} />
        <div className="si-detail">
          <table className="si-table">
            <colgroup>
              <col style={{ width: settings.keyWidth }} />
              <col />
            </colgroup>
            <thead>
              <tr>
                <th>
                  Feature
                  <span className="si-col-resizer" onMouseDown={dragKey} />
                </th>
                <th>Description</th>
              </tr>
            </thead>
            <tbody>
              {sections.map((s) => (
                <SectionRows key={s.title} s={s} onRowMenu={rowMenu} />
              ))}
              {sections.length === 0 && selected.children.length > 0 && (
                <>
                  <tr className="si-section">
                    <td colSpan={2}>{selected.label}</td>
                  </tr>
                  {selected.children.map((c) => (
                    <tr key={c.id} className="si-row si-link" onClick={() => select(c.id)} onDoubleClick={() => select(c.id)}>
                      <td colSpan={2}>
                        <Icon name={ICONS[c.kind] ?? "category:other"} /> {c.label}
                      </td>
                    </tr>
                  ))}
                </>
              )}
              {sections.length === 0 && selected.children.length === 0 && (
                <tr>
                  <td colSpan={2} className="muted">
                    {filter.trim() ? "Bu düğümde aramayla eşleşen satır yok." : "Bu kaynak bilgi bildirmedi."}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
      <div className="si-path">
        <span className="si-path-text" title={path.map((n) => n.label).join(" > ")}>
          {path.map((n) => n.label).join(" > ")}
        </span>
        {info.issues.length > 0 && (
          <span className="status-warn" title={info.issues.map((i) => `${i.source}: ${i.message}`).join("\n")}>
            ⚠ {info.issues.length} kaynak okunamadı
          </span>
        )}
        <span className="muted">{loading ? "Toplanıyor…" : `${info.elapsed_ms} ms`}</span>
        <button disabled={loading} onClick={onRefresh} title="Donanım bilgisini yeniden topla">
          Yenile
        </button>
      </div>
      {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    </div>
  );
}

/** CPUID özellik bayraklarının değeri: var/yok simgesi. */
const FLAG_ICON: Record<string, string> = { Present: "flag:yes", "Not Present": "flag:no", Supported: "flag:yes", "Not Supported": "flag:no" };

function SectionRows({ s, onRowMenu }: { s: InfoSection; onRowMenu(e: ReactMouseEvent, s: InfoSection, key: string, value: string): void }) {
  return (
    <>
      <tr className="si-section">
        <td colSpan={2}>{s.title}</td>
      </tr>
      {s.rows.map((r, i) => (
        <tr key={`${r.key}-${i}`} className="si-row" onContextMenu={(e) => onRowMenu(e, s, r.key, r.value)}>
          <td className="si-key" title={r.key}>
            {FLAG_ICON[r.value] && <Icon name={FLAG_ICON[r.value]} />}
            {r.key}
          </td>
          <td className="si-value">{r.value}</td>
        </tr>
      ))}
    </>
  );
}

/** Başlangıç genişliğinden sürüklemeyle yeni genişlik (sınırlar içinde). */
function useDragWidth(width: number, min: number, max: number, set: (w: number) => void) {
  const start = useRef(width);
  const drag = useDrag((dx) => set(Math.round(Math.min(max, Math.max(min, start.current + dx)))));
  return (e: ReactMouseEvent) => {
    start.current = width;
    drag(e);
  };
}
