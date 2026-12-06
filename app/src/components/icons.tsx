// MONIQ'in kendi çizgi ikonları (16×16). Referans uygulamaların ikonları kullanılmaz.

const paths: Record<string, string> = {
  computer: "M2 3h12v8H2z M6 14h4 M8 11v3",
  "device:Motherboard": "M2.5 2.5h11v11h-11z M5 5h3v3H5z M10 5v1 M10 8v1 M5 11h6",
  "device:Cpu": "M4 4h8v8H4z M6.5 6.5h3v3h-3z M6 1.5v2 M10 1.5v2 M6 12.5v2 M10 12.5v2 M1.5 6h2 M1.5 10h2 M12.5 6h2 M12.5 10h2",
  "device:Gpu": "M1.5 4h13v7h-13z M4.5 7.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0 M10 6.5h2.5 M10 8.5h2.5 M3 11v2",
  "device:Memory": "M1.5 5h13v5h-13z M4 7h1.5 M7.25 7h1.5 M10.5 7h1.5 M3 10v2 M6 10v2 M10 10v2 M13 10v2",
  "device:MemoryModule": "M1.5 5h13v5h-13z M4 7h1.5 M7.25 7h1.5 M10.5 7h1.5",
  "device:Storage": "M2.5 3h11v10h-11z M2.5 10h11 M11 11.5h1",
  "info:bus": "M2 4h12 M2 8h12 M2 12h12 M5 4v8 M11 4v8",
  "info:monitor": "M1.5 2.5h13v8.5h-13z M8 11v2.5 M5 13.5h6",
  "info:audio": "M2.5 6h2.5l3.5-3v10l-3.5-3H2.5z M11 5.5a3.5 3.5 0 0 1 0 5 M12.8 3.8a6 6 0 0 1 0 8.4",
  "info:network": "M5.5 1.5h5v4h-5z M8 5.5v3 M2 8.5h12 M2 8.5v2 M8 8.5v2 M14 8.5v2 M1 10.5h2v3H1z M7 10.5h2v3H7z M13 10.5h2v3h-2z",
  "info:usb": "M8 1.5v10 M6.5 3L8 1.5 9.5 3 M8 9.5L4.5 7V5.5 M8 8l3.5-2V4.5 M3.8 4.5h1.4v1.4H3.8z M10.8 3.5h1.4v1h-1.4z M8 11.5m-1.5 0a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0",
  "info:battery": "M1.5 4.5h11.5v7h-11.5z M13 6.5h1.5v3H13 M3.5 6.5v3 M6 6.5v3 M8.5 6.5v3",
  "device:Network": "M5.5 1.5h5v4h-5z M8 5.5v3 M2 8.5h12 M2 8.5v2 M8 8.5v2 M14 8.5v2 M1 10.5h2v3H1z M7 10.5h2v3H7z M13 10.5h2v3h-2z",
  "category:voltages": "M9 1.5L4 9h4l-1 5.5L12 7H8z",
  "category:temperatures": "M7 2.5a1.5 1.5 0 0 1 3 0v6.5a3 3 0 1 1 -3 0z M8.5 6v5",
  "category:fans": "M8 8m-1.2 0a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0 M8 6.8C7 4 7.5 2 9.5 2.5 M9.2 8.6c2.6 1.2 3.6 3 1.8 4.2 M6.8 8.6c-2.4 1.4 -4.4 .9 -4 -1.2",
  "category:fanspwm": "M2 12V9h3V5h3v4h3V3h3v9",
  "category:currents": "M2 8c2-4 4-4 6 0s4 4 6 0",
  "category:powers": "M8 1.5c.5 2.5 3.8 4.2 3.8 7.8a3.8 3.8 0 0 1 -7.6 0c0-1.9 1-3 1.9-3.8.2 1.2.8 1.9 1.5 2.1C7.2 5.6 7.4 3.4 8 1.5z",
  "category:clocks": "M8 8m-5.5 0a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0 -11 0 M8 5v3l2 1.5",
  "category:utilization": "M2.5 11a5.5 5.5 0 0 1 11 0 M8 11l2.5-3.5",
  "category:data": "M3 4c0-1.1 2.2-2 5-2s5 .9 5 2v8c0 1.1-2.2 2-5 2s-5-.9-5-2z M3 4c0 1.1 2.2 2 5 2s5-.9 5-2 M3 8c0 1.1 2.2 2 5 2s5-.9 5-2",
  "category:levels": "M3 13V9 M6.5 13V6 M10 13V8 M13.5 13V3",
  "category:counters": "M5.5 2l-1 12 M11.5 2l-1 12 M2.5 6h11 M2 10.5h11",
  "category:performance": "M8 1.5l5.5 2v4c0 3.2-2.4 5.6-5.5 7-3.1-1.4-5.5-3.8-5.5-7v-4z M8 5v3.5 M8 10.5v.5",
  "category:speed": "M1.8 11.5a6.2 6.2 0 0 1 12.4 0 M8 11.5l3.2-4.2 M3.6 7.2l1 .8 M8 5.3v1.2 M12.4 7.2l-1 .8",
  "flag:yes": "M8 8m-6 0a6 6 0 1 0 12 0a6 6 0 1 0 -12 0 M5.2 8.2l2 2 3.6-4",
  "flag:no": "M8 8m-6 0a6 6 0 1 0 12 0a6 6 0 1 0 -12 0 M5.8 5.8l4.4 4.4 M10.2 5.8l-4.4 4.4",
  "category:other": "M8 8m-5.5 0a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0 -11 0",
};

// Kategori ikonlarının renkleri (sarı şimşek gerilim, kırmızı termometre, turuncu alev güç…); `fill` dolu çizilir.
const tints: Record<string, { color: string; fill?: boolean }> = {
  "category:voltages": { color: "#e0a800", fill: true },
  "category:temperatures": { color: "#d8362a" },
  "category:fans": { color: "#2b86cf" },
  "category:fanspwm": { color: "#2b86cf" },
  "category:currents": { color: "#8b5bd2" },
  "category:powers": { color: "#ef6c12", fill: true },
  "category:clocks": { color: "#3a8a57" },
  "category:utilization": { color: "#2f9c46" },
  "category:levels": { color: "#2f9c46" },
  "category:counters": { color: "#7b7f86" },
  "category:performance": { color: "#c43c30" },
  "category:speed": { color: "#1c8fb2" },
  "flag:yes": { color: "#2f9c46" },
  "flag:no": { color: "#d8362a" },
};

export function Icon({ name }: { name: string }) {
  const d = paths[name] ?? paths["category:other"];
  const tint = tints[name];
  return (
    <svg className="icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" style={tint && { color: tint.color }}>
      <path
        d={d}
        fill={tint?.fill ? "currentColor" : "none"}
        stroke="currentColor"
        strokeWidth={tint ? 1.4 : 1.2}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
