// Uygulama menü çubuğu: tıklayınca açılır, açıkken üzerine gelmek menü değiştirir.
// Klavye: Alt ya da F10 ilk menüye odaklanır; ←/→ menü değiştirir, ↑/↓ öğe seçer, Enter çalıştırır, Esc kapatır.

import { useEffect, useRef, useState, type KeyboardEvent } from "react";

export type MenuItem =
  | { type: "separator" }
  | { type?: "item"; label: string; shortcut?: string; checked?: boolean; disabled?: boolean; hint?: string; action(): void };

export interface Menu {
  label: string;
  items: MenuItem[];
}

const actionable = (it: MenuItem): it is Extract<MenuItem, { label: string }> => it.type !== "separator" && !it.disabled;

export function MenuBar({ menus }: { menus: Menu[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const [active, setActive] = useState(-1);
  const barRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open === null) return;
    const close = (e: globalThis.MouseEvent) => {
      if (!barRef.current?.contains(e.target as Node)) setOpen(null);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "F10" || (e.key === "Alt" && !e.repeat)) {
        e.preventDefault();
        setOpen((o) => (o === null ? 0 : null));
        setActive(-1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (open !== null) barRef.current?.querySelector<HTMLElement>(".menu-dropdown")?.focus();
  }, [open]);

  const run = (it: MenuItem) => {
    if (!actionable(it)) return;
    setOpen(null);
    it.action();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (open === null) return;
    const items = menus[open].items;
    const step = (dir: number) => {
      let i = active;
      for (let n = 0; n < items.length; n++) {
        i = (i + dir + items.length) % items.length;
        if (actionable(items[i])) return setActive(i);
      }
    };
    const handled = ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Enter", "Escape"].includes(e.key);
    if (e.key === "ArrowDown") step(1);
    if (e.key === "ArrowUp") step(-1);
    if (e.key === "ArrowRight") (setOpen((open + 1) % menus.length), setActive(-1));
    if (e.key === "ArrowLeft") (setOpen((open - 1 + menus.length) % menus.length), setActive(-1));
    if (e.key === "Enter" && active >= 0) run(items[active]);
    if (e.key === "Escape") setOpen(null);
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  return (
    <div className="menubar" ref={barRef} role="menubar" onKeyDown={onKeyDown}>
      {menus.map((m, mi) => (
        <div key={m.label} className="menu">
          <button
            className={`menu-title ${open === mi ? "open" : ""}`}
            role="menuitem"
            aria-haspopup="true"
            aria-expanded={open === mi}
            onMouseDown={(e) => {
              e.preventDefault();
              setOpen(open === mi ? null : mi);
              setActive(-1);
            }}
            onMouseEnter={() => open !== null && (setOpen(mi), setActive(-1))}
          >
            {m.label}
          </button>
          {open === mi && (
            <div className="menu-dropdown" role="menu" tabIndex={-1}>
              {m.items.map((it, ii) =>
                it.type === "separator" ? (
                  <div key={ii} className="menu-sep" role="separator" />
                ) : (
                  <div
                    key={ii}
                    role={it.checked === undefined ? "menuitem" : "menuitemcheckbox"}
                    aria-checked={it.checked}
                    aria-disabled={it.disabled}
                    title={it.hint}
                    className={`menu-item ${it.disabled ? "disabled" : ""} ${ii === active ? "active" : ""}`}
                    onMouseEnter={() => setActive(ii)}
                    onMouseUp={() => run(it)}
                  >
                    <span className="menu-check">{it.checked ? "✓" : ""}</span>
                    <span className="menu-label">{it.label}</span>
                    <span className="menu-shortcut">{it.shortcut ?? ""}</span>
                  </div>
                ),
              )}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
