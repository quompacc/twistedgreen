# Oberfläche (Rust, egui)

Die Oberfläche zeigt, was der Kern (`crates/kern`) aus Katalogen und Geräteabbildern liest. Sie ist
reines Rust (egui/eframe), ohne Web-Technik, und enthält selbst keine KNX-Logik: Alle Daten kommen
fertig aufbereitet aus der Sitzungsschicht `crates/api`. Sie arbeitet mit einem Projekt
(ETS-Projekt importieren, aus eingelesenen Geräten anlegen, öffnen, speichern, prüfen). Namen,
Parameter und Verknüpfungen lassen sich ändern. Der Reiter „Abgleich“ zeigt je Gerät, was eine
Programmierung schreiben würde, und liest das Gerät auf Wunsch frisch vom Bus ein (Adresse der
Schnittstelle in den Datenquellen). Programmieren ist eingebaut, aber gesperrt, bis es über Menü
Projekt › „Programmieren freischalten …“ freigeschaltet wird (mit Bestätigung des Risikos, gilt nur
bis zum Schließen). Der Startschalter `--programmieren` schaltet es gleich beim Start frei. Bis
dahin wird über den Bus nur gelesen.

## Starten

```bash
cargo build --release -p twistedgreen-app
twistedgreen-app --katalog <Kataloge…> --abbilder <Ordner> --projekt <Datei> --schnittstelle <IP> [--geraet <Adresse>] [--programmieren]
```

Ohne Angaben gelten die Quellen und das Projekt vom letzten Mal. Kataloge (`.knxprod`) und
ETS-Projekte (`.knxproj`) bringt jeder selbst mit; sie sind nicht Teil des Repos. `--geraet`
öffnet beim Start ein Gerät (Kennung oder physikalische Adresse).

Mit `KNX_APP_PROTOKOLL=1` schreibt die Anwendung jeden Aufruf der Sitzung auf die Fehlerausgabe.

Unter Linux braucht die Anwendung zur Laufzeit OpenGL sowie für Dateidialoge das
XDG-Desktop-Portal (bei üblichen Desktops vorhanden). Zum Bauen sind keine Systembibliotheken nötig.

## Ausprobieren ohne echten Bus

`twistedgreen bus attrappe` bildet eine Schnittstelle zum Bus nach, über die sich Geräte einlesen
und programmieren lassen, ohne echte Geräte zu berühren:

```bash
twistedgreen bus attrappe --port 13671 --katalog <Kataloge…> --abbilder <Kopie des Abbildordners>
twistedgreen-app --katalog <Kataloge…> --abbilder <Ordner> --projekt <Datei> --schnittstelle 127.0.0.1:13671
```

## Aufbau

| Datei | Zweck |
|---|---|
| `src/main.rs` | Start: Kommandozeile, gemerkte Quellen, Fenster |
| `src/worker.rs` | Faden der Sitzung: führt Aufträge der Reihe nach aus, damit Einlesen und Programmieren die Oberfläche nicht anhalten; speichert die Quellen |
| `src/app/mod.rs` | Fenster: Zustand, Start, Befehle, Hauptschleife |
| `src/app/actions.rs` | Abläufe: Auswahl, Ändern, Einlesen, Programmieren, Projekt öffnen und speichern |
| `src/app/draw.rs` | Zeichnen: Menü, Werkzeugleiste, Statusleiste, Hauptbereich, Dialoge |
| `src/tree.rs` | Seitenleiste: Topologie, Gebäude, Gruppenadressen, Katalog; Suche; Umbenennen |
| `src/params.rs` | Seiten und Parameter mit Eingabefeldern |
| `src/objects.rs` | Kommunikationsobjekte und Verknüpfungen, Gruppenadressen eines Geräts, eine Gruppenadresse, Abgleich |
| `src/dialogs.rs` | Datenquellen, Verknüpfen, Vorschläge, Programmieren, Freischalten, Über; Dateiauswahl |
| `src/widgets.rs` | Symbole, Tabellen mit verstellbaren Spalten, Trenner, Text zum Ändern an Ort und Stelle |
| `src/theme.rs`, `src/prefs.rs` | Darstellung hell/dunkel; gemerkte Größen und Spaltenbreiten |
| `icons/` | Programmsymbole für Fenster und Pakete; Vorlage ist `symbol.svg` (verdrillte Ader) |

Gemerkt werden die Datenquellen in `<Konfigurationsordner>/io.github.twistedgreen/quellen.json`
(wie in früheren Versionen), die Einstellungen der Oberfläche (Darstellung, Breiten) im
Speicherordner von eframe.
