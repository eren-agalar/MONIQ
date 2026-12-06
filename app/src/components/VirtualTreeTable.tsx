// Sanallaştırılmış ağaç tablo: yalnızca görünen satırlar çizilir.
// Klavye: ↑/↓, PageUp/PageDown, Home/End, → aç / ilk çocuk, ← kapat / üst düğüm, Enter/Space aç-kapa,
// + / - / * (tümünü aç), Ctrl+A tümünü seç, Shift ile aralık seçimi. Fare: tık seçer, Ctrl+tık ekler,
// Shift+tık aralık, çift tık ya da ok simgesi aç-kapa; başlık ayraçları sürüklenerek sütun genişliği değişir.
// İsteğe bağlı: ek tuş komutları (seçime uygulanır), sağ tık menüsü, satır sürükle-bırak.

import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import type { FlatRow } from "../core/tree";

export interface Column {
  key: string;
  title: string;
  width: number;
  align?: "left" | "right";
  minWidth?: number;
}

interface Props {
  rows: FlatRow[];
  columns: Column[];
  rowHeight: number;
  renderCell(row: FlatRow, column: Column): ReactNode;
  onToggle(ids: string[], expand: boolean): void;
  onExpandBranch(row: FlatRow): void;
  onColumnResize(key: string, width: number): void;
  rowClass?(row: FlatRow): string;
  label: string;
  /** Tablonun işlemediği tuşlar; seçim (boşsa odak satırı) ile çağrılır. true dönerse tuş tüketilir. */
  onKeyCommand?(e: KeyboardEvent<HTMLDivElement>, selected: string[], focus: FlatRow | undefined): boolean;
  /** Sağ tık: satır seçili değilse önce yalnızca o seçilir. */
  onRowContextMenu?(e: MouseEvent, selected: string[], row: FlatRow): void;
  canDrag?(row: FlatRow): boolean;
  onDropRow?(dragId: string, target: FlatRow): void;
}

const HEADER_H = 22;

