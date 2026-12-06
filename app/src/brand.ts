// Arayüzde görünen marka: ad burada, logo app/brand/ (moniq-logo.png, moniq-mark*.png),
// renkler yalnızca theme/themes.css içindeki değişkenlerde. Servis/pipe adları crates/moniq-ipc/src/brand.rs.

export const PRODUCT_NAME = "MONIQ";
export const PRODUCT_VERSION = "0.1.0";

/** Üst çubuktaki mod adları (referans uygulama adları arayüzde geçmez). */
export const MODE_LABELS = { monitor: "systemMonitoring", info: "systemInfo" } as const;
export type ModeId = keyof typeof MODE_LABELS;
