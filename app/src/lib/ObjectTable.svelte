<script lang="ts">
  // Aktive Kommunikationsobjekte eines Geraets.
  import type { ObjectRow, RemovedLink } from "./types";
  import { sizeText } from "./pages";
  import { resizableColumns } from "./resize";

  interface Props {
    objects: ObjectRow[];
    device: boolean;
    /** Namen der Gruppenadressen laut Projekt (Adresse in Textform -> Name). */
    names: Record<string, string>;
    /** Sprung zur Uebersicht einer Gruppenadresse. */
    ongroup: (address: string) => void;
    /** Verknuepfungen aendern (nur bei Geraeten im Projekt): hinzufuegen, loesen, sendende waehlen. */
    onadd?: (object: ObjectRow) => void;
    onunlink?: (object: ObjectRow, address: string) => void;
    onsending?: (object: ObjectRow, address: string) => void;
    /** Alle Vorschlaege des Geraets zum Uebernehmen anbieten. */
    onsuggestions?: () => void;
    /** Objekte, die nur im Geraet verknuepft sind (im Projekt nicht aktiv). */
    removed?: RemovedLink[];
  }
  let { objects, device, names, ongroup, onadd, onunlink, onsending, onsuggestions, removed = [] }: Props = $props();

  // Vergleich mit dem eingelesenen Geraet: was neu dazukommt, was entfaellt, wer neu sendet.
  type Mark = "neu" | "wird sendend" | null;
  function mark(o: ObjectRow, g: string, i: number): Mark {
    const dev = o.deviceAddresses;
    if (!dev) return null;
    if (!dev.includes(g)) return "neu";
    if (i === 0 && dev[0] !== g) return "wird sendend";
    return null;
  }
  const gone = (o: ObjectRow): string[] => (o.deviceAddresses ?? []).filter((g) => !o.groupAddresses.includes(g));
  const differs = (o: ObjectRow): boolean =>
    o.deviceAddresses !== null && (gone(o).length > 0 || o.groupAddresses.some((g, i) => mark(o, g, i) !== null));
  const comparable = $derived(objects.some((o) => o.deviceAddresses !== null));
  const changedCount = $derived(objects.filter(differs).length + removed.length);
  let onlyChanges = $state(false);
  const markHelp: Record<string, string> = {
    neu: "Steht nur im Projekt; kommt erst beim Programmieren ins Gerät.",
    "wird sendend": "Im Gerät schon verknüpft, aber nicht sendend; wird beim Programmieren die sendende Adresse.",
  };

  const suggestionCount = $derived(objects.reduce((n, o) => n + (o.suggestions?.length ?? 0), 0));

  let onlyLinked = $state(false);
  let query = $state("");

  const linkedCount = $derived(objects.filter((o) => o.groupAddresses.length > 0).length);
  const shown = $derived(
    objects.filter((o) => {
      if (onlyLinked && o.groupAddresses.length === 0) return false;
      if (onlyChanges && !differs(o)) return false;
      const q = query.trim().toLowerCase();
      if (!q) return true;
      return (
        String(o.number) === q ||
        o.name.toLowerCase().includes(q) ||
        o.function.toLowerCase().includes(q) ||
        o.groupAddresses.some((g) => g.startsWith(q))
      );
    }),
  );

  const flags: [keyof ObjectRow, string, string][] = [
    ["communication", "K", "Kommunikation: Objekt nimmt am Busverkehr teil"],
    ["read", "L", "Lesen: Wert kann vom Bus abgefragt werden"],
    ["write", "S", "Schreiben: Wert kann vom Bus gesetzt werden"],
    ["transmit", "Ü", "Übertragen: Objekt sendet bei Änderung"],
    ["update", "A", "Aktualisieren: Antworten auf Leseanfragen werden übernommen"],
    ["readOnInit", "I", "Beim Start den Wert vom Bus lesen"],
  ];
</script>

