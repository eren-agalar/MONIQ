// Ağaç tablo modeli: düğümler ve görünür satırlara düzleştirme.

export interface TreeNode {
  id: string;
  label: string;
  /** Satır türü; görünüm simge ve stil seçmek için kullanır. */
  type: string;
  /** Yaprak düğümlerde sensör indeksi (Snapshot.sensors). */
  sensor?: number;
  children: TreeNode[];
}

export interface FlatRow {
  node: TreeNode;
  depth: number;
  parent: string | null;
  expanded: boolean;
  hasChildren: boolean;
}

/** Katlanmamış düğümlerin altını sırayla düzleştirir. Varsayılan açık: yalnızca `collapsed` kapalıdır. */
export function flatten(roots: TreeNode[], collapsed: ReadonlySet<string>): FlatRow[] {
  const out: FlatRow[] = [];
  const walk = (n: TreeNode, depth: number, parent: string | null) => {
    const hasChildren = n.children.length > 0;
    const expanded = hasChildren && !collapsed.has(n.id);
    out.push({ node: n, depth, parent, expanded, hasChildren });
    if (expanded) for (const c of n.children) walk(c, depth + 1, n.id);
  };
  for (const r of roots) walk(r, 0, null);
  return out;
}

/** Bir düğümün altındaki tüm iç düğüm kimlikleri (kendisi dahil). */
export function branchIds(n: TreeNode): string[] {
  const ids: string[] = [];
  const walk = (x: TreeNode) => {
    if (x.children.length === 0) return;
    ids.push(x.id);
    x.children.forEach(walk);
  };
  walk(n);
  return ids;
}

/** "Thread #10" "Thread #2"den sonra gelsin diye sayı duyarlı karşılaştırma. */
export const naturalCompare = new Intl.Collator("en", { numeric: true, sensitivity: "base" }).compare;

/** Verilen düğümlerin altındaki sensör yapraklarının kimlikleri (sıra korunur, tekrar yok). */
export function leafIds(roots: TreeNode[], ids: string[]): string[] {
  const byId = new Map<string, TreeNode>();
  const index = (n: TreeNode) => {
    byId.set(n.id, n);
    n.children.forEach(index);
  };
  roots.forEach(index);
  const out = new Set<string>();
  const walk = (n: TreeNode) => (n.sensor !== undefined ? out.add(n.id) : n.children.forEach(walk));
  ids.forEach((id) => byId.has(id) && walk(byId.get(id)!));
  return [...out];
}
