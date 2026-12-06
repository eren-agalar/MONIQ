import { describe, expect, it } from "vitest";
import type { InfoNode } from "../../core/types";
import { branchNodeIds, defaultCollapsed, filterTree, flattenInfo, infoReport, pathTo, visibleSections } from "./model";

const node = (id: string, label: string, children: InfoNode[] = [], rows: [string, string][] = []): InfoNode => ({
  id,
  label,
  kind: "x",
  sections: rows.length ? [{ title: "General", rows: rows.map(([key, value]) => ({ key, value })) }] : [],
  children,
});

const tree = node("pc", "PC", [
  node("cpu", "Central Processor(s)", [node("cpu/0", "Ryzen", [], [["Socket", "AM5"], ["Cores", "8"]])]),
  node("bus", "Bus", [node("pci", "PCI Bus", [node("br", "Bridge", [node("gpu", "RTX", [], [["Link", "x16"]])])])]),
]);

describe("systemInfo modeli", () => {
  it("arama eşleşen düğümü ve atalarını tutar", () => {
    const f = filterTree(tree, "am5");
    expect(f.children.map((c) => c.id)).toEqual(["cpu"]);
    expect(f.children[0].children[0].id).toBe("cpu/0");
    expect(filterTree(tree, "yok").children).toEqual([]);
    expect(filterTree(tree, "  ")).toBe(tree);
  });

  it("aramada yalnızca eşleşen satırlar gösterilir", () => {
    const cpu = tree.children[0].children[0];
    expect(visibleSections(cpu, "am5")[0].rows.map((r) => r.key)).toEqual(["Socket"]);
    expect(visibleSections(cpu, "ryzen")[0].rows).toHaveLength(2);
  });

  it("yol ve düzleştirme", () => {
    expect(pathTo(tree, "gpu").map((n) => n.label)).toEqual(["PC", "Bus", "PCI Bus", "Bridge", "RTX"]);
    expect(pathTo(tree, "yok")).toEqual([]);
    const collapsed = new Set(defaultCollapsed(tree));
    expect([...collapsed]).toEqual(["pci", "br"]);
    expect(flattenInfo(tree, collapsed).map((r) => r.node.id)).toEqual(["pc", "cpu", "cpu/0", "bus", "pci"]);
    expect(branchNodeIds(tree)).toEqual(["cpu", "bus", "pci", "br"]);
  });

  it("metin raporu bölümleri yol başlığıyla yazar", () => {
    const r = infoReport(tree, "MONIQ");
    expect(r).toContain("=== PC > Central Processor(s) > Ryzen ===");
    expect(r).toContain("  Socket  AM5");
  });
});
