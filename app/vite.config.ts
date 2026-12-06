import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { serviceBridge } from "./dev/service-bridge";

// Tauri geliştirme sunucusu sabit portu bekler (src-tauri/tauri.conf.json → devUrl).
export default defineConfig({
  // Köprü yalnızca geliştirme sunucusunda; testlerde servise bağlanılmaz.
  plugins: process.env.VITEST ? [react()] : [react(), serviceBridge()],
  clearScreen: false,
  server: { port: 1430, strictPort: true },
  build: { target: "es2022", outDir: "dist" },
});
