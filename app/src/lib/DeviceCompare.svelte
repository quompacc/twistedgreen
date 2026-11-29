<script lang="ts">
  // Abgleich eines Geraets: Was das Projekt verlangt, verglichen mit dem zuletzt eingelesenen
  // Speicher des Geraets. Die Liste ist genau das, was eine Programmierung schreiben wuerde.
  import Icon from "./Icon.svelte";
  import type { CompareView } from "./types";
  import { resizableColumns } from "./resize";

  interface Props {
    compare: CompareView | null;
    /** Warum sich kein Abgleich bilden laesst. */
    error: string | null;
    /** Adresse der Schnittstelle zum Bus; ohne sie laesst sich nichts einlesen. */
    gateway: string | null;
    /** Das Geraet wird gerade vom Bus gelesen. */
    reading: boolean;
    /** Was das letzte Einlesen ergeben hat (oder warum es nicht ging). */
    readResult: { ok: boolean; text: string } | null;
    onread: () => void;
    /** Programmieren ist in dieser Sitzung freigegeben. */
    mayProgram: boolean;
    /** Das Geraet wird gerade programmiert. */
    programming: boolean;
    onprogram: () => void;
  }
  let { compare, error, gateway, reading, readResult, onread, mayProgram, programming, onprogram }: Props = $props();

  const busy = $derived(reading || programming);

  const total = $derived(compare ? compare.segments.reduce((sum, s) => sum + s.size, 0) : 0);
  const bytes = (n: number) => `${n.toLocaleString("de-DE")} Byte`;
  const areas = (n: number) => (n === 1 ? "einem Bereich" : `${n} Bereichen`);
</script>

<div class="wrap">
  <div class="bus">
    <button class="btn" disabled={!gateway || busy} onclick={onread}>
      {reading ? "Gerät wird gelesen …" : "Gerät jetzt einlesen"}
    </button>
    <button
      class="btn"
      disabled={!gateway || busy || !mayProgram || !compare}
      title={mayProgram ? "Zeigt zuerst, was geschrieben würde" : "Programmieren ist nicht freigeschaltet: Menü Projekt › Programmieren freischalten …"}
      onclick={onprogram}
    >
      {programming ? "Gerät wird programmiert …" : "Programmieren …"}
    </button>
    <span class="muted">
      {#if programming}
        Das Gerät wird gelesen, geladen, neu gestartet und zur Kontrolle wieder gelesen. Bitte die Verbindung nicht unterbrechen.
      {:else if reading}
        Der Speicher wird über {gateway} gelesen. Das dauert je nach Gerät etwa eine halbe bis eine Minute.
      {:else if readResult}
        <span class:bad={!readResult.ok} role={readResult.ok ? "status" : "alert"}>{readResult.text}</span>
      {:else if gateway}
        Einlesen liest den Speicher des Geräts über {gateway} und vergleicht ihn mit dem Projekt; am Gerät ändert das nichts.
        {#if !mayProgram}Programmieren ist in dieser Sitzung nicht freigegeben.{/if}
      {:else}
        Zum Einlesen fehlt die Adresse der Schnittstelle zum Bus (Datenquellen).
      {/if}
    </span>
  </div>
  {#if error}
    <div class="state">
      <h2>Kein Abgleich möglich</h2>
      <p>{error}</p>
    </div>
  {:else if !compare}
    <div class="state"><p>Wird berechnet …</p></div>
  {:else}
    <div class="summary" class:differs={compare.changes.length > 0} class:equal={compare.source !== null && compare.changes.length === 0}>
      {#if compare.source === null}
        <h2>Noch nicht eingelesen</h2>
        <p>
          Von diesem Gerät liegt kein eingelesener Speicher vor, deshalb gibt es nichts zu vergleichen. Sein Speicherabbild laut
          Projekt umfasst {bytes(total)} in {areas(compare.segments.length)}.
        </p>
      {:else if compare.changes.length === 0}
        <h2><Icon name="check" size={18} /> Projekt und Gerät stimmen überein</h2>
        <p>Verglichen: {bytes(total)} in {areas(compare.segments.length)} mit dem eingelesenen Stand <span class="mono">{compare.source}</span>.</p>
      {:else}
        <h2>{bytes(compare.changedBytes)} in {areas(compare.changes.length)} {compare.changedBytes === 1 ? "weicht" : "weichen"} vom Gerät ab</h2>
        <p>
          Das ist, was eine Programmierung schreiben würde. Verglichen mit dem eingelesenen Stand
          <span class="mono">{compare.source}</span> ({bytes(total)}).
        </p>
      {/if}
      {#each compare.notes as note}
        <p class="note">{note}</p>
      {/each}
    </div>

    {#if compare.changes.length > 0}
      <div class="scroll">
        <table use:resizableColumns={"abgleich"}>
          <thead>
            <tr>
              <th>Adresse</th>
              <th>Im Gerät</th>
              <th>Laut Projekt</th>
              <th>Was dort liegt</th>
            </tr>
          </thead>
          <tbody>
            {#each compare.changes as c (c.address)}
              <tr>
                <td class="mono nowrap">{c.address}</td>
                <td class="mono bytes old">{c.old}</td>
                <td class="mono bytes new">{c.new}</td>
                <td>
                  {#each c.what as w}
                    <div>{w}</div>
                  {:else}
                    <div class="muted">Inhalt ohne Zuordnung</div>
                  {/each}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .bus {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 24px;
    border-bottom: 1px solid var(--line);
  }
  .bus .btn {
    flex: none;
  }
  .bad {
    color: var(--changed);
  }
  .state,
  .summary {
    padding: 16px 24px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 6px;
    font-size: 16px;
    font-weight: 650;
  }
  .summary.equal h2 {
    color: var(--ok);
  }
  .summary.differs h2 {
    color: var(--changed);
  }
  p {
    margin: 0;
    max-width: 900px;
    color: var(--muted);
  }
  .note {
    margin-top: 8px;
    color: var(--warn-text);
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
  .nowrap {
    white-space: nowrap;
  }
  .bytes {
    max-width: 420px;
    overflow-wrap: anywhere;
    font-size: 12.5px;
  }
  .old {
    color: var(--muted);
  }
  .new {
    color: var(--changed);
    font-weight: 600;
  }
  .muted {
    color: var(--muted);
  }
</style>
