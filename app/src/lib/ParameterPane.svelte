<script lang="ts">
  // Parameter eines Geraets: links die Seiten, rechts die Parameter der gewaehlten Seite als
  // Tabelle mit Bezeichnung, Feld, Einheit und Standardwert. Mit `onchange` sind die Felder
  // Eingaben; ohne (Produkt aus dem Katalog) zeigen sie nur an.
  import Splitter from "./Splitter.svelte";
  import type { ParamView, ViewNode } from "./types";
  import { buildPages } from "./pages";
  import { recall, remember, startDrag } from "./resize";

  interface Props {
    nodes: ViewNode[];
    initialPage?: number;
    onlyChanged: boolean;
    /** Setzt einen Parameter (Wert in Katalogschreibweise). Liefert, ob das gelungen ist. */
    onchange?: (refId: string, value: string) => Promise<boolean>;
  }
  let { nodes, initialPage = 0, onlyChanged, onchange }: Props = $props();

  let selectedKey = $state<string | null>(null);

  // Verstellbare Breiten: Seitenliste sowie die Spalten "Parameter" und "Wert".
  // `null` heisst: Breite richtet sich nach dem Inhalt.
  let pagesWidth = $state<number | null>(recall("seiten.breite", null));
  let columns = $state<{ label: number | null; control: number | null }>(recall("spalten.parameter", { label: null, control: null }));
  let pagesEl = $state<HTMLElement | null>(null);
  let pagesBase = 0;

  function grip(e: PointerEvent, which: "label" | "control") {
    const cell = (e.currentTarget as HTMLElement).parentElement!;
    const base = cell.getBoundingClientRect().width;
    startDrag(
      e,
      "x",
      (delta) => (columns = { ...columns, [which]: Math.max(110, Math.round(base + delta)) }),
      () => remember("spalten.parameter", columns),
    );
  }

  function resetColumn(which: "label" | "control") {
    columns = { ...columns, [which]: null };
    remember("spalten.parameter", columns);
  }

  const pages = $derived(buildPages(nodes));
  const shownPages = $derived(
    onlyChanged ? pages.filter((p) => p.changedCount > 0 || (p.heading && hasChangedBelow(p))) : pages,
  );
  const selectable = $derived(shownPages.filter((p) => !p.heading));
  const current = $derived(
    selectable.find((p) => p.key === selectedKey) ??
      selectable[Math.min(initialPage, Math.max(0, selectable.length - 1))] ??
      null,
  );

  /** Ueberschriften bleiben stehen, solange darunter eine Seite mit Aenderungen folgt. */
  function hasChangedBelow(heading: { key: string; depth: number }): boolean {
    const start = pages.findIndex((p) => p.key === heading.key);
    for (let i = start + 1; i < pages.length && pages[i].depth > heading.depth; i++) {
      if (pages[i].changedCount > 0) return true;
    }
    return false;
  }

  function visible(list: ViewNode[]): ViewNode[] {
    if (!onlyChanged) return list;
    return list.filter(
      (n) => (n.kind === "param" && n.changed) || (n.kind === "block" && visible(n.children).length > 0),
    );
  }

  /** Zwei kurze Moeglichkeiten zeigt die Oberflaeche als Umschalter statt als Liste. */
  function isSwitch(p: ParamView): boolean {
    return p.control === "choice" && p.options.length === 2 && p.options.every((o) => o.length > 0) && p.options[0].length + p.options[1].length <= 26;
  }

  /** Warum das Feld gesperrt ist; `null`, wenn es sich aendern laesst. */
  function locked(p: ParamView): string | null {
    if (!onchange) return "";
    return p.lock;
  }

  function set(p: ParamView, value: string) {
    if (value !== p.raw) void onchange?.(p.id, value);
  }

  /** Eingabe in ein Zahlen- oder Textfeld: bei Ablehnung zeigt das Feld wieder den geltenden Wert. */
  async function commit(p: ParamView, input: HTMLInputElement) {
    const value = p.control === "number" ? input.value.trim().replace(",", ".") : input.value;
    if (value === p.raw) {
      input.value = p.raw;
      return;
    }
    const ok = (await onchange?.(p.id, value)) ?? false;
    if (!ok) input.value = p.raw;
  }

  function key(e: KeyboardEvent, p: ParamView) {
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === "Enter") input.blur();
    else if (e.key === "Escape") {
      input.value = p.raw;
      input.blur();
    }
  }

  function range(p: ParamView): string {
    if (p.control === "number" && p.min !== null && p.max !== null) return `${p.min} bis ${p.max}${p.suffix ? ` ${p.suffix}` : ""}`;
    if (p.control === "text" && p.maxLength !== null) return `höchstens ${p.maxLength} Zeichen`;
    return "";
  }

  function standard(p: ParamView): string {
    if (p.control === "checkbox") return p.default === "1" ? "aktiv" : "nicht aktiv";
    if (p.default === "") return "leer";
    return p.suffix && p.control !== "choice" ? `${p.default} ${p.suffix}` : p.default;
  }
