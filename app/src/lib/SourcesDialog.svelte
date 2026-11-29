<script lang="ts">
  // Auswahl der Datenquellen: Katalogordner und Ordner mit Geraeteabbildern.
  import { untrack } from "svelte";
  import { pickFile, pickFolder } from "./api";
  import type { Sources } from "./types";

  interface Props {
    sources: Sources;
    busy: boolean;
    onapply: (sources: Sources) => void;
    onclose: () => void;
  }
  let { sources, busy, onapply, onclose }: Props = $props();

  // Der Dialog arbeitet auf einer Kopie; erst "Uebernehmen" gibt sie zurueck.
  const start = untrack(() => sources);
  let catalogs = $state<string[]>([...start.catalogs]);
  let dumps = $state<string | null>(start.dumps);
  let switches = $state<string | null>(start.switches);
  let gateway = $state(start.gateway ?? "");

  async function addCatalog() {
    const folder = await pickFolder("Ordner mit Katalogen (.knxprod)");
    if (folder && !catalogs.includes(folder)) catalogs = [...catalogs, folder];
  }
  async function addCatalogFile() {
    const file = await pickFile("Katalog oder Projekt", ["knxprod", "knxproj"]);
    if (file && !catalogs.includes(file)) catalogs = [...catalogs, file];
  }
  async function chooseDumps() {
    dumps = (await pickFolder("Ordner mit Geräteabbildern")) ?? dumps;
  }
  async function chooseSwitches() {
    switches = (await pickFile("Schalterstellungen", ["json"])) ?? switches;
  }
</script>

<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-label="Datenquellen">
  <h2>Datenquellen</h2>

  <h3>Kataloge</h3>
  <p class="muted">
    Ordner oder einzelne Dateien mit Produktdatenbanken der Hersteller (<span class="mono">.knxprod</span>) und
    ETS-Projekten (<span class="mono">.knxproj</span>). Ordner werden mit Unterordnern durchsucht.
  </p>
  <ul>
    {#each catalogs as c}
      <li>
        <span class="path mono">{c}</span>
        <button class="btn small" onclick={() => (catalogs = catalogs.filter((x) => x !== c))}>Entfernen</button>
      </li>
    {/each}
    {#if catalogs.length === 0}<li class="muted">Noch nichts gewählt.</li>{/if}
  </ul>
  <div class="actions">
    <button class="btn" onclick={addCatalog}>Ordner hinzufügen</button>
    <button class="btn" onclick={addCatalogFile}>Datei hinzufügen</button>
  </div>

  <h3>Geräteabbilder</h3>
  <p class="muted">Ordner mit ausgelesenen Speicherabbildern von Geräten (JSON). Optional.</p>
  <ul>
    <li>
      <span class="path mono">{dumps ?? "nicht gewählt"}</span>
      <button class="btn small" onclick={chooseDumps}>Wählen</button>
      {#if dumps}<button class="btn small" onclick={() => (dumps = null)}>Entfernen</button>{/if}
    </li>
  </ul>
  <p class="muted">
    Werte, die nur im Projekt stehen und nicht im Gerät, lassen sich als Datei beigeben. Ohne sie gelten die
    Vorgabewerte des Katalogs.
  </p>
  <ul>
    <li>
      <span class="path mono">{switches ?? "nicht gewählt"}</span>
      <button class="btn small" onclick={chooseSwitches}>Wählen</button>
      {#if switches}<button class="btn small" onclick={() => (switches = null)}>Entfernen</button>{/if}
    </li>
  </ul>

  <h3>Schnittstelle zum Bus</h3>
  <p class="muted">
    IP-Adresse des KNX-IP-Routers oder -Interfaces (KNXnet/IP-Tunneling), z. B. <span class="mono">192.168.0.10</span>. Darüber liest das
    Werkzeug Geräte ein. Geschrieben wird über den Bus nichts.
  </p>
  <input class="gateway mono" type="text" spellcheck="false" autocomplete="off" placeholder="nicht eingestellt" aria-label="Adresse der Schnittstelle" bind:value={gateway} />

  <div class="actions end">
    <button class="btn" onclick={onclose}>Abbrechen</button>
    <button class="btn primary" disabled={busy} onclick={() => onapply({ ...start, catalogs, dumps, switches, gateway: gateway.trim() || null })}>
      {busy ? "Wird gelesen …" : "Übernehmen"}
    </button>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(10, 14, 22, 0.45);
    z-index: 10;
  }
  .dialog {
    position: fixed;
    z-index: 11;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(720px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.3);
    padding: 22px 26px;
  }
  h2 {
    margin: 0 0 6px;
    font-size: 18px;
  }
  h3 {
    margin: 18px 0 4px;
    font-size: 14px;
  }
  p {
    margin: 0 0 8px;
  }
  ul {
    list-style: none;
    margin: 0 0 8px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
  }
  li:last-child {
    border-bottom: 0;
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .small {
    padding: 2px 9px;
    font-size: 12px;
  }
  .gateway {
    width: 260px;
    padding: 5px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--field);
    color: var(--text);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions.end {
    justify-content: flex-end;
    margin-top: 20px;
  }
</style>
