import { cpSync } from "node:fs";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

// The phone's PDF renderer asks for these by name, so they are copied as they are.
const pdfFiles: Plugin = {
  name: "pdf-files",
  apply: "build",
  closeBundle() {
    if (process.env.TAURI_ENV_PLATFORM !== "android") return;
    for (const folder of ["wasm", "standard_fonts"]) {
      cpSync(`node_modules/pdfjs-dist/${folder}`, `dist/pdfjs/${folder}`, { recursive: true });
    }
  },
};

export default defineConfig({
  plugins: [react(), pdfFiles],
  clearScreen: false,
  server: {
    // Not Tauri's usual 1420, which other Tauri projects on this machine may hold.
    port: 1430,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