</script>

{#snippet rows(list: ViewNode[])}
  {#each visible(list) as n}
    {#if n.kind === "param" && n.control === "none"}
      <!-- Hinweistext des Katalogs ohne Wert; ohne Text bleibt nur der Abstand. -->
      {#if n.label}<div class="remark">{n.label}</div>{:else}<div class="rule"></div>{/if}
    {:else if n.kind === "param"}
      <div class="row" class:changed={n.changed}>
        <div class="mark"></div>
        <div class="label" title={n.id}>{n.label || "(ohne Bezeichnung)"}</div>
        <div class="control">
          {#if locked(n) !== null}
            <!-- Nur Anzeige: Katalogprodukt oder gesperrter Wert. -->
            {#if n.control === "checkbox"}
              <div class="check" class:on={n.value === "1"} role="checkbox" aria-checked={n.value === "1"} aria-disabled="true" title={locked(n)}>
                <span class="box" aria-hidden="true">{n.value === "1" ? "✓" : ""}</span>
                <span>{n.value === "1" ? "aktiv" : "nicht aktiv"}</span>
              </div>
            {:else if isSwitch(n)}
              <div class="switch" role="radiogroup" aria-disabled="true" title={locked(n)}>
                {#each n.options as option, i}
                  <span class="option" class:on={n.selected === i} role="radio" aria-checked={n.selected === i}>{option}</span>
                {/each}
              </div>
            {:else}
              <div class="field" class:choice={n.control === "choice"} class:locked={onchange !== undefined} title={locked(n)}>
                <span class="text">{n.value === "" ? " " : n.value}</span>
                {#if n.control === "choice"}<span class="chevron" aria-hidden="true">⌄</span>{/if}
              </div>
            {/if}
          {:else if n.control === "checkbox"}
            <label class="check" class:on={n.raw === "1"}>
              <input type="checkbox" aria-label={n.label} checked={n.raw === "1"} onchange={(e) => set(n, e.currentTarget.checked ? "1" : "0")} />
              <span>{n.raw === "1" ? "aktiv" : "nicht aktiv"}</span>
            </label>
          {:else if isSwitch(n)}
            <div class="switch" role="radiogroup" aria-label={n.label}>
              {#each n.options as option, i}
                <button class="option" class:on={n.selected === i} role="radio" aria-checked={n.selected === i} onclick={() => set(n, n.optionValues[i])}>{option}</button>
              {/each}
            </div>
          {:else if n.control === "choice"}
            <select class="input" aria-label={n.label} value={n.selected === null ? "" : n.optionValues[n.selected]} onchange={(e) => set(n, e.currentTarget.value)}>
              {#if n.selected === null}<option value="" disabled>{n.value}</option>{/if}
              {#each n.options as option, i}
                <option value={n.optionValues[i]}>{option}</option>
              {/each}
            </select>
          {:else if n.control === "number" || n.control === "text"}
            <input
              class="input"
              class:number={n.control === "number"}
              type="text"
              inputmode={n.control === "number" ? "decimal" : "text"}
              spellcheck="false"
              autocomplete="off"
              aria-label={n.label}
              title={range(n)}
              maxlength={n.control === "text" ? n.maxLength : undefined}
              value={n.raw}
              onchange={(e) => commit(n, e.currentTarget)}
              onkeydown={(e) => key(e, n)}
            />
          {:else}
            <div class="field locked" title="Für diese Art von Wert gibt es noch kein Eingabefeld.">
              <span class="text">{n.value === "" ? " " : n.value}</span>
            </div>
          {/if}
        </div>
        <div class="unit">{n.control === "choice" || n.control === "checkbox" ? "" : (n.suffix ?? "")}</div>
        <div class="extra">
          {#if n.changed}
            <span class="standard">Standard: {standard(n)}</span>
            {#if locked(n) === null}
              <button class="reset" title="Auf den Standardwert zurücksetzen" aria-label="{n.label}: auf Standard zurücksetzen" onclick={() => set(n, n.defaultRaw)}>↺</button>
            {/if}
          {/if}
          {#if onchange && n.lock}
            <span class="tag" title={n.lock}>gesperrt</span>
          {/if}
          {#if n.projectOnly}
            <span class="tag" title="Dieser Wert steht nur im Projekt und nicht im Gerät. Bei eingelesenen Geräten ist er aus dem Speicherinhalt erschlossen.">nur im Projekt</span>
          {/if}
        </div>
      </div>
    {:else if n.kind === "separator"}
      {#if n.text.trim()}
        {#if n.uiHint === "Headline" || (!n.uiHint && n.text.trim().length <= 48)}
          <div class="band">{n.text.trim().replace(/:$/, "")}</div>
        {:else}
          <div class="remark">{n.text}</div>
        {/if}
      {:else}
        <div class="rule"></div>
      {/if}
    {:else if n.kind === "block"}
      {#if n.title.trim()}<div class="band">{n.title.trim()}</div>{/if}
      {@render rows(n.children)}
    {/if}
  {/each}
{/snippet}

<div class="pane" style:grid-template-columns="{pagesWidth ? `${pagesWidth}px` : 'fit-content(380px)'} 7px minmax(0, 1fr)">
  <nav class="pages" aria-label="Parameterseiten" bind:this={pagesEl}>
    {#each shownPages as p (p.key)}
      {#if p.heading}
        <div class="heading" style:padding-left="{14 + p.depth * 14}px">{p.title}</div>
      {:else}
        <button class="page" class:active={current?.key === p.key} style:padding-left="{14 + p.depth * 14}px" onclick={() => (selectedKey = p.key)}>
          <span class="page-title">{p.title}</span>
          {#if p.changedCount > 0}<span class="count" title="vom Standard abweichend">{p.changedCount}</span>{/if}
        </button>
      {/if}
    {/each}
    {#if shownPages.length === 0}
      <div class="none">Kein Parameter weicht vom Standard ab.</div>
    {/if}
  </nav>

  <Splitter
    axis="x"
    label="Breite der Seitenliste"
    onstart={() => (pagesBase = pagesEl?.getBoundingClientRect().width ?? 240)}
    onmove={(delta) => (pagesWidth = Math.min(700, Math.max(140, Math.round(pagesBase + delta))))}
    onend={() => remember("seiten.breite", pagesWidth)}
    onreset={() => {
      pagesWidth = null;
      remember("seiten.breite", null);
    }}
  />

  <section class="content">
    {#if current}
      <h2>{current.title}</h2>
      <div
        class="table"
        style:--c-label={columns.label ? `${columns.label}px` : "fit-content(560px)"}
        style:--c-control={columns.control ? `${columns.control}px` : "fit-content(620px)"}
        style:--control-min={columns.control ? "0px" : "280px"}
      >
        <div class="thead" role="row">
          <div></div>
          <div class="th" role="columnheader">
            Parameter
            <span class="col-grip" role="separator" aria-label="Breite der Spalte Parameter" title="Ziehen, um die Spaltenbreite zu ändern. Doppelklick: selbsttätig." onpointerdown={(e) => grip(e, "label")} ondblclick={() => resetColumn("label")}></span>
          </div>
          <div class="th" role="columnheader">
            Wert
            <span class="col-grip" role="separator" aria-label="Breite der Spalte Wert" title="Ziehen, um die Spaltenbreite zu ändern. Doppelklick: selbsttätig." onpointerdown={(e) => grip(e, "control")} ondblclick={() => resetColumn("control")}></span>
          </div>
          <div class="th"></div>
          <div class="th" role="columnheader">Standard</div>
        </div>
        {@render rows(current.items)}
      </div>
    {:else}
      <div class="none">Keine Seite ausgewählt.</div>
    {/if}
  </section>
</div>

<style>
  /* Spalten: Seitenliste (nach laengstem Titel oder gezogen), Trenner, Inhalt. */
  .pane {
    display: grid;
    height: 100%;
    min-height: 0;
  }
  .pages {
    min-width: 140px;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 0 16px;
  }
  .heading {
    padding: 10px 14px 3px;
    font-size: 12px;
    font-weight: 650;
    color: var(--muted);
  }
  .page {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    border: 0;
    border-left: 3px solid transparent;
    background: none;
    text-align: left;
    padding: 6px 12px;
  }
  .page:hover {
    background: var(--hover);
  }
  .page.active {
    background: var(--accent-soft);
    border-left-color: var(--accent);
    color: var(--accent-text);
    font-weight: 650;
  }
  .page-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 11px;
    font-weight: 650;
    min-width: 20px;
    text-align: center;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--changed-soft);
    color: var(--changed);
  }
  .content {
    min-height: 0;
    min-width: 0;
    overflow: auto;
    padding: 16px 24px 40px 18px;
  }
  h2 {
    margin: 0 0 12px;
    font-size: 19px;
    font-weight: 650;
  }
  /* Alle Zeilen teilen sich dieselben Spalten. Bezeichnung und Feld werden so breit wie ihr
     laengster Inhalt (in Grenzen), damit nichts umbricht, solange Platz da ist. */
  .table {
    display: grid;
    grid-template-columns: 4px var(--c-label) var(--c-control) max-content minmax(max-content, 1fr);
    column-gap: 14px;
  }
  .row {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    align-items: center;
    min-height: 40px;
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  .row:hover {
    background: var(--hover);
  }
  .mark {
    align-self: stretch;
    border-radius: 2px;
    margin: 3px 0;
  }
  .row.changed .mark {
    background: var(--changed);
  }
  .label {
    padding-left: 4px;
    padding-right: 12px;
  }
  .control {
    min-width: var(--control-min);
  }
  .thead {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    position: sticky;
    top: -16px;
    z-index: 1;
    background: var(--band);
    border-bottom: 1px solid var(--line-strong);
    font-size: 12px;
    font-weight: 650;
    color: var(--muted);
  }
  .th {
    position: relative;
    padding: 6px 4px;
    white-space: nowrap;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 3px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
    background: var(--field);
  }
  .field .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  .field.locked {
    background: var(--band);
    color: var(--muted);
  }
  .input {
    width: 100%;
    min-height: 30px;
    padding: 3px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  .input:hover {
    border-color: var(--muted);
  }
  .input:focus-visible,
  .option:focus-visible,
  .reset:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  select.input {
    padding-right: 4px;
  }
  .chevron {
    color: var(--muted);
    font-size: 15px;
    line-height: 1;
    margin-top: -4px;
  }
  .switch {
    display: inline-flex;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
    background: var(--band);
  }
  .option {
    border: 0;
    background: none;
    font: inherit;
    flex: 1 0 auto;
    min-width: 64px;
    padding: 4px 12px;
    text-align: center;
    color: var(--muted);
    white-space: nowrap;
  }
  button.option {
    cursor: pointer;
  }
  button.option:hover:not(.on) {
    color: var(--text);
  }
  .option.on {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: 650;
    box-shadow: inset 0 0 0 1px var(--accent);
    border-radius: 3px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
    color: var(--muted);
  }
  .check.on {
    color: var(--text);
  }
  label.check {
    cursor: pointer;
  }
  .check input {
    width: 18px;
    height: 18px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .box {
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 1px solid var(--line-strong);
    border-radius: 3px;
    background: var(--field);
    font-size: 12px;
    font-weight: 700;
  }
  .check.on .box {
    background: var(--accent);
    border-color: var(--accent);
    color: #fff;
  }
  .unit {
    color: var(--muted);
    min-width: 28px;
  }
  .extra {
    display: flex;
    white-space: nowrap;
    gap: 4px 10px;
    align-items: center;
    font-size: 12.5px;
    color: var(--muted);
  }
  .reset {
    border: 1px solid transparent;
    border-radius: 4px;
    background: none;
    color: var(--muted);
    font-size: 15px;
    line-height: 1;
    padding: 2px 5px;
    cursor: pointer;
  }
  .reset:hover {
    border-color: var(--line-strong);
    color: var(--text);
  }
  .tag {
    border: 1px dashed var(--line-strong);
    border-radius: 3px;
    padding: 0 6px;
    cursor: help;
    white-space: nowrap;
  }
  .band,
  .remark,
  .rule {
    grid-column: 1 / -1;
  }
  .band {
    margin-top: 14px;
    padding: 6px 10px;
    background: var(--band);
    border-bottom: 1px solid var(--line);
    font-weight: 650;
  }
  .band:first-child {
    margin-top: 0;
  }
  .remark {
    padding: 8px 10px;
    color: var(--muted);
    font-size: 13px;
    border-bottom: 1px solid var(--line);
  }
  .rule {
    height: 10px;
  }
  .none {
    padding: 16px;
    color: var(--muted);
  }
</style>
