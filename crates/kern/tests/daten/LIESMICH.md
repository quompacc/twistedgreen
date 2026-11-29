# Testdaten

## ets_schalter.json

Werte von Parameter-Ansichten ohne Speicher (nur im Projekt vorhanden) je Geraeteabbild in
`backups/`: Abbild-Dateiname -> Ansicht-Id -> Wert. Ohne Eintrag gilt der Vorgabewert des Katalogs.

Herkunft: Der fruehere Python-Code (`knxtool.plan`, `infer_ets_values`) hat diese Stellungen aus
den Abbildern geschaetzt. Massgeblich ist aber das Geraet: Mit den richtigen Stellungen ergibt die
Auswertung genau die Objekttabelle, die im Geraet steht.

Korrektur gegenueber der Schaetzung:
- `1.1.16`: `ButtonLongGroupt_2` und `ButtonLongGroupt_4` = 255 ("nothing"). Die Schaetzung hatte
  den Vorgabewert 0 gelassen; damit waeren die Objekte 12, 13, 22 und 23 aktiv, im Geraet stehen
  sie aber im Auslieferungszustand. Gefunden mit `cargo run --release --example schaltersuche`.
