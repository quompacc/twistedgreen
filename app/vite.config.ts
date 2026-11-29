import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Feste Adresse, damit Tauri die Entwicklungsseite findet. Im gewoehnlichen Browser gehen die
// Aufrufe der Oberflaeche an den Entwicklungsdienst (`knx dienst`, Port 1421).
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    proxy: { "/api": "http://127.0.0.1:1421" },
  },
  build: { target: "es2022", outDir: "dist" },
});
