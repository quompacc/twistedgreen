# Oberfläche (Tauri + Svelte)

Die Oberfläche zeigt, was der Kern (`crates/kern`) aus Katalogen und Geräteabbildern liest. Sie
enthält selbst keine KNX-Logik: Alle Daten kommen fertig aufbereitet aus der Sitzungsschicht
`crates/api`. Sie arbeitet mit einem Projekt (ETS-Projekt importieren, aus eingelesenen Geräten
anlegen, öffnen, speichern, prüfen). Namen, Parameter und Verknüpfungen lassen sich ändern. Der Reiter
„Abgleich“ zeigt je Gerät, was eine Programmierung schreiben würde, und liest das Gerät auf Wunsch
frisch vom Bus ein (Adresse der Schnittstelle in den Datenquellen). Programmieren ist eingebaut,
aber gesperrt, bis es über Menü Projekt › „Programmieren freischalten …“ freigeschaltet wird (mit
Bestätigung des Risikos, gilt nur bis zum Schließen). Der Startschalter `--programmieren` schaltet es
gleich beim Start frei. Bis dahin wird über den Bus nur gelesen.

## Starten

```bash
cargo build --release -p twistedgreen-app
twistedgreen-app --katalog <Kataloge…> --abbilder <Ordner> --projekt <Datei> --schnittstelle <IP> [--programmieren]
```

Ohne Angaben gelten die Quellen und das Projekt vom letzten Mal. Kataloge (`.knxprod`) und
ETS-Projekte (`.knxproj`) bringt jeder selbst mit; sie sind nicht Teil des Repos.

Mit `KNX_APP_PROTOKOLL=1` schreibt die Anwendung jeden Aufruf der Oberfläche auf die Fehlerausgabe.

## Entwickeln

```bash
npm install
npm run tauri dev        # Anwendung mit automatischem Neuladen
npm run check            # Typprüfung
npm test                 # Bedientests: echte Mausbedienung (Ziehen, Klicken) in Firefox
```

Die Bedientests bedienen die Oberfläche im Browser gegen den echten Kern. Dazu startet
`tests/dienst.sh` den Entwicklungsdienst (`twistedgreen dienst`, Port 1421) mit einem frischen Testprojekt in
`.testdaten/` (nicht im Repo, weil Gerätedaten) und eine nachgebildete Schnittstelle zum Bus
(`twistedgreen bus attrappe`, Port 13671), über die die Tests Geräte einlesen und programmieren. Der echte
Bus bleibt unberührt. Jeder Test öffnet das Testprojekt neu; gespeichert
wird nie. Die Daten kommen aus dem Hauptverzeichnis; andere Quellen über `KNX_TEST_KATALOG`,
`KNX_TEST_ETS`, `KNX_TEST_ABBILDER`, `KNX_TEST_SCHALTER`. Einmalig nötig:
`npx playwright install firefox`. Die Anwendung selbst läuft in WebKitGTK; der WebKit-Bau von
Playwright startet auf Fedora nicht, deshalb Firefox.

### Im Browser entwickeln

Alle Aufrufe der Oberfläche gehen über eine Schnittstelle: Befehl und Angaben
(`crates/api/src/dispatch.rs`). In der Anwendung reicht Tauri sie durch, im gewöhnlichen Browser
der Entwicklungsdienst. Zwei Fenster:

```bash
bash tests/dienst.sh     # Kern auf http://127.0.0.1:1421 mit dem Testprojekt
npm run dev              # Oberfläche auf http://127.0.0.1:1420, leitet /api an den Dienst weiter
```

Mit eigenen Daten: `twistedgreen dienst --katalog <Pfade…> --abbilder <Ordner> --schalter <Datei> --projekt <Datei>`.
Der Dienst hört nur auf 127.0.0.1 und liest und schreibt Dateien im Namen des Aufrufers; er ist
ein Entwicklungswerkzeug, kein Server.

Einsprung über die Adresse: `#geraet=1.1.12&tab=objekte&seite=2` (auch `tab=gruppen`),
`#ga=0/1/1`, `#produkt=<Applikations-Id>`, dazu `&thema=dark` und `&geaendert=1`.

## Aufbau

| Datei | Zweck |
|---|---|
| `src/App.svelte` | Fenster: Kopfzeile, Auswahl, Reiter |
| `src/lib/Tree.svelte`, `tree.ts` | Baum: Topologie, Gruppenadressen, Katalog; Suche |
| `src/lib/MenuBar.svelte` | Menüleiste (nur Einträge, die etwas tun) |
| `src/lib/ParameterPane.svelte`, `pages.ts` | Seiten und Parameter mit Eingabefeldern |
| `src/lib/ObjectTable.svelte`, `LinkDialog.svelte` | Kommunikationsobjekte und ihre Verknüpfungen |
| `src/lib/DeviceGroups.svelte` | Gruppenadressen eines Geräts |
| `src/lib/DeviceCompare.svelte`, `ProgramDialog.svelte` | Abgleich: Projekt gegen den eingelesenen Stand; Einlesen und Programmieren |
| `src/lib/GroupAddressView.svelte` | Eine Gruppenadresse mit allen beteiligten Objekten |
| `src/lib/Splitter.svelte`, `resize.ts` | Ziehbare Trenner, verstellbare Spaltenbreiten, gemerkte Größen |
| `src/lib/Icon.svelte`, `theme.ts`, `produkt.ts` | Symbole, Darstellung hell/dunkel, Name des Werkzeugs |
| `tests/bedienung.spec.ts`, `tests/dienst.sh` | Bedientests und ihr Entwicklungsdienst |
| `src/lib/SourcesDialog.svelte` | Datenquellen wählen |
| `src/lib/api.ts`, `types.ts` | Aufrufe in den Kern und ihre Datenformen |
| `src-tauri/src/lib.rs` | Tauri-Hülle: ein Befehl `call`, der an `twistedgreen-api` weiterreicht |
