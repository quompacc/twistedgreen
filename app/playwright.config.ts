import { defineConfig, devices } from "@playwright/test";

// Bedientests: echte Mausbedienung im Browser gegen den echten Kern. Dazu startet der
// Entwicklungsdienst (tests/dienst.sh) mit einem frischen Testprojekt; alle Tests teilen sich dessen
// Sitzung und laufen deshalb nacheinander.
// Die Anwendung selbst laeuft in WebKitGTK; getestet wird hier in Firefox, weil der WebKit-Bau von
// Playwright auf diesem System nicht startet.
export default defineConfig({
  testDir: "tests",
  timeout: 30_000,
  workers: 1,
  reporter: [["list"]],
  use: { baseURL: "http://127.0.0.1:1420", viewport: { width: 1600, height: 1000 } },
  projects: [{ name: "firefox", use: { ...devices["Desktop Firefox"], viewport: { width: 1600, height: 1000 } } }],
  webServer: [
    // Der Dienst wird immer frisch gestartet, damit er zum aktuellen Stand des Kerns passt.
    { command: "bash tests/dienst.sh", url: "http://127.0.0.1:1421/api/ping", reuseExistingServer: false, timeout: 300_000 },
    { command: "npm run dev", url: "http://127.0.0.1:1420", reuseExistingServer: true, timeout: 30_000 },
  ],
});
