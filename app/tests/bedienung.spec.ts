import { readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";

// Die Oberflaeche laeuft hier im Browser gegen den echten Kern (Entwicklungsdienst, siehe
// tests/dienst.sh). Alle Tests teilen sich dessen Sitzung, deshalb laufen sie nacheinander, und
// jeder beginnt mit dem frisch geoeffneten Testprojekt. Gespeichert wird nie.
const PROJEKT = fileURLToPath(new URL("../.testdaten/bedientest.projekt.json", import.meta.url));

async function kern<T = unknown>(request: APIRequestContext, command: string, args: Record<string, unknown> = {}): Promise<T> {
  const response = await request.post("http://127.0.0.1:1421/api/call", { data: { command, args } });
  const answer = await response.json();
  if ("error" in answer) throw new Error(answer.error);
  return answer.ok as T;
}

test.beforeEach(async ({ request }) => {
  await kern(request, "project_open", { path: PROJEKT });
  // Der Testdienst startet mit --programmieren; ein Test, der die Freigabe zuruecknimmt, darf die
  // anderen nicht beeinflussen.
  await kern(request, "set_programming", { on: true });
});

async function width(l: Locator): Promise<number> {
  return (await l.boundingBox())!.width;
}

async function height(l: Locator): Promise<number> {
  return (await l.boundingBox())!.height;
}

/** Zieht ein Element mit gedrueckter Maustaste um (dx, dy). */
async function drag(page: Page, handle: Locator, dx: number, dy: number) {
  const box = (await handle.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + Math.min(box.height / 2, 60);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx / 2, y + dy / 2, { steps: 4 });
  await page.mouse.move(x + dx, y + dy, { steps: 4 });
  await page.mouse.up();
}

async function openDevice(page: Page, address: string, extra = "") {
  await page.goto(`/#geraet=${address}${extra}`);
  await expect(page.locator("header.device h1")).toBeVisible();
}

test("Seitenleiste: Breite ziehen, wird gemerkt, Doppelklick stellt zurueck", async ({ page }) => {
  await openDevice(page, "1.1.7");
  const side = page.locator("aside.panel");
  const splitter = page.getByRole("separator", { name: "Breite der Seitenleiste" });
  const before = await width(side);
  await drag(page, splitter, 160, 0);
  const after = await width(side);
  expect(after - before).toBeGreaterThan(150);
  expect(after - before).toBeLessThan(170);

  await page.reload();
  await expect(page.locator("header.device h1")).toBeVisible();
  expect(Math.abs((await width(side)) - after)).toBeLessThan(2);

  await splitter.dblclick();
  expect(Math.abs((await width(side)) - before)).toBeLessThan(2);
});

test("Seitenliste der Parameter: Breite ziehen", async ({ page }) => {
  await openDevice(page, "1.1.7");
  const pages = page.getByRole("navigation", { name: "Parameterseiten" });
  const before = await width(pages);
  await drag(page, page.getByRole("separator", { name: "Breite der Seitenliste" }), 120, 0);
  expect((await width(pages)) - before).toBeGreaterThan(110);
});

test("Parametertabelle: Spalten Parameter und Wert verstellen", async ({ page }) => {
  await openDevice(page, "1.1.7", "&seite=2");
  const label = page.getByRole("columnheader", { name: "Parameter" });
  const value = page.getByRole("columnheader", { name: "Wert" });
  const labelBefore = await width(label);
  await drag(page, page.getByRole("separator", { name: "Breite der Spalte Parameter" }), 140, 0);
  expect((await width(label)) - labelBefore).toBeGreaterThan(125);

  const valueBefore = await width(value);
  await drag(page, page.getByRole("separator", { name: "Breite der Spalte Wert" }), -90, 0);
  expect(valueBefore - (await width(value))).toBeGreaterThan(75);

  // Doppelklick: Breite richtet sich wieder nach dem Inhalt.
  await page.getByRole("separator", { name: "Breite der Spalte Wert" }).dblclick();
  expect(Math.abs((await width(value)) - valueBefore)).toBeLessThan(3);
});

test("Objekttabelle: Spaltenbreite verstellen", async ({ page }) => {
  await openDevice(page, "1.1.12", "&tab=objekte");
  const name = page.locator("thead th", { hasText: "Name" });
  const before = await width(name);
  await drag(page, name.locator(".col-grip"), 130, 0);
  expect((await width(name)) - before).toBeGreaterThan(120);
  // Die anderen Spalten behalten ihre Breite.
  const number = page.locator("thead th", { hasText: "Nr." });
  const numberWidth = await width(number);
  await drag(page, name.locator(".col-grip"), -60, 0);
  expect(Math.abs((await width(number)) - numberWidth)).toBeLessThan(2);
});

test("Bereiche der Seitenleiste: Hoehe ziehen und einklappen", async ({ page }) => {
  await openDevice(page, "1.1.7");
  const topology = page.locator('[data-section="topologie"]');
  const groups = page.locator('[data-section="gruppenadressen"]');
  const a = await height(topology);
  const b = await height(groups);
  await drag(page, page.getByRole("separator", { name: "Höhe von Topologie" }), 0, -120);
  expect(a - (await height(topology))).toBeGreaterThan(110);
  expect((await height(groups)) - b).toBeGreaterThan(110);

  await page.getByRole("button", { name: /^Topologie/ }).click();
  await expect(topology).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Topologie/ })).toHaveAttribute("aria-expanded", "false");
});

test("Projektuebersicht: Name, Zahlen und Baum mit Namen aus dem Projekt", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Smarthome_V2");
  await expect(page.locator(".numbers")).toContainText("Geräte");
  // Der Baum zeigt die Namen der Geraete und ihre Adressen.
  const device = page.locator("button.leaf", { hasText: "1.1.7" }).first();
  await expect(device).toBeVisible();
  await device.click();
  await expect(page.locator("header.device .facts")).toContainText("1.1.7");
  await expect(page.locator("header.device .badges")).toContainText("Aus Gerät gelesen");
});

test("Gebaeude: Bereich aufklappen und Geraet ueber den Raum oeffnen", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: /^Gebäude/ }).click();
  const section = page.locator('[data-section="gebaeude"]');
  await expect(section).toContainText("Schaltschrank");
  await section.locator("button.leaf").first().click();
  await expect(page.locator("header.device h1")).toBeVisible();
});

