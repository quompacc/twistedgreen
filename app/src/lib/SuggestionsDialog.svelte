<script lang="ts">
  // Alle Vorschlaege eines Geraets auf einmal uebernehmen: je Objekt die Adressen, deren
  // Beschreibung eine seiner heutigen Adressen nennt. Zum Abhaken; Vorschlaege mit anderem
  // Datenpunkttyp sind anfangs nicht angehakt.
  import type { ObjectRow } from "./types";
  import { sizeText } from "./pages";

  interface Props {
    objects: ObjectRow[];
    /** Warum das Uebernehmen abgelehnt wurde. */
    error: string | null;
    busy: boolean;
    onapply: (links: { object: number; address: string }[]) => void;
    onclose: () => void;
  }
  let { objects, error, busy, onapply, onclose }: Props = $props();

  /** Passt der Typ des Vorschlags zum Objekt? `null`: Einer von beiden hat keinen Typ. */
  function fits(o: ObjectRow, datapoint: string | null): boolean | null {
    if (!datapoint || o.datapointTypes.length === 0) return null;
    return o.datapointTypes.some((d) => d.split(".")[0] === datapoint.split(".")[0]);
  }

  const rows = $derived(
    objects.flatMap((o) => o.suggestions.map((s) => ({ key: `${o.number}:${s.address}`, object: o, suggestion: s, fits: fits(o, s.datapoint) }))),
  );
  // Anfangs angehakt: alles ausser anderem Typ.
  let chosen = $state<Record<string, boolean>>({});
  $effect.pre(() => {
    for (const r of rows) if (!(r.key in chosen)) chosen[r.key] = r.fits !== false;
  });
  const selected = $derived(rows.filter((r) => chosen[r.key]));
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-label="Vorschläge übernehmen">
  <h2>Vorschläge übernehmen</h2>
  <p class="muted">
    Je Objekt die Gruppenadressen, deren Beschreibung eine seiner heutigen Adressen nennt. Sie kommen als hörende Adressen dazu; die
    bisherigen Verknüpfungen bleiben, wie sie sind. Geschrieben wird ins Projekt, nicht ins Gerät.
  </p>

  <div class="scroll">
    <table>
      <thead>
        <tr>
          <th><span class="sr">Übernehmen</span></th>
          <th class="num">Nr.</th>
          <th>Objekt</th>
          <th>Heute</th>
          <th>Vorschlag</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each rows as r (r.key)}
          <tr class:off={!chosen[r.key]}>
            <td>
              <input type="checkbox" aria-label="Objekt {r.object.number} mit {r.suggestion.address} verknüpfen" bind:checked={chosen[r.key]} />
            </td>
            <td class="num mono">{r.object.number}</td>
            <td>
              {r.object.name}{r.object.function ? ` – ${r.object.function}` : ""}
              <span class="muted small">{sizeText(r.object.sizeBits)}</span>
            </td>
            <td class="mono">{r.suggestion.because.join(", ")}</td>
            <td><span class="mono target">{r.suggestion.address}</span> {r.suggestion.name}</td>
            <td class="small">
              {#if r.fits === false}<span class="warn">anderer Typ</span>{/if}
              {#if r.suggestion.datapoint}<span class="mono muted">{r.suggestion.datapoint}</span>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  {#if error}<div class="error" role="alert">{error}</div>{/if}

  <div class="actions">
    <button class="btn" onclick={onclose}>Abbrechen</button>
    <button
      class="btn primary"
      disabled={busy || selected.length === 0}
      onclick={() => onapply(selected.map((r) => ({ object: r.object.number, address: r.suggestion.address })))}
    >
      {selected.length === 1 ? "1 Verknüpfung übernehmen" : `${selected.length} Verknüpfungen übernehmen`}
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
    top: 8vh;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    width: min(980px, calc(100vw - 48px));
    max-height: 84vh;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.3);
    padding: 20px 24px;
  }
  h2 {
    margin: 0 0 6px;
    font-size: 18px;
  }
  p {
    margin: 0 0 12px;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12.5px;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--band);
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    padding: 6px 10px;
    border-bottom: 1px solid var(--line-strong);
    white-space: nowrap;
  }
  td {
    padding: 5px 10px;
    border-bottom: 1px solid var(--line);
    vertical-align: top;
  }
  tr.off td {
    color: var(--muted);
  }
  .num {
    text-align: right;
  }
  .target {
    color: var(--accent-text);
    font-weight: 650;
    margin-right: 6px;
  }
  tr.off .target {
    color: var(--muted);
  }
  .warn {
    color: var(--changed);
    margin-right: 8px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  input[type="checkbox"] {
    width: 16px;
    height: 16px;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .error {
    margin-top: 12px;
    padding: 8px 12px;
    border-radius: 6px;
    background: var(--warn-bg);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 14px;
  }
</style>
