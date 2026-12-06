// Sağ tık menüsü: fare konumunda açılır, dış tık / Esc kapatır; ↑/↓ gezinme, Enter çalıştırır.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { MenuItem } from "./MenuBar";

type Item = Extract<MenuItem, { label: string }>;
const actionable = (it: MenuItem): it is Item => it.type !== "separator" && !it.disabled;

export function ContextMenu({ x, y, items, onClose }: { x: number; y: number; items: MenuItem[]; onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(-1);
  const [pos, setPos] = useState({ x, y });

  // Pencere kenarından taşmasın.
  useLayoutEffect(() => {
    const r = ref.current?.getBoundingClientRect();
    if (!r) return;
    setPos({ x: Math.max(0, Math.min(x, window.innerWidth - r.width - 2)), y: Math.max(0, Math.min(y, window.innerHeight - r.height - 2)) });
    ref.current?.focus();
  }, [x, y]);

  useEffect(() => {
    const close = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && onClose();
    window.addEventListener("mousedown", close);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);

  const run = (it: MenuItem) => {
    if (!actionable(it)) return;
    onClose();
    it.action();
  };

  const step = (d: number) => {
    for (let k = 1; k <= items.length; k++) {
      const i = (active + d * k + items.length * 2) % items.length;
      if (actionable(items[i])) return setActive(i);
    }
  };

  return (
    <div
      ref={ref}
      className="menu-dropdown context-menu"
      role="menu"
      tabIndex={-1}
      style={{ position: "fixed", left: pos.x, top: pos.y }}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") onClose();
        else if (e.key === "ArrowDown") step(1);
        else if (e.key === "ArrowUp") step(-1);
        else if (e.key === "Enter" && active >= 0) run(items[active]);
        else return;
        e.preventDefault();
      }}
    >
      {items.map((it, i) =>
        it.type === "separator" ? (
          <div key={i} className="menu-sep" role="separator" />
        ) : (
          <div
            key={i}
            role="menuitemcheckbox"
            aria-checked={it.checked ?? false}
            aria-disabled={it.disabled ?? false}
            title={it.hint}
            className={`menu-item ${i === active ? "active" : ""} ${it.disabled ? "disabled" : ""}`}
            onMouseEnter={() => setActive(i)}
            onClick={() => run(it)}
          >
            <span className="menu-check">{it.checked ? "✓" : ""}</span>
            <span>{it.label}</span>
            <span className="menu-shortcut">{it.shortcut ?? ""}</span>
          </div>
        ),
      )}
    </div>
  );
}
