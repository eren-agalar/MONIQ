import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Compact } from "./views/Compact";
import { Overlay } from "./views/Overlay";
import "./theme/themes.css";
import "./styles.css";

// Aynı paket üç pencerede açılır: kabuk yardımcı pencereler için `__MONIQ_VIEW__` verir, önizlemede `?view=`.
const view = (window as { __MONIQ_VIEW__?: string }).__MONIQ_VIEW__ ?? new URLSearchParams(location.search).get("view");
const Root = view === "overlay" ? Overlay : view === "compact" ? Compact : App;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