<div class="wrap">
  <div class="bar">
    <input class="search" type="search" placeholder="Objekte durchsuchen" bind:value={query} />
    {#if device}
      <label class="toggle"><input type="checkbox" bind:checked={onlyLinked} /> nur verknüpfte</label>
      {#if comparable}
        <label class="toggle" title="Nur Objekte, deren Verknüpfungen sich gegenüber dem eingelesenen Gerät ändern">
          <input type="checkbox" bind:checked={onlyChanges} /> nur Änderungen ({changedCount})
        </label>
      {/if}
    {/if}
    <span class="muted">
      {shown.length} von {objects.length} aktiven Objekten{#if device}, {linkedCount} verknüpft{/if}
    </span>
    {#if onsuggestions && suggestionCount > 0}
      <span class="grow"></span>
      <button class="btn" onclick={onsuggestions} title="Adressen, deren Beschreibung eine heutige Adresse der Objekte nennt">
        Vorschläge übernehmen ({suggestionCount}) …
      </button>
    {/if}
  </div>
  <div class="scroll">
    {#key device}
    <table use:resizableColumns={device ? "objekte-geraet" : "objekte-produkt"}>
      <thead>
        <tr>
          <th class="num">Nr.</th>
          <th>Name</th>
          <th>Funktion</th>
          <th>Länge</th>
          <th>Datenpunkttyp</th>
          <th>Flags</th>
          {#if device}<th>Gruppenadressen</th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each shown as o (o.number)}
          <tr class:unlinked={device && o.groupAddresses.length === 0 && !differs(o)}>
            <td class="num mono">{o.number}</td>
            <td>{o.name}</td>
            <td>{o.function}</td>
            <td class="nowrap">{sizeText(o.sizeBits)}</td>
            <td class="mono">{o.datapointTypes.join(", ")}</td>
            <td class="nowrap">
              {#each flags as [key, letter, help]}
                <span class="flag" class:on={o[key] === true} title={help}>{letter}</span>
              {/each}
            </td>
            {#if device}
              <td>
                {#each o.groupAddresses as g, i}
                  {@const m = mark(o, g, i)}
                  <span class="chip" class:sending={i === 0} class:new={m !== null}>
                    {#if m}<span class="state" title={markHelp[m]}>{m}</span>{/if}
                    <button class="ga mono" title={`${names[g] ? names[g] + " – " : ""}${i === 0 ? "sendende Adresse des Objekts" : "nur hörend"}. Klick zeigt, wer sie noch benutzt.`} onclick={() => ongroup(g)}>{g}{#if names[g]}<span class="ga-name">{names[g]}</span>{/if}</button>
                    {#if onsending && i > 0}
                      <button class="act" title="Zur sendenden Adresse machen" aria-label="Objekt {o.number}: {g} zur sendenden Adresse machen" onclick={() => onsending(o, g)}>↑</button>
                    {/if}
                    {#if onunlink}
                      <button class="act" title="Verknüpfung lösen" aria-label="Objekt {o.number}: Verknüpfung mit {g} lösen" onclick={() => onunlink(o, g)}>×</button>
                    {/if}
                  </span>
                {/each}
                {#each gone(o) as g}
                  <span class="chip gone" title="Heute im Gerät verknüpft, im Projekt nicht mehr: entfällt beim Programmieren.">
                    <span class="state">entfällt</span>
                    <button class="ga mono" onclick={() => ongroup(g)}>{g}{#if names[g]}<span class="ga-name">{names[g]}</span>{/if}</button>
                  </span>
                {/each}
                {#if onadd}
                  <button class="add" title="Mit einer Gruppenadresse verknüpfen" aria-label="Objekt {o.number} mit einer Gruppenadresse verknüpfen" onclick={() => onadd(o)}>+</button>
                {/if}
              </td>
            {/if}
          </tr>
        {/each}
        {#each removed as r (r.number)}
          <tr class="removed" title="Im Gerät verknüpft, im Projekt aber nicht aktiv: Die Verknüpfungen entfallen beim Programmieren.">
            <td class="num mono">{r.number}</td>
            <td>{r.name}</td>
            <td colspan="4" class="muted">im Projekt nicht mehr aktiv</td>
            <td>
              {#each r.groupAddresses as g}
                <span class="chip gone">
                  <span class="state">entfällt</span>
                  <button class="ga mono" onclick={() => ongroup(g)}>{g}{#if names[g]}<span class="ga-name">{names[g]}</span>{/if}</button>
                </span>
              {/each}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {/key}
    {#if shown.length === 0}
      <div class="none muted">Keine Objekte.</div>
    {/if}
  </div>
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 10px 24px;
    border-bottom: 1px solid var(--line);
  }
  .search {
    width: 280px;
    padding: 5px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--field);
  }
  .grow {
    flex: 1;
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .scroll {
    flex: 1;
    overflow: auto;
    min-height: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--band);
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    padding: 7px 12px;
    border-bottom: 1px solid var(--line-strong);
    white-space: nowrap;
  }
  td {
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    vertical-align: top;
  }
  tbody tr:hover {
    background: var(--hover);
  }
  tr.unlinked td {
    color: var(--muted);
  }
  .num {
    text-align: right;
    width: 56px;
  }
  .nowrap {
    white-space: nowrap;
  }
  .flag {
    display: inline-block;
    width: 18px;
    text-align: center;
    font-size: 12px;
    font-weight: 600;
    color: var(--line-strong);
    cursor: help;
  }
  .flag.on {
    color: var(--text);
  }
  /* Eine Verknuepfung: die Adresse (Klick oeffnet sie) und, beim Bearbeiten, ihre Aktionen. */
  .chip {
    display: inline-flex;
    align-items: stretch;
    margin: 0 4px 2px 0;
    border-radius: 4px;
    border: 1px solid var(--line-strong);
    color: var(--text);
  }
  .chip:hover {
    border-color: var(--accent);
  }
  .chip.sending {
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent-text);
  }
  .ga {
    padding: 0 7px;
    border: 0;
    background: none;
    color: inherit;
  }
  .ga-name {
    font-family: "Segoe UI", Inter, system-ui, sans-serif;
    margin-left: 7px;
    color: var(--muted);
  }
  .chip.sending .ga-name {
    color: inherit;
    opacity: 0.85;
  }
  /* Vergleich mit dem Geraet */
  .state {
    align-self: center;
    margin-left: 4px;
    padding: 0 5px;
    border-radius: 3px;
    font-size: 11px;
    font-weight: 650;
    background: var(--changed-soft);
    color: var(--changed);
    white-space: nowrap;
  }
  .chip.new {
    border-color: var(--changed);
  }
  .chip.gone {
    border-style: dashed;
    color: var(--muted);
  }
  .chip.gone .ga {
    text-decoration: line-through;
  }
  .chip.gone .state {
    background: none;
    color: var(--muted);
  }
  tr.removed td {
    color: var(--muted);
  }
  .act {
    padding: 0 5px;
    border: 0;
    border-left: 1px solid var(--line);
    background: none;
    color: inherit;
    opacity: 0.45;
    line-height: 1;
  }
  .act:hover,
  .act:focus-visible {
    opacity: 1;
    background: var(--hover);
  }
  .add {
    padding: 0 8px;
    border: 1px dashed var(--line-strong);
    border-radius: 4px;
    background: none;
    color: var(--muted);
  }
  .add:hover,
  .add:focus-visible {
    border-style: solid;
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .none {
    padding: 40px;
    text-align: center;
  }
</style>