export function VirtualTreeTable(props: Props) {
  const { rows, columns, rowHeight, renderCell, onToggle, onExpandBranch, onColumnResize, rowClass, label } = props;
  const { onKeyCommand, onRowContextMenu, canDrag, onDropRow } = props;
  const scrollRef = useRef<HTMLDivElement>(null);
  const [focusId, setFocusId] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [anchorId, setAnchorId] = useState<string | null>(null);
  const [dragId, setDragId] = useState<string | null>(null);

  // Başlık, yatay kaydırmada satırlarla birlikte kaysın diye kaydırma alanının içinde (yapışkan) durur.
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 12,
    scrollMargin: HEADER_H,
    scrollPaddingStart: HEADER_H,
  });

  const indexOf = useCallback((id: string | null) => (id === null ? -1 : rows.findIndex((r) => r.node.id === id)), [rows]);
  const focusIndex = indexOf(focusId);

  // Odak satırı katlanarak kaybolursa en yakın üst düğüme geç.
  useEffect(() => {
    if (focusId !== null && focusIndex === -1 && rows.length > 0) setFocusId(rows[0].node.id);
  }, [focusId, focusIndex, rows]);

  const select = (i: number, mode: "single" | "toggle" | "range") => {
    const id = rows[i]?.node.id;
    if (!id) return;
    setFocusId(id);
    if (mode === "single") {
      setSelected(new Set([id]));
      setAnchorId(id);
    } else if (mode === "toggle") {
      const next = new Set(selected);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setSelected(next);
      setAnchorId(id);
    } else {
      const a = Math.max(0, indexOf(anchorId));
      const [lo, hi] = a < i ? [a, i] : [i, a];
      setSelected(new Set(rows.slice(lo, hi + 1).map((r) => r.node.id)));
    }
    virtualizer.scrollToIndex(i, { align: "auto" });
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (rows.length === 0) return;
    const cur = Math.max(0, focusIndex);
    const row = rows[cur];
    const page = Math.max(1, Math.floor((scrollRef.current?.clientHeight ?? rowHeight) / rowHeight) - 1);
    const mode = e.shiftKey ? "range" : "single";
    let handled = true;
    switch (e.key) {
      case "ArrowDown":
        select(Math.min(rows.length - 1, focusIndex < 0 ? 0 : cur + 1), mode);
        break;
      case "ArrowUp":
        select(Math.max(0, cur - 1), mode);
        break;
      case "PageDown":
        select(Math.min(rows.length - 1, cur + page), mode);
        break;
      case "PageUp":
        select(Math.max(0, cur - page), mode);
        break;
      case "Home":
        select(0, mode);
        break;
      case "End":
        select(rows.length - 1, mode);
        break;
      case "ArrowRight":
        if (row.hasChildren && !row.expanded) onToggle([row.node.id], true);
        else if (row.hasChildren) select(cur + 1, "single");
        break;
      case "ArrowLeft":
        if (row.hasChildren && row.expanded) onToggle([row.node.id], false);
        else if (row.parent) select(indexOf(row.parent), "single");
        break;
      case "Enter":
      case " ":
        if (row.hasChildren) onToggle([row.node.id], !row.expanded);
        break;
      case "+":
        if (row.hasChildren) onToggle([row.node.id], true);
        break;
      case "-":
        if (row.hasChildren) onToggle([row.node.id], false);
        break;
      case "*":
        onExpandBranch(row);
        break;
      case "a":
      case "A":
        if (e.ctrlKey) setSelected(new Set(rows.map((r) => r.node.id)));
        else handled = false;
        break;
      default:
        handled = false;
    }
    if (!handled && onKeyCommand) {
      const sel = selected.size > 0 ? rows.filter((r) => selected.has(r.node.id)).map((r) => r.node.id) : row ? [row.node.id] : [];
      handled = onKeyCommand(e, sel, focusIndex >= 0 ? row : undefined);
    }
    if (handled) e.preventDefault();
  };

  const onRowMouseDown = (e: MouseEvent, i: number) => {
    scrollRef.current?.focus({ preventScroll: true });
    if (e.button === 2 && selected.has(rows[i]?.node.id)) return; // sağ tık mevcut çoklu seçimi korur
    select(i,e.shiftKey ? "range" : e.ctrlKey ? "toggle" : "single");
  };

  const startResize = (e: MouseEvent, col: Column) => {
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const startW = col.width;
    const move = (ev: globalThis.MouseEvent) => onColumnResize(col.key, Math.max(col.minWidth ?? 40, startW + ev.clientX - startX));
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("col-resizing");
    };
    document.body.classList.add("col-resizing");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };

  const template = columns.map((c, i) => (i === 0 ? `minmax(${c.width}px, 1fr)` : `${c.width}px`)).join(" ");
  const totalMin = columns.reduce((a, c) => a + c.width, 0);
  const activeId = focusIndex >= 0 ? `row-${focusIndex}` : undefined;

  return (
    <div className="vtt" style={{ ["--vtt-cols" as string]: template, ["--vtt-min" as string]: `${totalMin}px`, ["--row-h" as string]: `${rowHeight}px`, ["--header-h" as string]: `${HEADER_H}px` }}>
      <div
        ref={scrollRef}
        className="vtt-body"
        tabIndex={0}
        role="treegrid"
        aria-label={label}
        aria-multiselectable="true"
        aria-activedescendant={activeId}
        onKeyDown={onKeyDown}
      >
        <div className="vtt-header" role="row">
          {columns.map((c) => (
            <div key={c.key} className={`vtt-hcell ${c.align === "right" ? "right" : ""}`} role="columnheader">
              <span>{c.title}</span>
              <div className="vtt-resizer" onMouseDown={(e) => startResize(e, c)} onDoubleClick={() => onColumnResize(c.key, c.minWidth ?? 80)} title="Sürükleyerek genişlet" />
            </div>
          ))}
        </div>
        <div style={{ height: virtualizer.getTotalSize(), position: "relative", minWidth: "var(--vtt-min)" }}>
          {virtualizer.getVirtualItems().map((v) => {
            const row = rows[v.index];
            const id = row.node.id;
            const cls = ["vtt-row", selected.has(id) ? "selected" : "", v.index === focusIndex ? "focused" : "", v.index % 2 ? "odd" : "", dragId === id ? "dragging" : "", rowClass?.(row) ?? ""].join(" ");
            return (
              <div
                key={id}
                id={`row-${v.index}`}
                className={cls}
                role="row"
                aria-level={row.depth + 1}
                aria-expanded={row.hasChildren ? row.expanded : undefined}
                aria-selected={selected.has(id)}
                style={{ transform: `translateY(${v.start - HEADER_H}px)` }}
                onMouseDown={(e) => onRowMouseDown(e, v.index)}
                onDoubleClick={() => row.hasChildren && onToggle([id], !row.expanded)}
                onContextMenu={(e) => {
                  if (!onRowContextMenu) return;
                  e.preventDefault();
                  let sel = rows.filter((r) => selected.has(r.node.id)).map((r) => r.node.id);
                  if (!selected.has(id)) {
                    select(v.index, "single");
                    sel = [id];
                  }
                  onRowContextMenu(e, sel, row);
                }}
                draggable={canDrag?.(row) ?? false}
                onDragStart={(e) => {
                  setDragId(id);
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", id);
                }}
                onDragEnd={() => setDragId(null)}
                onDragOver={(e) => {
                  if (dragId && dragId !== id && onDropRow) e.preventDefault();
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  if (dragId && onDropRow) onDropRow(dragId, row);
                  setDragId(null);
                }}
              >
                {columns.map((c, ci) => (
                  <div key={c.key} className={`vtt-cell ${c.align === "right" ? "right" : ""}`} role="gridcell">
                    {ci === 0 ? (
                      <div className="vtt-tree" style={{ paddingLeft: row.depth * 16 }}>
                        <span
                          className={`twisty ${row.hasChildren ? (row.expanded ? "open" : "closed") : ""}`}
                          onMouseDown={(e) => {
                            if (!row.hasChildren) return;
                            e.stopPropagation();
                            onToggle([id], !row.expanded);
                          }}
                        />
                        {renderCell(row, c)}
                      </div>
                    ) : (
                      renderCell(row, c)
                    )}
                  </div>
                ))}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
