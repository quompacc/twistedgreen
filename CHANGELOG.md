# Änderungen

Alle nennenswerten Änderungen an TwistedGreen. Format nach
[Keep a Changelog](https://keepachangelog.com/de/1.1.0/), Versionen nach
[Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

## [0.3.5] – 2026-12-05

### Behoben

- Absturz bei der Gruppenadresse 0/0/0 (aus einer Namensliste oder einem Geräteabbild): Jetzt eine
  Meldung; die Zeile bzw. das Abbild wird nicht übernommen.
- Absturz bei einem Geräteabbild, dessen Speicherbereich vor einer Tabelle endet (abgeschnitten oder
  von Hand erstellt): Jetzt eine Meldung.
- Parameter: Standardwert und Marken („nur im Projekt“, „gesperrt“) liefen über den rechten Rand.

### Geändert

- Tests, die private Daten brauchen, sind als `ignored` markiert statt stillschweigend bestanden;
  mit `cargo test --release -- --include-ignored` laufen sie.
- Neuer selbst geschriebener Testkatalog: Speicherabbild, Tabellen, Programmierplan und ein
  Programmierlauf gegen die nachgebildete Schnittstelle werden jetzt auch in der CI geprüft.
- README-Bilder mit echten Daten.
- Intern: `crates/api/src/project.rs` und `app/src/app.rs` nach Themen in Module aufgeteilt.

## [0.3.4] – 2026-12-05

### Behoben

- Release-Workflow: AppImage für Linux x64. `appimagetool` verlangt für `AppRun` die Rechte 755,
  `cargo-packager` setzt 764. Inhaltlich gleich 0.3.0.

## [0.3.3] – 2026-12-05

### Behoben

- Release-Workflow: `.deb` und `.rpm` kommen auch an den Release, wenn das AppImage scheitert.
  Inhaltlich gleich 0.3.0.

## [0.3.2] – 2026-12-05

### Behoben

- Release-Workflow: Das AppImage für Linux x64 ließ sich nicht bauen (ungültiger Symbolordner).
  Die Kommandozeilen-Archive entstehen jetzt auch, wenn ein einzelnes Paket scheitert. Inhaltlich
  gleich 0.3.0.

## [0.3.1] – 2026-12-05

### Behoben

- Release-Workflow: Die Installationspakete von 0.3.0 wurden nicht gebaut bzw. nicht an den Release
  gehängt. Inhaltlich gleich 0.3.0.

## [0.3.0] – 2026-12-05

### Geändert

- **Oberfläche nativ in Rust (egui)** statt Tauri + Svelte/TypeScript. Kein Web-Teil mehr: kein
  Node.js, kein WebKitGTK; `cargo build --release` baut alles. Funktionen, Menüs, Dialoge,
  Startschalter und gemerkte Datenquellen bleiben wie bisher. Einlesen und Programmieren laufen
  im Hintergrund, die Oberfläche bleibt bedienbar.
- Neues Programmsymbol: verdrillte Ader in KNX-Grün.
- Installationspakete entstehen mit `cargo-packager` und `cargo-generate-rpm` statt mit Tauri.

### Entfernt

- Die Weboberfläche samt Bedientests im Browser (Playwright) und der Entwicklungsdienst
  `twistedgreen dienst`, über den der Browser mit dem Kern sprach.

## [0.2.0] – 2026-11-29

### Neu

- **Programmieren in der Oberfläche freischalten:** Menü Projekt › „Programmieren freischalten …“
  mit Bestätigung des Risikos. Die Freischaltung gilt nur bis zum Schließen der Anwendung und wird
  nie gespeichert; „Programmieren sperren“ nimmt sie sofort zurück, die Statusleiste zeigt den
  Zustand. Damit lassen sich die installierten Pakete ohne Startparameter nutzen. Vor jedem
  Schreiben zeigt die Anwendung weiterhin den Probelauf. `--programmieren` funktioniert weiter.

### Behoben

- Der Dialog „Über TwistedGreen“ zeigte fest Version 0.1.0; die Version kommt jetzt aus dem Paket.

## [0.1.1] – 2026-11-29

### Behoben

- `twistedgreen parameter`: Bei Abbildern, die nicht in der Schalterdatei stehen, galten für
  Ansichten ohne Speicher stillschweigend die Vorgabewerte; dadurch konnten ganze Seiten fehlen
  (z. B. alle Tastenseiten eines Glastasters). Neu: `--projekt <Datei>` übernimmt diese Werte aus
  dem Projekt, und ohne Quelle erscheint ein Hinweis.

## [0.1.0] – 2026-11-29

Erste öffentliche Version. **Nutzung auf eigenes Risiko:** bisher nur an einer Anlage mit Geräten
von MDT getestet (Masken 0701 und 0705, System 7).

### Neu

- **Kataloge:** strenges Lesen von Herstellerkatalogen (`.knxprod`) und `knx_master.xml`; alles
  Unbekannte wird gemeldet. Über 1000 Applikationen von 22 Herstellern ohne Befund.
- **Parameter:** Auswertung von Sichtbarkeit, Fallunterscheidungen und aktiven Objekten nach den
  Regeln der ETS; Parameter ändern mit Prüfung von Grenzen und Typ.
- **Projekt:** eigenes, lesbares Projektformat (JSON); Import aus ETS-Projekten (`.knxproj`, ohne
  Passwort); Gruppenadressen, Bereiche, Gebäudestruktur, Umbenennen, Namen aus CSV übernehmen.
- **Verknüpfungen:** Objekte mit Gruppenadressen verknüpfen, lösen, sendende Adresse festlegen;
  Vorschläge aus den Beschreibungen der Adressen; Prüfung von Länge und Datenpunkttyp.
- **Speicherabbild:** Parameter und Tabellen (Adress-, Zuordnungs-, Objekttabelle) erzeugen;
  Abgleich Projekt gegen Gerät als Probelauf einer Programmierung.
- **Bus:** KNXnet/IP-Tunneling; Geräte einlesen (Gerätebeschreibung, Properties, Speicher).
- **Programmieren:** „nur Änderungen“ oder vollständig, mit Vorab-Lesung, Ladeprozedur aus dem
  Katalog, Neustart und Nachkontrolle; nur nach ausdrücklicher Bestätigung der Geräteadresse.
  Option „Reste früherer Einstellungen zurücksetzen“.
- **Oberfläche:** Desktop-Anwendung (Tauri + Svelte) mit Topologie, Gruppenadressen, Katalog,
  Parameterseiten, Kommunikationsobjekten und Abgleich; hell/dunkel; alle Bereiche verstellbar.
- **Kommandozeile** `twistedgreen`: Kataloge prüfen, Applikationen und Masken anzeigen, Geräte
  lesen und programmieren (ohne Bestätigung nur Probelauf), nachgebildete Schnittstelle zum Testen.
- **Pakete:** Linux (deb, rpm, AppImage; x64 und ARM64), Windows (msi, setup.exe), macOS (dmg;
  Apple Silicon und Intel), jeweils unsigniert.

### Bekannte Grenzen

- Applikationen mit Modulen, `Repeat` und Allocators werden angezeigt, aber nicht ausgewertet.
- Rechenregeln der Hersteller (JavaScript) werden nicht ausgeführt; beteiligte Parameter sind
  gesperrt.
- Geräte, die ein ETS-Plug-in brauchen, KNX Secure und passwortgeschützte Projekte werden nicht
  unterstützt.
- Nur die Tabellenformate `AddressTable_Bcu1`, `AssociationTable_M112` und `GroupObjectTable_M112`
  sind an echten Geräten belegt; andere werden bewusst abgelehnt.
- Die Oberfläche gibt es nur auf Deutsch.

[Unveröffentlicht]: https://github.com/quompacc/twistedgreen/compare/v0.3.5...HEAD
[0.3.5]: https://github.com/quompacc/twistedgreen/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/quompacc/twistedgreen/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/quompacc/twistedgreen/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/quompacc/twistedgreen/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/quompacc/twistedgreen/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/quompacc/twistedgreen/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/quompacc/twistedgreen/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/quompacc/twistedgreen/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/quompacc/twistedgreen/releases/tag/v0.1.0
