import { readFileSync } from "node:fs";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Feste Adresse, damit Tauri die Entwicklungsseite findet. Im gewoehnlichen Browser gehen die
// Aufrufe der Oberflaeche an den Entwicklungsdienst (`knx dienst`, Port 1421).
const pkg = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8"));

export default defineConfig({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    proxy: { "/api": "http://127.0.0.1:1421" },
  },
  build: { target: "es2022", outDir: "dist" },
});
