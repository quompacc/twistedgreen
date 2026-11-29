<script lang="ts">
  // Seitenleiste: Topologie, Gruppenadressen und Katalog als uebereinander liegende Bereiche,
  // jeder mit eigenem Rollbalken, einklappbar und in der Hoehe ziehbar. Dazu die Suche.
  import Icon from "./Icon.svelte";
  import Splitter from "./Splitter.svelte";
  import { recall, remember } from "./resize";
  import { buildTree, search, targetKey, type Rename, type Target, type TreeNode } from "./tree";
  import type { CatalogView, ProjectOverview } from "./types";

  interface Props {
    project: ProjectOverview | null;
    catalog: CatalogView | null;
    catalogLoading: boolean;
    selected: string | null;
    onselect: (target: Target) => void;
    /** Der Katalog wird erst gelesen, wenn ihn jemand aufklappt oder danach sucht. */
    oncatalog: () => void;
    onrename: (what: Rename, name: string) => void;
  }
  let { project, catalog, catalogLoading, selected, onselect, oncatalog, onrename }: Props = $props();

  // Umbenennen an Ort und Stelle: Doppelklick oder F2 auf einem Knoten.
  let editingKey = $state<string | null>(null);
  let draft = $state("");

  function startRename(node: TreeNode) {
    if (!node.rename) return;
    draft = node.name ?? "";
    editingKey = node.key;
  }

  function commitRename(node: TreeNode) {
    if (editingKey !== node.key) return;
    editingKey = null;
    const next = draft.trim();
    if (node.rename && next !== (node.name ?? "")) onrename(node.rename, next);
  }

  function focusInput(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  const DEFAULT_WEIGHTS: Record<string, number> = { topologie: 3, gebaeude: 2, gruppenadressen: 3, katalog: 2 };
  const MIN_SECTION = 72;

  let query = $state("");
  let open = $state<Record<string, boolean>>({});
  let closed = $state<Record<string, boolean>>(recall("bereiche.zu", { katalog: true, gebaeude: true }));
  let weights = $state<Record<string, number>>(recall("bereiche.hoehen", DEFAULT_WEIGHTS));
  let sectionsEl = $state<HTMLElement | null>(null);
  let dragBase: Record<string, number> = {};

  const sections = $derived(buildTree(project, catalog, catalogLoading));
  const hits = $derived(search(query, project, catalog));

  /** Bereiche und Linien sind von Anfang an aufgeklappt, alles andere zu. */
  function isOpen(key: string): boolean {
    return open[key] ?? (key.startsWith("top/") || key.startsWith("geb/"));
  }

  function toggle(node: TreeNode) {
    open = { ...open, [node.key]: !isOpen(node.key) };
  }

  function toggleSection(key: string) {
    closed = { ...closed, [key]: !closed[key] };
    remember("bereiche.zu", closed);
    if (!closed[key] && key === "katalog") oncatalog();
  }

  /** Der naechste aufgeklappte Bereich unterhalb von `index`, falls es einen gibt. */
  function nextOpen(index: number): string | null {
    for (let i = index + 1; i < sections.length; i++) if (!closed[sections[i].key]) return sections[i].key;
    return null;
  }

  /** Haelt die aktuellen Hoehen fest, damit das Ziehen in Pixeln rechnet. */
  function startSections() {
    dragBase = {};
    for (const el of sectionsEl?.querySelectorAll<HTMLElement>("[data-section]") ?? []) {
      dragBase[el.dataset.section!] = el.getBoundingClientRect().height;
    }
    weights = { ...weights, ...dragBase };
  }

  function dragSections(upper: string, lower: string, delta: number) {
    const total = dragBase[upper] + dragBase[lower];
    const a = Math.min(total - MIN_SECTION, Math.max(MIN_SECTION, dragBase[upper] + delta));
    weights = { ...weights, [upper]: a, [lower]: total - a };
  }

  function onsearch() {
    if (query.trim().length >= 2) oncatalog();
  }

  $effect(() => {
    // Ist der Katalog-Bereich aufgeklappt gemerkt, wird der Katalog gleich gelesen.
    if (!closed.katalog) oncatalog();
  });
</script>

{#snippet row(node: TreeNode, depth: number)}
  {#if editingKey === node.key}
    <div class="node editing" style:padding-left="{6 + depth * 12}px">
      <span class="twist"></span>
      <span class="glyph"><Icon name={node.icon} /></span>
      <input
        class="rename"
        aria-label="Neuer Name"
        bind:value={draft}
        use:focusInput
        onkeydown={(e) => {
          if (e.key === "Enter") commitRename(node);
          else if (e.key === "Escape") editingKey = null;
        }}
        onblur={() => commitRename(node)}
      />
    </div>
  {:else if node.children}
    <button
      class="node"
      style:padding-left="{6 + depth * 12}px"
      onclick={() => toggle(node)}
      ondblclick={() => startRename(node)}
      onkeydown={(e) => e.key === "F2" && startRename(node)}
      aria-expanded={isOpen(node.key)}
      title={node.rename ? "Doppelklick oder F2: umbenennen" : undefined}
    >
      <span class="twist"><Icon name={isOpen(node.key) ? "down" : "right"} size={13} /></span>
      <span class="glyph"><Icon name={node.icon} /></span>
      <span class="text">{node.label}</span>
      {#if node.hint}<span class="hint">{node.hint}</span>{/if}
    </button>
    {#if isOpen(node.key)}
      {#each node.children as child (child.key)}
        {@render row(child, depth + 1)}
      {/each}
    {/if}
  {:else}
    <button
      class="node leaf"
      class:active={!!node.target && selected === targetKey(node.target)}
      class:plain={!node.target}
      class:faint={node.faint}
      style:padding-left="{6 + depth * 12}px"
      disabled={!node.target}
      onclick={() => node.target && onselect(node.target)}
      ondblclick={() => startRename(node)}
      onkeydown={(e) => e.key === "F2" && startRename(node)}
      title={node.rename ? `${node.label}\nDoppelklick oder F2: umbenennen` : node.label}
    >
      <span class="twist"></span>
      <span class="glyph"><Icon name={node.icon} /></span>
      <span class="text">{node.label}</span>
      {#if node.mark}<span class="mark" role="img" aria-label={node.mark} title={node.mark}></span>{/if}
      {#if node.hint}<span class="hint">{node.hint}</span>{/if}
    </button>
  {/if}
{/snippet}

<aside class="panel">
  <div class="head" title={project?.path ?? ""}>{project ? project.name : "Kein Projekt"}{project?.dirty ? " *" : ""}</div>
  <label class="search">
    <Icon name="search" size={15} />
    <input type="search" placeholder="Gerät, Adresse, Name oder Produkt suchen …" bind:value={query} oninput={onsearch} />
  </label>

  {#if query.trim()}
    <div class="results">
      {#each hits as hit (hit.key)}
        {@render row(hit, 0)}
      {/each}
      {#if hits.length === 0}
        <p class="note">{catalogLoading ? "Katalog wird gelesen …" : "Nichts gefunden."}</p>
      {:else if hits.length >= 200}
        <p class="note">Es werden die ersten Treffer gezeigt.</p>
      {/if}
    </div>
  {:else}
    <div class="sections" bind:this={sectionsEl}>
      {#each sections as section, i (section.key)}
        {@const isClosed = !!closed[section.key]}
        <section
          class="section"
          class:closed={isClosed}
          data-section={isClosed ? undefined : section.key}
          style:flex={isClosed ? "0 0 auto" : `${weights[section.key] ?? 2} 1 0px`}
        >
          <button class="section-head" onclick={() => toggleSection(section.key)} aria-expanded={!isClosed}>
            <span class="twist"><Icon name={isClosed ? "right" : "down"} size={13} /></span>
            <span class="glyph"><Icon name={section.icon} /></span>
            <span class="text">{section.label}</span>
            {#if section.hint}<span class="hint">{section.hint}</span>{/if}
          </button>
          {#if !isClosed}
            <div class="section-body">
              {#each section.children ?? [] as child (child.key)}
                {@render row(child, 0)}
              {/each}
            </div>
          {/if}
        </section>
        {#if !isClosed && nextOpen(i)}
          {@const lower = nextOpen(i)!}
          <Splitter
            axis="y"
            label="Höhe von {section.label}"
            onstart={startSections}
            onmove={(delta) => dragSections(section.key, lower, delta)}
            onend={() => remember("bereiche.hoehen", weights)}
            onreset={() => {
              weights = { ...DEFAULT_WEIGHTS };
              remember("bereiche.hoehen", null);
            }}
          />
        {/if}
      {/each}
    </div>
  {/if}
</aside>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--panel);
  }
  .head {
    padding: 10px 14px 8px;
    font-weight: 650;
    font-size: 15px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 12px 8px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: 5px;
    background: var(--field);
    color: var(--muted);
  }
  .search:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
    padding: 6px 0;
    color: var(--text);
  }
  .results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 2px 6px 12px;
  }
  .sections {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--line);
  }
  .section {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .section.closed {
    border-bottom: 1px solid var(--line);
  }
  .section.closed:last-child {
    border-bottom: 0;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    border: 0;
    background: var(--panel-2);
    padding: 6px 12px 6px 8px;
    text-align: left;
    font-weight: 650;
    flex: none;
  }
  .section-head:hover {
    background: var(--hover);
  }
  .section-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 3px 6px 8px;
  }
  .node {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    border: 0;
    border-radius: 4px;
    background: none;
    text-align: left;
    padding: 4px 8px;
    color: var(--text);
  }
  .node:hover {
    background: var(--hover);
  }
  .node.active {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .node.plain {
    color: var(--muted);
    cursor: default;
  }
  .node.faint:not(.active) {
    color: var(--muted);
  }
  .node.plain:hover {
    background: none;
  }
  .node.editing {
    background: var(--hover);
  }
  .rename {
    flex: 1;
    min-width: 0;
    font: inherit;
    color: inherit;
    padding: 0 5px;
    border: 1px solid var(--accent);
    border-radius: 3px;
    background: var(--field);
    outline: 0;
  }
  .twist {
    width: 13px;
    color: var(--muted);
    flex: none;
  }
  .glyph {
    color: var(--muted);
  }
  .node.active .glyph {
    color: var(--accent-text);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    font-size: 12.5px;
    font-weight: 400;
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .mark {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--changed);
  }
  .node.active .hint {
    color: var(--accent-text);
  }
  .note {
    margin: 0;
    padding: 10px 12px;
    color: var(--muted);
  }
</style>
