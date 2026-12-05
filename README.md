# TwistedGreen

Herstellerneutrales Konfigurationswerkzeug für KNX-Anlagen, für Linux (Rust-Kern, Oberfläche mit
egui, ohne Web-Technik). Es liest die Produktkataloge der Hersteller (`.knxprod`), zeigt Parameter und
Kommunikationsobjekte wie die ETS, verwaltet ein Projekt (Geräte, Parameter, Gruppenadressen,
Verknüpfungen), liest Geräte über KNXnet/IP ein und kann sie programmieren.

*A vendor-neutral configuration tool for KNX installations on Linux. The user interface and the
documentation are currently German only.*

> **⚠ Nutzung auf eigenes Risiko.** Getestet ist das Werkzeug bisher ausschließlich an einer
> einzigen Anlage mit Geräten von **MDT**. Programmieren schreibt in den Speicher echter Geräte; ein
> Fehler kann ein Gerät bis zur Neuprogrammierung mit der ETS unbrauchbar machen. Es gibt keinerlei
> Gewährleistung (siehe [LICENSE](LICENSE), Abschnitte 15 und 16).

TwistedGreen ist ein unabhängiges Projekt und steht in keiner Verbindung zur KNX Association.
„KNX“ und „ETS“ sind Marken der KNX Association cvba.

## Bilder

![Parameterseite eines Jalousieaktors: geänderte Werte markiert, Standardwert daneben](docs/bilder/parameter.png)

| | |
|---|---|
| ![Kommunikationsobjekte eines Schaltaktors mit verknüpften Gruppenadressen](docs/bilder/objekte.png) | ![Gruppenadressen eines Glastasters mit Rolle und Objekt](docs/bilder/gruppenadressen.png) |
| Kommunikationsobjekte mit Gruppenadressen | Gruppenadressen eines Geräts |
| ![Abgleich: ein geändertes Byte zwischen Projekt und Gerät](docs/bilder/abgleich.png) | ![Parameterseite in dunkler Darstellung](docs/bilder/dunkel.png) |
| Abgleich: was eine Programmierung schreiben würde | Dunkle Darstellung |

Die Bilder zeigen ein Beispielprojekt mit vier MDT-Geräten einer echten Anlage, aus ihren
eingelesenen Speicherabbildern.

## Grundsatz

Das Werkzeug benutzt nur, was KNX für alle Hersteller gleich festlegt: das XML-Schema der Kataloge
und die Stammdaten `knx_master.xml` (Masken, Tabellenformate, Ladeprozeduren). Im Kern steckt kein
Wissen über einzelne Geräte oder Hersteller. Was es nicht versteht, meldet es als Fehler, statt es
stillschweigend zu übergehen.

## Stand

Belegt an echten Geräten (MDT, Masken 0701 und 0705, System 7):

- Kataloge streng lesen: über 1000 Applikationen von 22 Herstellern ohne Befund
- Parameter auswerten (Sichtbarkeit, Fallunterscheidungen, aktive Objekte) und ändern
- Speicherabbild erzeugen: für 36 eingelesene Geräte bitgenau gleich dem Gerät
- Geräte über KNXnet/IP-Tunneling einlesen
- Programmieren („nur Änderungen“ oder vollständig) mit Vorab-Prüfung und Nachkontrolle; damit
  wurden 35 Geräte einer Anlage umprogrammiert (Schalt-, Jalousieaktoren, Binäreingänge,
  Präsenzmelder, Glastaster)
- Nachgewiesene Tabellenformate: `AddressTable_Bcu1`, `AssociationTable_M112`,
  `GroupObjectTable_M112`. Andere Formate lehnt das Werkzeug bewusst ab, bis ein echtes Gerät sie
  belegt.

Noch nicht möglich:

- Applikationen mit Modulen, Wiederholungen (`Repeat`) und Allocators: werden angezeigt, aber nicht
  ausgewertet (betrifft viele neuere Geräte anderer Hersteller)
- Rechenregeln der Hersteller (JavaScript); beteiligte Parameter sind gesperrt
- Geräte, die ein ETS-Plug-in brauchen
- KNX Secure, passwortgeschützte ETS-Projekte
- Gruppentelegramme senden

