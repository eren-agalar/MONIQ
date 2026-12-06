// MODE 1 — HWMonitor Mode: Sensor / Value / Min / Max sütunlu ağaç tablo.

import { useMemo, useState } from "react";
import { ContextMenu } from "../../components/ContextMenu";
import type { MenuItem } from "../../components/MenuBar";
import { formatValue, type FormatOptions } from "../../core/format";
import { branchIds, flatten, leafIds, type FlatRow, type TreeNode } from "../../core/tree";
import type { Snapshot } from "../../core/types";
import { Icon } from "../../components/icons";
import { VirtualTreeTable, type Column } from "../../components/VirtualTreeTable";

const BASE_COLUMNS: Column[] = [
  { key: "sensor", title: "Sensor", width: 230, minWidth: 120 },
  // Referansta değer sütunları sola hizalı.
  { key: "value", title: "Value", width: 96, minWidth: 50 },
  { key: "min", title: "Min", width: 96, minWidth: 50 },
  { key: "max", title: "Max", width: 96, minWidth: 50 },
];

interface Props {
  snapshot: Snapshot;
  tree: TreeNode[];
  format: FormatOptions;
  collapsed: string[];
  widths: Record<string, number>;
  offline: boolean;
  onCollapsedChange(next: string[]): void;
  onWidthChange(key: string, width: number): void;
  pinItems(sensorNodeIds: string[]): MenuItem[];
}

export function HwMonitorView({ snapshot, tree, format, collapsed, widths, offline, onCollapsedChange, onWidthChange, pinItems }: Props) {
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const collapsedSet = useMemo(() => new Set(collapsed), [collapsed]);
  const rows = useMemo(() => flatten(tree, collapsedSet), [tree, collapsedSet]);
  const columns = BASE_COLUMNS.map((c) => ({ ...c, width: widths[c.key] ?? c.width }));

  const toggle = (ids: string[], expand: boolean) => {
    const next = new Set(collapsedSet);
    ids.forEach((id) => (expand ? next.delete(id) : next.add(id)));
    onCollapsedChange([...next]);
  };

  const renderCell = (row: FlatRow, col: Column) => {
    const n = row.node;
    if (col.key === "sensor") {
      return (
        <span className={`cell-label ${n.type === "sensor" ? "" : "branch"}`} title={n.label}>
          {n.type !== "sensor" && <Icon name={n.type} />}
          {n.label}
        </span>
      );
    }
    if (n.sensor === undefined) return null;
    const s = snapshot.sensors[n.sensor];
    const v = col.key === "value" ? s.sample.value : col.key === "min" ? s.sample.min : s.sample.max;
    const text = formatValue(v, s.desc.unit, s.desc.kind, format);
    const stale = col.key === "value" && s.sample.stale;
    return (
      <span className={stale ? "stale" : ""} title={stale ? "Son okumada değer alınamadı; son geçerli değer gösteriliyor" : undefined}>
        {text}
      </span>
    );
  };

  return (
    <div className={`hwm-view ${offline ? "offline" : ""}`}>
      <VirtualTreeTable
        label="Sensörler"
        rows={rows}
        columns={columns}
        rowHeight={21}
        renderCell={renderCell}
        onToggle={toggle}
        onExpandBranch={(row) => toggle(branchIds(row.node), true)}
        onColumnResize={onWidthChange}
        rowClass={(row) => (row.node.type === "sensor" ? "leaf" : `branch depth-${Math.min(row.depth, 3)}`)}
        onRowContextMenu={(e, sel) => setMenu({ x: e.clientX, y: e.clientY, items: pinItems(leafIds(tree, sel)) })}
      />
      {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    </div>
  );
}
