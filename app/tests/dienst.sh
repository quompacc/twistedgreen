#!/usr/bin/env bash
# Entwicklungsdienst fuer die Bedientests: legt ein frisches Testprojekt an (ETS-Projekt als
# Grundlage, dazu der Stand der eingelesenen Geraete), bietet den Kern auf Port 1421 an und
# stellt auf Port 13671 eine nachgebildete Schnittstelle zum Bus bereit.
# Die Tests oeffnen das Testprojekt vor jedem Lauf neu; gespeichert wird es nie.
#
# Die Daten kommen aus dem Hauptverzeichnis. Andere Quellen ueber die Umgebung:
#   KNX_TEST_KATALOG (mehrere Pfade, durch Leerzeichen getrennt), KNX_TEST_ETS,
#   KNX_TEST_ABBILDER, KNX_TEST_SCHALTER
set -euo pipefail
cd "$(dirname "$0")/../.."
read -r -a katalog <<< "${KNX_TEST_KATALOG:-produktkatalog Smarthome_V2.knxproj}"
ets="${KNX_TEST_ETS:-Smarthome_V2.knxproj}"
abbilder="${KNX_TEST_ABBILDER:-backups}"
schalter="${KNX_TEST_SCHALTER:-crates/kern/tests/daten/ets_schalter.json}"
for pfad in "${katalog[@]}" "$ets" "$abbilder" "$schalter"; do
  [[ -e "$pfad" ]] || { echo "Testdaten fehlen: $pfad" >&2; exit 1; }
done

cargo build --release -p twistedgreen-cli >&2
K="${CARGO_TARGET_DIR:-$HOME/.cache/ets-knx/target}/release/twistedgreen"
# Die Tests lesen Geraete ueber eine nachgebildete Schnittstelle ein. Die dabei entstehenden
# Abbilder landen in einer Kopie des Abbildordners, nie im echten.
daten=app/.testdaten
rm -rf "$daten" && mkdir -p "$daten/abbilder"
# Nur die Abbilder der Testgrundlage (in der Schalterdatei verzeichnet), damit spaeter eingelesene
# Abbilder die Tests nicht veraendern.
python3 -c 'import json,sys; print("\n".join(json.load(open(sys.argv[1]))))' "$schalter" | while read -r datei; do
  cp "$abbilder/$datei" "$daten/abbilder/"
done
quellen=(--katalog "${katalog[@]}" --abbilder "$daten/abbilder" --schalter "$schalter")
projekt=$daten/bedientest.projekt.json
"$K" projekt -o "$projekt" --ets "$ets" "${quellen[@]}" > /dev/null

mkdir -p "$daten/geraete" && cp "$daten/abbilder"/*.json "$daten/geraete/"
"$K" bus attrappe --port 13671 --katalog "${katalog[@]}" --abbilder "$daten/geraete" >&2 &
attrappe=$!
"$K" dienst --port 1421 "${quellen[@]}" --projekt "$projekt" --schnittstelle 127.0.0.1:13671 --programmieren &
dienst=$!
# Beim Beenden beide Prozesse mitnehmen.
trap 'kill $attrappe $dienst 2>/dev/null' EXIT
trap 'exit 0' TERM INT
wait $dienst