## Installieren

Fertige Pakete stehen unter [Releases](https://github.com/quompacc/twistedgreen/releases):

| System | Paket |
|---|---|
| Debian, Ubuntu, Mint | `.deb` |
| Fedora, openSUSE | `.rpm` |
| andere Linux-Systeme | `.AppImage` (ausführbar machen und starten) |
| Windows 10/11 | `.msi` oder `-setup.exe` |
| macOS (Apple Silicon oder Intel) | `.dmg` |

Linux gibt es für x64 und ARM64. Das Kommandozeilenprogramm `twistedgreen` liegt je Plattform als
Archiv bei.

Die Pakete sind nicht signiert. Windows (SmartScreen) und macOS (Gatekeeper) warnen deshalb beim
ersten Start. Unter macOS hilft nach dem Kopieren nach „Programme“ einmal
`xattr -cr /Applications/TwistedGreen.app`.

## Bauen

Voraussetzungen: Rust (Edition 2024). Weitere Werkzeuge oder Systembibliotheken braucht der Bau
nicht.

```bash
cargo build --release                 # Kern, Busanbindung, Kommandozeile `twistedgreen`, Oberfläche `twistedgreen-app`
```

Kataloge (`.knxprod`) lädt man beim jeweiligen Hersteller; sie sind urheberrechtlich geschützt und
deshalb nicht Teil des Repos.

## Benutzen

Kommandozeile (Auswahl, `twistedgreen --help` zeigt alles):

```bash
twistedgreen pruefen <Kataloge/Ordner> [--apps] [--inventar]   # Kataloge streng lesen
twistedgreen app <Applikations-Id> --katalog <…>              # Segmente, Tabellen, Ladeprozedur
twistedgreen bus lesen <PA> --schnittstelle <IP> --katalog <…> --abbilder <Ordner>
twistedgreen bus programmieren <PA> --projekt <…> --schnittstelle <IP> --katalog <…> --abbilder <…>
```

`bus programmieren` ist ohne weitere Angabe nur ein **Probelauf**: Er zeigt, was geschrieben würde,
und berührt den Bus nicht. Geschrieben wird erst mit `--bestaetigen <PA>`. In der Oberfläche ist
Programmieren gesperrt, bis man es über Menü Projekt › „Programmieren freischalten …“ freischaltet
(mit Bestätigung des Risikos, gilt nur bis zum Schließen der Anwendung). Auch dann zeigt die
Anwendung vor jedem Schreiben den Probelauf. Details zur
Oberfläche: [app/LIESMICH.md](app/LIESMICH.md).

Empfehlung für den ersten Versuch: ein Gerät einlesen, im Reiter „Abgleich“ prüfen, dass das
Projekt exakt dem Gerät entspricht, dann eine einzelne harmlose Parameteränderung programmieren und
wieder zurücknehmen.

## Tests

```bash
cargo test --release                            # alles, was ohne private Daten läuft
cargo test --release -- --include-ignored       # dazu die Tests mit echten Geräten und Katalogen
```

Ein Teil der Tests vergleicht mit echten Geräteabbildern (`backups/`), Herstellerkatalogen
(`produktkatalog/`) und einem ETS-Projekt (`Smarthome_V2.knxproj`). Diese Daten sind privat bzw.
urheberrechtlich geschützt und nicht im Repo. Die betroffenen Tests sind deshalb als `ignored`
markiert und laufen nur mit `--include-ignored`; fehlen die Daten dann, scheitern sie mit einem
Hinweis, statt stillschweigend als bestanden zu gelten.

## Mitmachen

Am meisten hilft, wer **Geräte anderer Hersteller** besitzt: Gerät einlesen (nur lesend) und
melden, ob der Abgleich mit dem Projekt bzw. der ETS übereinstimmt oder wo das Werkzeug aussteigt.
Bitte dabei keine Abbilder mit Seriennummern öffentlich anhängen, ohne das zu wollen.

## Änderungen

Siehe [CHANGELOG.md](CHANGELOG.md).

## Lizenz

GPL-3.0-or-later, siehe [LICENSE](LICENSE).