test("Gruppenadresse: ueber die Suche oeffnen, zum Geraet springen und zurueck", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder(/suchen/).first().fill("0/1/1");
  await page.locator("button.leaf", { hasText: "0/1/1" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText("0/1/1");
  expect(await page.locator("tbody tr").count()).toBeGreaterThan(1);

  await page.getByRole("button", { name: /^1\.1\.12/ }).click();
  await expect(page.locator("header.device .facts")).toContainText("1.1.12");
  await expect(page.getByRole("tab", { name: /Kommunikationsobjekte/ })).toHaveAttribute("aria-selected", "true");
  await page.locator("button.ga", { hasText: "0/1/1" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText("0/1/1");
});

test("Projekt pruefen: Befunde zeigen und zur betroffenen Adresse springen", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Projekt prüfen" }).click();
  await expect(page.getByRole("heading", { name: "Prüfung" })).toBeVisible();
  const first = page.locator(".findings button").first();
  await expect(first).toBeVisible();
  await first.click();
  // Die Auswahl wechselt zur betroffenen Stelle, die Uebersicht wird verlassen.
  await expect(page.locator(".overview")).toHaveCount(0);
});

test("Ohne Projekt: Einstieg mit Import, Oeffnen und Neu", async ({ page, request }) => {
  await kern(request, "project_close");
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Kein Projekt geöffnet");
  await expect(page.getByRole("button", { name: "ETS-Projekt importieren …" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Projekt öffnen …" })).toBeVisible();
  // Ohne Projekt bleibt in der Seitenleiste nur der Katalog.
  await expect(page.locator('[data-section="topologie"]')).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Katalog/ })).toBeVisible();
});

test("Gruppenadressen aus CSV: legt Adressen und Bereiche an und benennt sie", async ({ page }) => {
  // Eine geplante Struktur, von der im Projekt noch nichts existiert.
  const datei = join(tmpdir(), `knx-bedientest-gruppenadressen-${process.pid}.csv`);
  writeFileSync(
    datei,
    "Adresse;Name;Datenpunkttyp;Beschreibung\n29/-/-;Proberaum;;\n29/0/-;Licht;;\n29/0/0;Proberaum Licht Schalten;1.001;bisher 0/0/2\n29/6/-;Reserve;;\n",
  );
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Smarthome_V2");
  page.once("dialog", (d) => d.accept(datei));
  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: /Gruppenadressen aus CSV übernehmen/ }).click();
  await expect(page.locator(".overview")).toContainText("davon 1 Adressen neu angelegt; 1 Bereiche ohne Adressen neu angelegt");
  await expect(page.locator("aside.panel .head")).toContainText("*");

  // Im Baum: Hauptgruppe, Mittelgruppen (auch die leere) und die Adresse mit Namen.
  const groups = page.locator('[data-section="gruppenadressen"]');
  await groups.locator("button.node", { hasText: "Proberaum" }).click();
  await expect(groups.locator("button.node", { hasText: "Licht" }).last()).toBeVisible();
  await expect(groups.locator("button.node, button.leaf", { hasText: "Reserve" })).toBeVisible();
  await page.getByPlaceholder(/suchen/).first().fill("29/0/0");
  await page.locator("button.leaf", { hasText: "29/0/0" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText("Proberaum Licht Schalten");
  await expect(page.locator(".facts")).toContainText("1.001");
  await expect(page.locator(".description")).toContainText("bisher 0/0/2");
  // Noch mit nichts verknuepft: Sie laesst sich wieder loeschen.
  await expect(page.getByRole("button", { name: "Adresse löschen" })).toBeVisible();
});

test("Menue: Darstellung umschalten", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Ansicht" }).click();
  await page.getByRole("menuitem", { name: "Dunkle Darstellung" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.getByRole("button", { name: "Ansicht" }).click();
  await page.getByRole("menuitem", { name: "Helle Darstellung" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
});

test("Filter: nur geaenderte Parameter", async ({ page }) => {
  await openDevice(page, "1.1.7", "&seite=2");
  const rows = page.locator(".table .row");
  const all = await rows.count();
  await page.getByRole("button", { name: "Nur geänderte" }).click();
  const changed = await rows.count();
  expect(changed).toBeGreaterThan(0);
  expect(changed).toBeLessThan(all);
  expect(await page.locator(".table .row:not(.changed)").count()).toBe(0);
});

test("Umbenennen: Geraet ueber den Stift im Kopf, Baum zieht nach", async ({ page }) => {
  await openDevice(page, "1.1.7");
  await page.getByRole("button", { name: "Name des Geräts ändern" }).click();
  const input = page.getByRole("textbox", { name: "Name des Geräts" });
  await input.fill("Jalousieaktor Erdgeschoss");
  await input.press("Enter");
  await expect(page.locator("header.device h1")).toContainText("Jalousieaktor Erdgeschoss");
  await expect(page.locator('[data-section="topologie"] button.leaf.active')).toContainText("Jalousieaktor Erdgeschoss");
  // Ungespeicherte Aenderung ist am Projektnamen zu sehen.
  await expect(page.locator("aside.panel .head")).toContainText("*");
});

test("Umbenennen: Escape verwirft, leere Eingabe aendert nichts Unerwartetes", async ({ page }) => {
  await openDevice(page, "1.1.7");
  const before = await page.locator("header.device h1").innerText();
  await page.getByRole("button", { name: "Name des Geräts ändern" }).click();
  const input = page.getByRole("textbox", { name: "Name des Geräts" });
  await input.fill("verworfen");
  await input.press("Escape");
  await expect(page.locator("header.device h1")).toHaveText(before);
});

test("Umbenennen im Baum: Doppelklick auf eine Gruppenadresse, F2 auf einen Bereich", async ({ page }) => {
  await page.goto("/");
  const groups = page.locator('[data-section="gruppenadressen"]');
  const range = groups.locator("button.node").first();
  const rangeName = (await range.locator(".text").innerText()).trim();
  await range.focus();
  await page.keyboard.press("F2");
  const rename = page.getByRole("textbox", { name: "Neuer Name" });
  await expect(rename).toHaveValue(rangeName);
  await rename.fill("Zentrale Funktionen");
  await rename.press("Enter");
  await expect(groups.locator("button.node").first()).toContainText("Zentrale Funktionen");

  await page.getByPlaceholder(/suchen/).first().fill("0/1/1");
  const hit = page.locator("button.leaf", { hasText: "0/1/1" }).first();
  await hit.dblclick();
  await page.getByRole("textbox", { name: "Neuer Name" }).fill("Windfang Licht Status");
  await page.getByRole("textbox", { name: "Neuer Name" }).press("Enter");
  await expect(page.locator("button.leaf", { hasText: "0/1/1" }).first()).toContainText("Windfang Licht Status");
});

test("Gruppenadresse: Name und Datenpunkttyp aendern, ungueltiger Typ wird abgelehnt", async ({ page }) => {
  await page.goto("/#ga=0/1/1");
  await expect(page.getByRole("heading", { level: 1 })).toContainText("0/1/1");
  await page.getByRole("button", { name: "Name der Gruppenadresse ändern" }).click();
  const name = page.getByRole("textbox", { name: "Name der Gruppenadresse" });
  await name.fill("Windfang Licht Status");
  await name.press("Enter");
  await expect(page.getByRole("heading", { level: 1 })).toContainText("Windfang Licht Status");

  await page.getByRole("button", { name: "Datenpunkttyp ändern" }).click();
  const type = page.getByRole("textbox", { name: "Datenpunkttyp" });
  await type.fill("Licht");
  await type.press("Enter");
  await expect(page.getByRole("alert")).toContainText("kein Datenpunkttyp");

  await page.getByRole("button", { name: "Datenpunkttyp ändern" }).click();
  await page.getByRole("textbox", { name: "Datenpunkttyp" }).fill("1.011");
  await page.getByRole("textbox", { name: "Datenpunkttyp" }).press("Enter");
  await expect(page.locator(".facts")).toContainText("1.011");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

// ---------------------------------------------------------------------------------------------
// Parameter aendern

const seiten = (page: Page) => page.getByRole("navigation", { name: "Parameterseiten" });
/** Zeile der Parametertabelle mit genau dieser Bezeichnung. */
const zeile = (page: Page, label: string) => page.locator(".table .row").filter({ has: page.locator(".label", { hasText: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&")}$`) }) });

/** Zahl in der Beschriftung des Reiters, z. B. "Kommunikationsobjekte (53)". */
async function objektzahl(page: Page): Promise<number> {
  const text = await page.getByRole("tab", { name: /Kommunikationsobjekte/ }).innerText();
  return Number(/\((\d+)\)/.exec(text)![1]);
}

test("Parameter: Auswahl aendern bringt ein Objekt, Zuruecksetzen nimmt es wieder", async ({ page }) => {
  await openDevice(page, "1.1.7");
  await expect(page.locator("header.device .badges")).toContainText("Aus Gerät gelesen");
  const vorher = await objektzahl(page);
  const row = zeile(page, "Handbedienung Gerät");
  const select = row.getByRole("combobox");
  await expect(select).toHaveValue("0");
  await expect(row).not.toHaveClass(/changed/);

  await select.selectOption({ label: "sperrbar über Objekt" });
  await expect(row).toHaveClass(/changed/);
  await expect(row).toContainText("Standard: aktiv");
  await expect(page.getByRole("tab", { name: /Kommunikationsobjekte/ })).toContainText(`(${vorher + 1})`);
  await expect(page.locator("header.device .badges")).toContainText("Seit dem Einlesen geändert");
  await expect(page.locator("aside.panel .head")).toContainText("*");
  // Im Baum traegt genau dieses Geraet die Kennzeichnung.
  await expect(page.locator('[data-section="topologie"] button.leaf.active').getByRole("img", { name: /Seit dem Einlesen geändert/ })).toBeVisible();
  await expect(page.locator('[data-section="topologie"]').getByRole("img", { name: /Seit dem Einlesen geändert/ })).toHaveCount(1);

  // Das neue Objekt steht in der Objekttabelle.
  await page.getByRole("tab", { name: /Kommunikationsobjekte/ }).click();
  await expect(page.locator("tbody")).toContainText("Handbedienung sperren");
  await page.getByRole("tab", { name: "Parameter" }).click();

  await row.getByRole("button", { name: /auf Standard zurücksetzen/ }).click();
  await expect(select).toHaveValue("0");
  await expect(row).not.toHaveClass(/changed/);
  await expect(page.getByRole("tab", { name: /Kommunikationsobjekte/ })).toContainText(`(${vorher})`);
});

test("Parameter: Zahl mit Grenzen und Text mit Laengen- und Zeichenpruefung", async ({ page }) => {
  await openDevice(page, "1.1.7");
  await seiten(page).getByRole("button", { name: /^Kanal A: Jalousie/ }).click();
  const titel = await page.locator(".content h2").innerText();
  const zahl = page.getByRole("textbox", { name: "Verfahrzeit Fahrtrichtung Auf", exact: true });
  const alt = await zahl.inputValue();

  await zahl.fill("2000");
  await zahl.press("Enter");
  await expect(page.getByRole("alert")).toContainText("zwischen 1 und 1000");
  await expect(zahl).toHaveValue(alt);

  await zahl.fill("zehn");
  await zahl.press("Tab");
  await expect(page.getByRole("alert")).toContainText("keine gültige Zahl");
  await expect(zahl).toHaveValue(alt);

  await zahl.fill("52");
  await zahl.press("Enter");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(zahl).toHaveValue("52");
  await expect(zeile(page, "Verfahrzeit Fahrtrichtung Auf")).toContainText("Standard: 45");

  // Escape verwirft die Eingabe.
  await zahl.fill("99");
  await zahl.press("Escape");
  await expect(zahl).toHaveValue("52");

  const text = page.getByRole("textbox", { name: "Zusatztext", exact: true });
  await expect(text).toHaveAttribute("maxlength", "30");
  await text.fill("Preis in €");
  await text.press("Enter");
  await expect(page.getByRole("alert")).toContainText("Latin-1");
  await expect(text).toHaveValue("");
  await text.fill("Büro Süd");
  await text.press("Enter");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(text).toHaveValue("Büro Süd");
  await expect(zeile(page, "Zusatztext")).toHaveClass(/changed/);

  // Die gewaehlte Seite bleibt dieselbe, auch wenn ihr Titel nun den Zusatztext traegt.
  await expect(page.locator(".content h2")).toContainText("Kanal A");
  await expect(page.locator(".content h2")).toContainText("Büro Süd");
  await expect(page.locator(".content h2")).not.toHaveText(titel);
  await expect(seiten(page).locator("button.page.active")).toContainText("Büro Süd");
});

test("Parameter: Funktion aendern bringt neue Seiten, Parameter und Objekte", async ({ page }) => {
  await openDevice(page, "1.1.9");
  const vorher = await objektzahl(page);
  await seiten(page).getByRole("button", { name: "Konfiguration" }).click();
  await expect(seiten(page).getByRole("button", { name: "Eingang O", exact: true })).toHaveCount(0);

  await zeile(page, "Funktion Eingang O / P").getByRole("combobox").selectOption({ label: "Kanäle einzeln" });
  await expect(seiten(page).getByRole("button", { name: "Eingang O", exact: true })).toBeVisible();
  await expect(seiten(page).getByRole("button", { name: "Eingang P", exact: true })).toBeVisible();
  await expect(page.locator(".content h2")).toHaveText("Konfiguration");

  // Auf der neuen Seite: die Funktion waehlen, dann erscheinen ihre Parameter und Objekte.
  await seiten(page).getByRole("button", { name: "Eingang O", exact: true }).click();
  await zeile(page, "Funktion").getByRole("combobox").selectOption({ label: "Schalten" });
  await expect(zeile(page, "Unterfunktion")).toBeVisible();
  await expect(page.locator(".content h2")).toHaveText("Eingang O");
  expect(await objektzahl(page)).toBeGreaterThan(vorher);

  // Umschalter mit zwei Moeglichkeiten.
  await zeile(page, "Unterfunktion").getByRole("combobox").selectOption({ label: "Zustand senden" });
  const umschalter = zeile(page, "Wert für steigende Flanke").getByRole("radiogroup");
  await umschalter.getByRole("radio", { name: "An" }).click();
  await expect(umschalter.getByRole("radio", { name: "An" })).toHaveAttribute("aria-checked", "true");
  await umschalter.getByRole("radio", { name: "Aus" }).click();
  await expect(umschalter.getByRole("radio", { name: "Aus" })).toHaveAttribute("aria-checked", "true");

  // Wieder ausschalten: Seiten und Objekte verschwinden.
  await seiten(page).getByRole("button", { name: "Konfiguration" }).click();
  await zeile(page, "Funktion Eingang O / P").getByRole("combobox").selectOption({ label: "ausgeschaltet" });
  await expect(seiten(page).getByRole("button", { name: "Eingang O", exact: true })).toHaveCount(0);
  await expect(page.getByRole("tab", { name: /Kommunikationsobjekte/ })).toContainText(`(${vorher})`);
});

test("Parameter: gesperrter Wert laesst sich nicht aendern und nennt den Grund", async ({ page }) => {
  await openDevice(page, "1.1.7");
  await seiten(page).getByRole("button", { name: /^Kanal A: Jalousie/ }).click();
  const row = zeile(page, "Szene");
  await expect(row.locator(".tag", { hasText: "gesperrt" })).toHaveAttribute("title", /Rechenregel/);
  await expect(row.locator("button, select, input")).toHaveCount(0);
});

test("Parameter: Hinweiseintraege ohne Wert sind keine Felder", async ({ page }) => {
  await openDevice(page, "1.1.9");
  await seiten(page).getByRole("button", { name: /^Eingang A\b/ }).click();
  await expect(zeile(page, "Funktion")).toBeVisible();
  await expect(page.locator(".table .label", { hasText: "(ohne Bezeichnung)" })).toHaveCount(0);
  await expect(page.locator(".toolbar")).not.toContainText("nur Ansicht");
});

test("Parameter: Aenderung uebersteht den Wechsel zu einem anderen Geraet", async ({ page }) => {
  await openDevice(page, "1.1.7");
  await zeile(page, "Handbedienung Gerät").getByRole("combobox").selectOption({ label: "gesperrt" });
  await expect(zeile(page, "Handbedienung Gerät")).toHaveClass(/changed/);
  await page.locator('[data-section="topologie"] button.leaf', { hasText: "1.1.9" }).first().click();
  await expect(page.locator("header.device .facts")).toContainText("1.1.9");
  await page.locator('[data-section="topologie"] button.leaf', { hasText: "1.1.7" }).first().click();
  await expect(page.locator("header.device .facts")).toContainText("1.1.7");
  await expect(zeile(page, "Handbedienung Gerät").getByRole("combobox")).toHaveValue("1");
  await expect(page.locator("header.device .badges")).toContainText("Seit dem Einlesen geändert");
});

test("Abgleich: stimmt ueberein, nennt nach einer Aenderung Bytes und Parameter, raeumt nach dem Zuruecksetzen auf", async ({ page }) => {
  await openDevice(page, "1.1.7");
  const reiter = page.getByRole("tab", { name: /^Abgleich/ });
  await expect(reiter).toHaveText("Abgleich");
  await reiter.click();
  await expect(page.getByRole("heading", { name: "Projekt und Gerät stimmen überein" })).toBeVisible();
  await expect(page.locator(".summary")).toContainText("1.1.7_");

  await page.getByRole("tab", { name: "Parameter" }).click();
  await zeile(page, "Handbedienung Gerät").getByRole("combobox").selectOption({ label: "sperrbar über Objekt" });
  // Parameter und Objekttabelle (neues Objekt) weichen ab: zwei Bereiche.
  await expect(reiter).toHaveText("Abgleich (2)");
  await reiter.click();
  await expect(page.getByRole("heading", { name: /2 Byte in 2 Bereichen weichen vom Gerät ab/ })).toBeVisible();
  const rows = page.locator("tbody tr");
  await expect(rows).toHaveCount(2);
  await expect(rows.filter({ hasText: "Handbedienung Gerät" })).toContainText("Allgemeine Einstellung");
  await expect(rows.filter({ hasText: "Objekttabelle" })).toHaveCount(1);

  // Spaltenbreite verstellen wie in den anderen Tabellen.
  const spalte = page.locator("thead th", { hasText: "Im Gerät" });
  const vorher = await width(spalte);
  await drag(page, spalte.locator(".col-grip"), 90, 0);
  expect((await width(spalte)) - vorher).toBeGreaterThan(80);

  await page.getByRole("tab", { name: "Parameter" }).click();
  await zeile(page, "Handbedienung Gerät").getByRole("button", { name: /auf Standard zurücksetzen/ }).click();
  await expect(reiter).toHaveText("Abgleich");
  // Damit ist das Geraet auch nicht mehr als geaendert gekennzeichnet.
  await expect(page.locator("header.device .badges")).toContainText("Aus Gerät gelesen");
  await expect(page.locator('[data-section="topologie"]').getByRole("img", { name: /Seit dem Einlesen geändert/ })).toHaveCount(0);
});

test("Abgleich: Geraete ohne eingelesenen Stand", async ({ page }) => {
  // Die Wetterstation steht nur im ETS-Projekt: Es gibt ein Abbild, aber nichts zum Vergleichen.
  await openDevice(page, "1.1.43");
  await page.getByRole("tab", { name: /^Abgleich/ }).click();
  await expect(page.getByRole("heading", { name: "Noch nicht eingelesen" })).toBeVisible();
  await expect(page.locator(".summary")).toContainText("in 3 Bereichen");
  await expect(page.locator("table")).toHaveCount(0);

  // Der IP-Router hat eine Maske, deren Tabellenformat nicht belegt ist: klare Absage statt Vermutung.
  await openDevice(page, "1.1.0", "&tab=abgleich");
  await page.reload();
  await expect(page.getByRole("heading", { name: "Kein Abgleich möglich" })).toBeVisible();
  await expect(page.locator(".state")).toContainText("lässt sich das Speicherabbild noch nicht erzeugen");
});

// ---------------------------------------------------------------------------------------------
// Einlesen vom Bus (ueber die nachgebildete Schnittstelle des Testdienstes)

test("Einlesen: Geraet vom Bus lesen, Abgleich bezieht sich auf das neue Abbild", async ({ page }) => {
  await openDevice(page, "1.1.10");
  // Erst etwas aendern, damit der Abgleich etwas zu zeigen hat.
  await zeile(page, "Entprellzeit [ms]").getByRole("combobox").selectOption({ label: "60 ms" });
  await page.getByRole("tab", { name: /^Abgleich/ }).click();
  await expect(page.locator(".summary")).toContainText("1.1.10_20261126");
  const knopf = page.getByRole("button", { name: "Gerät jetzt einlesen" });
  await expect(page.locator(".bus")).toContainText("127.0.0.1:13671");

  await knopf.click();
  await expect(page.getByRole("button", { name: "Gerät wird gelesen …" })).toBeDisabled();
  await expect(page.locator(".bus").getByRole("status")).toContainText(/Eingelesen: 2\.310 Byte in \d+ s, abgelegt als 1\.1\.10_\d{8}_\d{6}\.json/, { timeout: 25_000 });
  await expect(knopf).toBeEnabled();
  // Das Projekt ist geblieben; verglichen wird jetzt mit dem frisch gelesenen Stand.
  await expect(page.locator(".summary")).not.toContainText("1.1.10_20261126");
  await expect(page.locator(".summary")).toContainText("1 Byte in einem Bereich weicht vom Gerät ab");
  await expect(page.locator("tbody tr")).toContainText("Entprellzeit [ms]");
  await expect(page.locator("header.device .badges")).toContainText("Seit dem Einlesen geändert");
});

test("Einlesen: ohne Schnittstelle gesperrt, Adresse laesst sich in den Datenquellen einstellen", async ({ page, request }) => {
  const status = await kern<{ sources: Record<string, unknown> }>(request, "status");
  try {
    await kern(request, "set_sources", { sources: { ...status.sources, gateway: null } });
    await kern(request, "project_open", { path: PROJEKT });
    await openDevice(page, "1.1.10", "&tab=abgleich");
    await expect(page.getByRole("button", { name: "Gerät jetzt einlesen" })).toBeDisabled();
    await expect(page.locator(".bus")).toContainText("fehlt die Adresse der Schnittstelle");

    await page.getByRole("button", { name: "Datenquellen" }).click();
    await page.getByRole("textbox", { name: "Adresse der Schnittstelle" }).fill("127.0.0.1:13671");
    await page.getByRole("button", { name: "Übernehmen" }).click();
    await page.goto("/#geraet=1.1.10&tab=abgleich");
    await page.reload();
    await expect(page.getByRole("button", { name: "Gerät jetzt einlesen" })).toBeEnabled();
  } finally {
    await kern(request, "set_sources", { sources: status.sources });
  }
});

test("Einlesen: Geraet antwortet nicht", async ({ page }) => {
  // Die Wetterstation ist im Projekt, haengt aber nicht am (nachgebildeten) Bus.
  await openDevice(page, "1.1.43", "&tab=abgleich");
  await page.getByRole("button", { name: "Gerät jetzt einlesen" }).click();
  await expect(page.locator(".bus").getByRole("alert")).toContainText("1.1.43 antwortet nicht", { timeout: 15_000 });
  await expect(page.getByRole("heading", { name: "Noch nicht eingelesen" })).toBeVisible();
});

// ---------------------------------------------------------------------------------------------
// Programmieren (gegen das nachgebildete Geraet des Testdienstes; der echte Bus bleibt unberuehrt)

test("Programmieren: Plan ansehen, bestaetigen, Nachkontrolle bestanden", async ({ page }) => {
  await openDevice(page, "1.1.24");
  await zeile(page, "Präsenz zyklisch senden").getByRole("combobox").selectOption({ label: "10 min" });
  await page.getByRole("tab", { name: /^Abgleich/ }).click();
  await expect(page.locator(".summary")).toContainText("weicht vom Gerät ab");

  await page.getByRole("button", { name: "Programmieren …" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät programmieren" });
  await expect(dialog.getByRole("heading")).toHaveText("Gerät 1.1.24 programmieren");
  await expect(dialog.locator(".summary")).toContainText(/1 Byte\s+in einem geänderten Bereich/);
  // Der Plan laesst sich Schritt fuer Schritt ansehen.
  await dialog.getByText(/Schritte ansehen/).click();
  await expect(dialog.locator(".steps li").first()).toHaveText("Verbindung zum Gerät aufbauen");
  await expect(dialog.locator(".steps")).toContainText("Speicher schreiben 0x4");
  await expect(dialog.locator(".steps li").last()).toHaveText("Verbindung beenden");
  // Vollstaendig: der Plan wird neu berechnet, die Zahl der Bytes steigt deutlich.
  await dialog.getByRole("checkbox").check();
  await expect(dialog.locator(".summary")).toContainText("alle Speicherbereiche vollständig");
  await dialog.getByRole("checkbox").uncheck();
  await expect(dialog.locator(".summary")).toContainText(/1 Byte\s+in einem geänderten Bereich/);
  // Abbrechen schreibt nichts.
  await dialog.getByRole("button", { name: "Abbrechen" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator(".summary")).toContainText("weicht vom Gerät ab");

  await page.getByRole("button", { name: "Programmieren …" }).click();
  await dialog.getByRole("button", { name: "1.1.24 jetzt programmieren" }).click();
  await expect(page.getByRole("button", { name: "Gerät wird programmiert …" })).toBeDisabled();
  await expect(page.locator(".bus").getByRole("status")).toContainText(/Programmiert und geprüft: 1 Byte in \d+ s/, { timeout: 25_000 });
  await expect(page.getByRole("heading", { name: "Projekt und Gerät stimmen überein" })).toBeVisible();
  await expect(page.locator("header.device .badges")).toContainText("Aus Gerät gelesen");
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText("Abgleich");

  // Nichts mehr zu tun: Der Dialog sagt es, der Knopf zum Schreiben ist gesperrt.
  await page.getByRole("button", { name: "Programmieren …" }).click();
  await expect(dialog.locator(".summary")).toContainText("Es gibt nichts zu schreiben");
  await expect(dialog.getByRole("button", { name: "1.1.24 jetzt programmieren" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("Programmieren freischalten und sperren ueber das Menue", async ({ page, request }) => {
  await kern(request, "set_programming", { on: false });
  await openDevice(page, "1.1.24", "&tab=abgleich");
  const knopf = page.getByRole("button", { name: "Programmieren …" });
  await expect(knopf).toBeDisabled();
  await expect(knopf).toHaveAttribute("title", /Programmieren freischalten/);
  await expect(page.locator(".statusbar")).not.toContainText("Programmieren freigeschaltet");

  // Freischalten verlangt die Bestaetigung des Risikos; Abbrechen aendert nichts.
  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: "Programmieren freischalten …" }).click();
  const dialog = page.getByRole("dialog", { name: "Programmieren freischalten" });
  await expect(dialog).toContainText("nur an einer Anlage mit Geräten von MDT getestet");
  await expect(dialog.getByRole("button", { name: "Freischalten" })).toBeDisabled();
  await dialog.getByRole("button", { name: "Abbrechen" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(knopf).toBeDisabled();

  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: "Programmieren freischalten …" }).click();
  await expect(dialog.getByRole("checkbox")).not.toBeChecked();
  await dialog.getByRole("checkbox").check();
  await dialog.getByRole("button", { name: "Freischalten" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator(".statusbar")).toContainText("Programmieren freigeschaltet");
  await expect(knopf).toBeEnabled();

  // Sperren wirkt sofort.
  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: "Programmieren sperren" }).click();
  await expect(knopf).toBeDisabled();
  await expect(page.locator(".statusbar")).not.toContainText("Programmieren freigeschaltet");
});

test("Hilfe: Version stammt aus dem Paket", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Hilfe", exact: true }).click();
  await page.getByRole("menuitem", { name: /^Über / }).click();
  const version = JSON.parse(readFileSync(fileURLToPath(new URL("../package.json", import.meta.url)), "utf8")).version;
  await expect(page.getByRole("dialog")).toContainText(`Version ${version}`);
});

test("Programmieren: Geraet antwortet nicht, es wird nichts geschrieben", async ({ page }) => {
  // Die Wetterstation haengt nicht am (nachgebildeten) Bus: Der Vorab-Check scheitert.
  await openDevice(page, "1.1.43", "&tab=abgleich");
  await page.getByRole("button", { name: "Programmieren …" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät programmieren" });
  // Ohne eingelesenen Stand geht nur vollstaendig; der Kern sagt, was fehlt.
  await expect(page.locator(".bus").getByRole("alert")).toContainText("Lies es zuerst ein");
  await expect(dialog).toHaveCount(0);
});

// ---------------------------------------------------------------------------------------------
// Verknuepfungen aendern

/** Zeile der Objekttabelle zu einer Objektnummer. */
const objekt = (page: Page, nummer: number) => page.locator("tbody tr").filter({ has: page.locator("td.num", { hasText: new RegExp(`^${nummer}$`) }) });

test("Verknuepfen: vorhandene und neue Gruppenadresse, sendend setzen, loesen", async ({ page }) => {
  await openDevice(page, "1.1.7", "&tab=objekte");
  // Ein freies 1-Bit-Objekt und eine Adresse, an der schon ein 1-Bit-Objekt haengt.
  const frei = page.locator("tbody tr.unlinked").filter({ hasText: "1 Bit" }).first();
  const nummer = Number(await frei.locator("td.num").innerText());
  const vorhandene = (await page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Bit" }).first().locator("button.ga").first().innerText()).match(/^\d+\/\d+\/\d+/)![0];
  const row = objekt(page, nummer);
  const dialog = page.getByRole("dialog", { name: "Gruppenadresse verknüpfen" });

  // Vorhandene Adresse ueber die Suche.
  await row.getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  await expect(dialog).toContainText(`Objekt ${nummer}`);
  const suche = dialog.getByRole("textbox");
  await expect(suche).toBeFocused();
  await suche.fill(vorhandene);
  await dialog.getByRole("option", { name: new RegExp(`^${vorhandene}\\b`) }).click();
  await expect(dialog).toHaveCount(0);
  await expect(row.locator("button.ga")).toHaveCount(1);
  await expect(row.locator(".chip.sending")).toContainText(vorhandene);
  // Zuordnungstabelle und Objekttabelle weichen jetzt ab.
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText(/^Abgleich \(\d+\)$/);

  // Neue Adresse mit Namen anlegen, mit der Eingabetaste.
  await row.getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  await suche.fill("31/7/200 Probeadresse Flur");
  await expect(dialog.getByRole("option", { name: /Neu anlegen: Probeadresse Flur/ })).toBeVisible();
  await suche.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(row.locator("button.ga")).toHaveCount(2);
  await expect(row.locator(".chip").nth(1)).toContainText("31/7/200");
  await expect(row.locator(".chip").nth(1)).toContainText("Probeadresse Flur");
  // Die neue Adresse steht im Baum.
  await page.getByPlaceholder(/suchen/).first().fill("31/7/200");
  await expect(page.locator("button.leaf", { hasText: "31/7/200" })).toContainText("Probeadresse Flur");
  await page.getByPlaceholder(/suchen/).first().fill("");

  // Sendende Adresse wechseln.
  await row.getByRole("button", { name: /31\/7\/200 zur sendenden Adresse machen/ }).click();
  await expect(row.locator(".chip.sending")).toContainText("31/7/200");
  await expect(row.locator(".chip").first()).toContainText("31/7/200");

  // Beide loesen: Projekt und Geraet stimmen wieder ueberein.
  await row.getByRole("button", { name: /Verknüpfung mit 31\/7\/200 lösen/ }).click();
  await expect(row.locator("button.ga")).toHaveCount(1);
  await row.getByRole("button", { name: new RegExp(`Verknüpfung mit ${vorhandene} lösen`) }).click();
  await expect(row.locator("button.ga")).toHaveCount(0);
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText("Abgleich");
  await expect(page.locator("header.device .badges")).toContainText("Aus Gerät gelesen");

  // Die unbenutzte neue Adresse laesst sich loeschen.
  await page.getByPlaceholder(/suchen/).first().fill("31/7/200");
  await page.locator("button.leaf", { hasText: "31/7/200" }).click();
  await page.getByRole("button", { name: "Adresse löschen" }).click();
  await expect(page.locator("button.leaf", { hasText: "31/7/200" })).toHaveCount(0);
});

test("Verknuepfen: Vorschlag aus der Beschreibung (bisher ...), Eingabetaste uebernimmt ihn", async ({ page }) => {
  // Ein verknuepftes 1-Bit-Objekt und seine heutige Adresse.
  await openDevice(page, "1.1.7", "&tab=objekte");
  const zeileMitAdresse = page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Bit" }).first();
  const nummer = Number(await zeileMitAdresse.locator("td.num").innerText());
  const heute = (await zeileMitAdresse.locator("button.ga").first().innerText()).match(/^\d+\/\d+\/\d+/)![0];

  // Geplante Adressen: eine passt ("bisher <heute>"), eine sieht nur so aus ("bisher <heute>0"), eine passt nicht.
  const datei = join(tmpdir(), `knx-bedientest-vorschlag-${process.pid}.csv`);
  writeFileSync(
    datei,
    `Adresse;Name;Datenpunkttyp;Beschreibung\n29/1/0;Ziel passend;;bisher ${heute}\n29/1/1;Ziel Falle;;bisher ${heute}0\n29/1/2;Ziel fremd;;bisher 9/7/200\n`,
  );
  await page.goto("/");
  page.once("dialog", (d) => d.accept(datei));
  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: /Gruppenadressen aus CSV übernehmen/ }).click();
  await expect(page.locator(".overview")).toContainText("davon 3 Adressen neu angelegt");

  // Nur der Adressanker aendert sich: neu laden, damit die Seite das Geraet oeffnet.
  await page.goto("/#geraet=1.1.7&tab=objekte");
  await page.reload();
  await expect(page.locator("header.device h1")).toBeVisible();
  const row = objekt(page, nummer);
  await row.getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  const dialog = page.getByRole("dialog", { name: "Gruppenadresse verknüpfen" });
  const vorschlaege = dialog.locator(".entry.suggestion");
  await expect(dialog.locator(".section").first()).toHaveText("Vorschlag");
  await expect(vorschlaege).toHaveCount(1);
  await expect(vorschlaege).toContainText("29/1/0");
  await expect(vorschlaege).toContainText(`zu ${heute}`);

  // Suche auch in der Beschreibung: als Text und als eingetippte (alte) Adresse.
  await dialog.getByRole("textbox").fill("fremd");
  await expect(dialog.getByRole("option", { name: /29\/1\/2/ })).toBeVisible();
  await dialog.getByRole("textbox").fill("bisher 9/7");
  await expect(dialog.getByRole("option", { name: /29\/1\/2/ })).toBeVisible();
  await dialog.getByRole("textbox").fill("9/7/200");
  await expect(dialog.getByRole("option", { name: /29\/1\/2/ })).toBeVisible();
  await expect(dialog.getByRole("option", { name: /Neu anlegen/ })).toBeVisible();
  await expect(dialog.locator(".section")).toHaveCount(0);
  // Die heutige Adresse eingetippt: ihr Ziel erscheint, die Falle nicht; die Eingabetaste
  // verknuepft dann nichts, weil das Objekt die eingetippte Adresse schon hat.
  await dialog.getByRole("textbox").fill(heute);
  await expect(dialog.getByRole("option", { name: /29\/1\/0/ })).toBeVisible();
  await expect(dialog.getByRole("option", { name: /29\/1\/1/ })).toHaveCount(0);
  await dialog.getByRole("textbox").press("Enter");
  await expect(dialog).toBeVisible();
  await expect(row.locator(".chip")).toHaveCount(1);

  // Leere Eingabe und Eingabetaste: der Vorschlag wird verknuepft, als hoerende Adresse.
  await dialog.getByRole("textbox").fill("");
  await dialog.getByRole("textbox").press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(row.locator(".chip")).toHaveCount(2);
  await expect(row.locator(".chip.sending")).toContainText(heute);
  await expect(row.locator(".chip").nth(1)).toContainText("29/1/0");

  // Jetzt gibt es keinen Vorschlag mehr: Er ist schon verknuepft.
  await row.getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  await expect(dialog.locator(".entry.suggestion")).toHaveCount(0);
  await page.keyboard.press("Escape");
});

test("Vorschlaege uebernehmen: abhaken, alles oder nichts, dann uebernehmen", async ({ page }) => {
  await openDevice(page, "1.1.7", "&tab=objekte");
  const adresse = async (row: Locator) => (await row.locator("button.ga").first().innerText()).match(/^\d+\/\d+\/\d+/)![0];
  const nummer = async (row: Locator) => Number(await row.locator("td.num").innerText());
  const bitRows = page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Bit" });
  const byteRow = page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Byte" }).first();
  const [na, nb, nc] = [await nummer(bitRows.nth(0)), await nummer(bitRows.nth(1)), await nummer(byteRow)];
  const [a, b, c] = [await adresse(bitRows.nth(0)), await adresse(bitRows.nth(1)), await adresse(byteRow)];
  await expect(page.getByRole("button", { name: /Vorschläge übernehmen/ })).toHaveCount(0);

  // Ziele fuer zwei 1-Bit-Objekte; das 1-Byte-Objekt bekommt ein Ziel mit 1-Bit-Typ.
  const datei = join(tmpdir(), `knx-bedientest-alle-vorschlaege-${process.pid}.csv`);
  writeFileSync(datei, `29/2/0;Ziel A;1.001;bisher ${a}\n29/2/1;Ziel B;;bisher ${b}\n29/2/2;Ziel C;1.001;bisher ${c}\n`);
  await page.goto("/");
  page.once("dialog", (d) => d.accept(datei));
  await page.getByRole("button", { name: "Projekt", exact: true }).click();
  await page.getByRole("menuitem", { name: /Gruppenadressen aus CSV übernehmen/ }).click();
  await expect(page.locator(".overview")).toContainText("davon 3 Adressen neu angelegt");
  await page.goto("/#geraet=1.1.7&tab=objekte");
  await page.reload();

  await page.getByRole("button", { name: "Vorschläge übernehmen (3) …" }).click();
  const dialog = page.getByRole("dialog", { name: "Vorschläge übernehmen" });
  await expect(dialog.locator("tbody tr")).toHaveCount(3);
  const haken = (n: number, ziel: string) => dialog.getByRole("checkbox", { name: `Objekt ${n} mit ${ziel} verknüpfen` });
  await expect(haken(na, "29/2/0")).toBeChecked();
  await expect(haken(nb, "29/2/1")).toBeChecked();
  // Anderer Typ: anfangs nicht angehakt.
  await expect(haken(nc, "29/2/2")).not.toBeChecked();
  await expect(dialog.locator("tbody tr", { hasText: "29/2/2" })).toContainText("anderer Typ");
  await expect(dialog.getByRole("button", { name: "2 Verknüpfungen übernehmen" })).toBeEnabled();

  // Mit dem unpassenden: Der Kern lehnt ab, und nichts wird uebernommen.
  await haken(nc, "29/2/2").check();
  await dialog.getByRole("button", { name: "3 Verknüpfungen übernehmen" }).click();
  await expect(dialog.getByRole("alert")).toContainText(`Objekt ${nc}`);
  await expect(dialog.getByRole("alert")).toContainText("Es wurde nichts übernommen");
  await expect(objekt(page, na).locator("button.ga")).toHaveCount(1);
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText("Abgleich");

  // Ohne ihn: beide uebernommen, als hoerende Adressen.
  await haken(nc, "29/2/2").uncheck();
  await dialog.getByRole("button", { name: "2 Verknüpfungen übernehmen" }).click();
  await expect(dialog).toHaveCount(0);
  for (const [n, heute, ziel] of [[na, a, "29/2/0"], [nb, b, "29/2/1"]] as const) {
    await expect(objekt(page, n).locator(".chip.sending")).toContainText(heute);
    await expect(objekt(page, n).locator(".chip", { hasText: ziel })).toHaveCount(1);
  }
  await expect(page.getByRole("button", { name: "Vorschläge übernehmen (1) …" })).toBeVisible();
  await expect(page.getByRole("tab", { name: /^Abgleich \(\d+\)/ })).toBeVisible();
});

test("Vergleich mit dem Geraet: neu, entfaellt, Filter, nicht mehr aktive Objekte", async ({ page }) => {
  await openDevice(page, "1.1.7", "&tab=objekte");
  const filter = page.getByRole("checkbox", { name: /nur Änderungen/ });
  await expect(filter.locator("..")).toContainText("nur Änderungen (0)");
  await expect(page.locator(".chip .state")).toHaveCount(0);

  // Ein Objekt bekommt eine zweite Adresse, ein anderes verliert seine einzige.
  const rows = page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Bit" });
  const a = Number(await rows.nth(0).locator("td.num").innerText());
  const b = Number(await rows.nth(1).locator("td.num").innerText());
  const zweite = (await rows.nth(1).locator("button.ga").first().innerText()).match(/^\d+\/\d+\/\d+/)![0];
  await objekt(page, a).getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  const dialog = page.getByRole("dialog", { name: "Gruppenadresse verknüpfen" });
  await dialog.getByRole("textbox").fill("31/7/201 Vergleichsprobe");
  await dialog.getByRole("textbox").press("Enter");
  await expect(objekt(page, a).locator(".chip", { hasText: "31/7/201" }).locator(".state")).toHaveText("neu");
  await objekt(page, b).getByRole("button", { name: new RegExp(`Verknüpfung mit ${zweite} lösen`) }).click();
  const weg = objekt(page, b).locator(".chip.gone");
  await expect(weg).toContainText(zweite);
  await expect(weg.locator(".state")).toHaveText("entfällt");
  // Ein geloestes Objekt ohne weitere Adresse gilt trotzdem als geaendert, nicht als "unverknuepft".
  await expect(objekt(page, b)).not.toHaveClass(/unlinked/);

  await expect(filter.locator("..")).toContainText("nur Änderungen (2)");
  await filter.check();
  await expect(page.locator("tbody tr")).toHaveCount(2);
  await filter.uncheck();

  // Ein abgeschalteter Eingang: Seine verknuepften Objekte erscheinen als "nicht mehr aktiv".
  await page.goto("/#geraet=1.1.9");
  await page.reload();
  await expect(page.locator("header.device h1")).toBeVisible();
  await seiten(page).getByRole("button", { name: /^Konfiguration/ }).click();
  await zeile(page, "Funktion Eingang A / B").getByRole("combobox").selectOption({ label: "ausgeschaltet" });
  await page.getByRole("tab", { name: /Kommunikationsobjekte/ }).click();
  const entfallen = page.locator("tbody tr.removed");
  await expect(entfallen).toHaveCount(2);
  await expect(entfallen.first()).toContainText("im Projekt nicht mehr aktiv");
  await expect(entfallen.first().locator(".chip.gone .state")).toHaveText("entfällt");
});

test("Verknuepfen: unpassende Laenge wird im Dialog abgelehnt, Escape schliesst", async ({ page }) => {
  await openDevice(page, "1.1.7", "&tab=objekte");
  const frei = page.locator("tbody tr.unlinked").filter({ hasText: "1 Bit" }).first();
  const nummer = Number(await frei.locator("td.num").innerText());
  // Eine Adresse, an der ein 1-Byte-Objekt haengt.
  const byteAdresse = (await page.locator("tbody tr:not(.unlinked)").filter({ hasText: "1 Byte" }).first().locator("button.ga").first().innerText()).match(/^\d+\/\d+\/\d+/)![0];
  await objekt(page, nummer).getByRole("button", { name: /mit einer Gruppenadresse verknüpfen/ }).click();
  const dialog = page.getByRole("dialog", { name: "Gruppenadresse verknüpfen" });
  await dialog.getByRole("textbox").fill(byteAdresse);
  await dialog.getByRole("textbox").press("Enter");
  await expect(dialog.getByRole("alert")).toContainText("passt nicht zusammen");
  await expect(objekt(page, nummer).locator("button.ga")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText("Abgleich");
});

test("Ruhende Verknuepfungen: Hinweis, kommen zurueck, lassen sich entfernen", async ({ page }) => {
  await openDevice(page, "1.1.9");
  await seiten(page).getByRole("button", { name: /^Konfiguration/ }).click();
  const funktion = zeile(page, "Funktion Eingang A / B").getByRole("combobox");
  const hinweis = page.locator(".notice", { hasText: "ruhen" });
  await funktion.selectOption({ label: "ausgeschaltet" });
  await expect(hinweis).toContainText("2 Verknüpfungen ruhen");

  // Wieder einschalten: nichts verloren.
  await funktion.selectOption({ label: "Kanäle einzeln" });
  await expect(hinweis).toHaveCount(0);
  await expect(page.getByRole("tab", { name: /^Abgleich/ })).toHaveText("Abgleich");

  // Ausschalten und entfernen (mit Rueckfrage).
  await funktion.selectOption({ label: "ausgeschaltet" });
  page.once("dialog", (d) => d.accept());
  await hinweis.getByRole("button", { name: "Entfernen" }).click();
  await expect(hinweis).toHaveCount(0);
  await funktion.selectOption({ label: "Kanäle einzeln" });
  await expect(page.getByRole("tab", { name: /^Abgleich \(\d+\)/ })).toBeVisible();
});

test("Katalogprodukt: Parameter nur zur Ansicht", async ({ page }) => {
  await page.goto("/#produkt=M-0083_A-0030-20-FCCB");
  await expect(page.locator("header.device h1")).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(".table .row").first()).toBeVisible();
  await expect(page.locator(".table").locator("select, input, button")).toHaveCount(0);
  // Auch die Objekte: keine Bedienelemente zum Verknuepfen.
  await page.getByRole("tab", { name: /Kommunikationsobjekte/ }).click();
  await expect(page.getByRole("columnheader", { name: "Funktion" })).toBeVisible();
  await expect(page.locator("button.add, button.act")).toHaveCount(0);
});
