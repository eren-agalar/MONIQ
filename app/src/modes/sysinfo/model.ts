// systemInfo bilgi ağacı yardımcıları: arama süzgeci, yol, düzleştirme ve metin raporu.

import type { InfoNode, InfoSection } from "../../core/types";

const has = (text: string, f: string) => text.toLowerCase().includes(f);

function sectionMatches(s: InfoSection, f: string) {
  return has(s.title, f) || s.rows.some((r) => has(r.key, f) || has(r.value, f));
}

/** Etiketi ya da satırlarından biri aramayla eşleşen düğümleri (ve atalarını) tutar. Kök her zaman kalır. */
export function filterTree(root: InfoNode, filter: string): InfoNode {
  const f = filter.trim().toLowerCase();
  if (!f) return root;
  const walk = (n: InfoNode): InfoNode | null => {
    const children = n.children.map(walk).filter((c): c is InfoNode => c !== null);
    const self = has(n.label, f) || n.sections.some((s) => sectionMatches(s, f));
    return self || children.length > 0 ? { ...n, children } : null;
  };
  return walk(root) ?? { ...root, children: [] };
}

/** Arama varken yalnızca eşleşen satırlar (bölüm başlığı eşleşirse bölümün tamamı). */
export function visibleSections(n: InfoNode, filter: string): InfoSection[] {
  const f = filter.trim().toLowerCase();
  if (!f || has(n.label, f)) return n.sections;
  return n.sections
    .map((s) => (has(s.title, f) ? s : { ...s, rows: s.rows.filter((r) => has(r.key, f) || has(r.value, f)) }))
    .filter((s) => s.rows.length > 0);
}

/** Kökten düğüme kadar etiketler; bulunamazsa boş. */
export function pathTo(root: InfoNode, id: string): InfoNode[] {
  if (root.id === id) return [root];
  for (const c of root.children) {
    const p = pathTo(c, id);
    if (p.length) return [root, ...p];
  }
  return [];
}

export function findNode(root: InfoNode, id: string | null): InfoNode | null {
  if (!id) return null;
  return pathTo(root, id).pop() ?? null;
}

export interface InfoRow {
  node: InfoNode;
  depth: number;
  expanded: boolean;
}

/** Katlanmamış düğümlerin görünür sırası. */
export function flattenInfo(root: InfoNode, collapsed: ReadonlySet<string>): InfoRow[] {
  const out: InfoRow[] = [];
  const walk = (n: InfoNode, depth: number) => {
    const expanded = n.children.length > 0 && !collapsed.has(n.id);
    out.push({ node: n, depth, expanded });
    if (expanded) n.children.forEach((c) => walk(c, depth + 1));
  };
  walk(root, 0);
  return out;
}

/** Çocuğu olan tüm düğümler (kök hariç): "tümünü daralt" için. */
export function branchNodeIds(root: InfoNode): string[] {
  const ids: string[] = [];
  const walk = (n: InfoNode) => {
    if (n.children.length === 0) return;
    if (n !== root) ids.push(n.id);
    n.children.forEach(walk);
  };
  walk(root);
  return ids;
}

/** İlk açılışta yalnızca kök ve kategoriler açık: daha derin dallar (PCI, USB ağaçları) kapalı başlar. */
export function defaultCollapsed(root: InfoNode): string[] {
  const ids: string[] = [];
  const walk = (n: InfoNode, depth: number) => {
    if (n.children.length > 0 && depth >= 2) ids.push(n.id);
    n.children.forEach((c) => walk(c, depth + 1));
  };
  walk(root, 0);
  return ids;
}

export function sectionText(s: InfoSection): string {
  const w = Math.max(0, ...s.rows.map((r) => r.key.length));
  return [`[${s.title}]`, ...s.rows.map((r) => `  ${r.key.padEnd(w)}  ${r.value}`)].join("\n");
}

export function nodeText(n: InfoNode): string {
  return [n.label, ...n.sections.map(sectionText)].join("\n");
}

/** Tüm ağacın düz metin raporu (Dosya → Kaydet). */
export function infoReport(root: InfoNode, header: string): string {
  const out: string[] = [header, ""];
  const walk = (n: InfoNode, path: string[]) => {
    const p = [...path, n.label];
    if (n.sections.length) {
      out.push(`=== ${p.join(" > ")} ===`, ...n.sections.map(sectionText), "");
    }
    n.children.forEach((c) => walk(c, p));
  };
  walk(root, []);
  return out.join("\n");
}
