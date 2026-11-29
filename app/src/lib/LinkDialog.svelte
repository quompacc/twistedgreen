<script lang="ts">
  // Ein Kommunikationsobjekt mit einer Gruppenadresse verknuepfen: vorhandene Adresse suchen
  // oder eine neue anlegen (Adresse und, wenn gewuenscht, gleich der Name dahinter).
  //
  // Vorschlaege (vom Kern, je Objekt): Adressen, deren Beschreibung eine der Adressen nennt, mit
  // denen das Objekt schon verknuepft ist (z. B. "bisher 0/0/2" bei einer Umstellung).
  import type { GroupItem, ObjectRow } from "./types";
  import { sizeText } from "./pages";

  interface Props {
    object: ObjectRow;
    groups: GroupItem[];
    /** Warum die letzte Verknuepfung abgelehnt wurde. */
    error: string | null;
    onlink: (address: number, name: string | null, sending: boolean) => void;
    onclose: () => void;
  }
  let { object, groups, error, onlink, onclose }: Props = $props();

  let query = $state("");
  let sending = $state(false);

  const mains = $derived(object.datapointTypes.map((d) => d.split(".")[0]));
  /** Passt der Typ der Adresse zum Objekt? `null`: Die Adresse hat keinen Typ. */
  function fits(g: GroupItem): boolean | null {
    if (!g.datapoint || mains.length === 0) return null;
    return mains.includes(g.datapoint.split(".")[0]);
  }

  /** Eine Adresse am Anfang der Eingabe, dahinter ein Name: "1/2/3 Küche Licht". */
  const typed = $derived.by(() => {
    const m = /^\s*(\d{1,2})\/(\d)\/(\d{1,3})(?:\s+(.*))?$/.exec(query);
    if (!m) return null;
    const [main, middle, sub] = [Number(m[1]), Number(m[2]), Number(m[3])];
    if (main > 31 || middle > 7 || sub > 255) return null;
    const address = (main << 11) | (middle << 8) | sub;
    return address === 0 ? null : { address, text: `${main}/${middle}/${sub}`, name: (m[4] ?? "").trim() };
  });

  /** Passende Typen zuerst, dann Adressen ohne Typ, dann andere; innerhalb nach Adresse. */
  const rank = (g: GroupItem) => (fits(g) === true ? 0 : fits(g) === null ? 1 : 2);
  const byRank = (a: GroupItem, b: GroupItem) => rank(a) - rank(b) || a.address - b.address;

  /** Nennt der Text diese Adresse als ganze Adresse (also nicht 1/0/2 in 1/0/20)? Fuer die Suche;
   *  dieselbe Regel steht im Kern (`names_address`) fuer die Vorschlaege. */
  function names(text: string, address: string): boolean {
    return !!text && new RegExp(`(^|[^\\d/])${address.replaceAll("/", "\\/")}(?![\\d/])`).test(text);
  }
  /** Vorschlaege des Kerns fuer dieses Objekt, mit den Angaben der Adressliste. */
  const because = $derived(new Map(object.suggestions.map((s) => [s.address, s.because])));
  const mentions = (g: GroupItem): string[] => because.get(g.text) ?? [];
  const suggestions = $derived(groups.filter((g) => !linked(g) && because.has(g.text)).sort(byRank));

  const matches = $derived.by(() => {
    const q = (typed ? typed.text : query.trim()).toLowerCase();
    // Ohne Eingabe stehen die Vorschlaege fuer sich oben; in der Liste darunter nicht noch einmal.
    const shown = q ? groups : groups.filter((g) => !suggestions.includes(g));
    // Eine eingetippte Adresse findet auch die Adressen, deren Beschreibung sie nennt.
    const found = shown.filter(
      (g) =>
        !q ||
        g.text.startsWith(q) ||
        (typed ? names(g.description, typed.text) : g.name.toLowerCase().includes(q) || g.description.toLowerCase().includes(q)),
    );
    return found.sort(byRank).slice(0, 60);
  });
  const creatable = $derived(typed && !groups.some((g) => g.address === typed.address) ? typed : null);
  const linked = (g: GroupItem) => object.groupAddresses.includes(g.text);

  function submit() {
    if (creatable) onlink(creatable.address, creatable.name || null, sending);
    else if (typed) {
      // Eine eingetippte Adresse meint genau diese, nie einen Treffer aus einer Beschreibung.
      const exact = groups.find((g) => g.address === typed.address);
      if (exact && !linked(exact)) onlink(exact.address, null, sending);
    } else if (!query.trim() && suggestions.length > 0) onlink(suggestions[0].address, null, sending);
    else {
      const first = matches.find((g) => !linked(g));
      if (first) onlink(first.address, null, sending);
    }
  }

  function focus(node: HTMLInputElement) {
    node.focus();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-label="Gruppenadresse verknüpfen">
  <h2>Gruppenadresse verknüpfen</h2>
  <p class="muted">
    Objekt {object.number}: <strong>{object.name}</strong>{object.function ? ` – ${object.function}` : ""} · {sizeText(object.sizeBits)}{object.datapointTypes.length
      ? ` · ${object.datapointTypes.join(", ")}`
      : ""}
  </p>

  <input
    class="search"
    type="text"
    spellcheck="false"
    autocomplete="off"
    placeholder="Adresse, Name oder Beschreibung. Neue Adresse: 1/2/3 Name"
    aria-label="Gruppenadresse suchen oder neu anlegen"
    bind:value={query}
    use:focus
    onkeydown={(e) => e.key === "Enter" && submit()}
  />
  {#if error}<div class="error" role="alert">{error}</div>{/if}

  <div class="list" role="listbox" aria-label="Gruppenadressen">
    {#if !query.trim() && suggestions.length > 0}
      <div class="section" title="Adressen, deren Beschreibung eine der Adressen nennt, mit denen das Objekt schon verknüpft ist">Vorschlag</div>
      {#each suggestions as g (g.address)}
        <button class="entry suggestion" class:other={fits(g) === false} role="option" aria-selected="false" title={g.description} onclick={() => onlink(g.address, null, sending)}>
          <span class="mono address">{g.text}</span>
          <span class="name">{g.name || "ohne Namen"}</span>
          <span class="extra">
            <span>zu {mentions(g).join(", ")}</span>
            {#if fits(g) === false}anderer Typ{/if}
            {#if g.datapoint}<span class="mono">{g.datapoint}</span>{/if}
          </span>
        </button>
      {/each}
      <div class="section">Alle Gruppenadressen</div>
    {/if}
    {#if creatable}
      <button class="entry create" role="option" aria-selected="false" onclick={() => onlink(creatable.address, creatable.name || null, sending)}>
        <span class="mono address">{creatable.text}</span>
        <span class="name">Neu anlegen{creatable.name ? `: ${creatable.name}` : ""}</span>
      </button>
    {/if}
    {#each matches as g (g.address)}
      <button class="entry" class:other={fits(g) === false} role="option" aria-selected="false" disabled={linked(g)} title={g.description || undefined} onclick={() => onlink(g.address, null, sending)}>
        <span class="mono address">{g.text}</span>
        <span class="name">{g.name || "ohne Namen"}</span>
        <span class="extra">
          {#if linked(g)}schon verknüpft{:else if fits(g) === false}anderer Typ{/if}
          {#if g.datapoint}<span class="mono">{g.datapoint}</span>{/if}
        </span>
      </button>
    {/each}
    {#if matches.length === 0 && !creatable}
      <div class="none muted">Keine Gruppenadresse gefunden. Eine neue entsteht, wenn du ihre Adresse eingibst, z. B. 1/2/3.</div>
    {/if}
  </div>

  <div class="actions">
    {#if object.groupAddresses.length > 0}
      <label class="toggle" title="Die sendende Adresse ist die, auf die das Objekt sendet. Alle weiteren hört es nur.">
        <input type="checkbox" bind:checked={sending} /> als sendende Adresse
      </label>
    {:else}
      <span class="muted">Die erste Adresse eines Objekts ist seine sendende.</span>
    {/if}
    <span class="grow"></span>
    <button class="btn" onclick={onclose}>Abbrechen</button>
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
    top: 12vh;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    width: min(640px, calc(100vw - 48px));
    max-height: 76vh;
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
  .search {
    padding: 7px 11px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--field);
    color: var(--text);
    font: inherit;
  }
  .search:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .error {
    margin-top: 10px;
    padding: 8px 12px;
    border-radius: 6px;
    background: var(--warn-bg);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .list {
    flex: 1;
    min-height: 120px;
    overflow-y: auto;
    margin: 12px 0;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .entry {
    display: flex;
    align-items: baseline;
    gap: 12px;
    width: 100%;
    padding: 6px 12px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
  }
  .entry:hover:not(:disabled),
  .entry:focus-visible {
    background: var(--hover);
  }
  .entry:disabled,
  .entry.other {
    color: var(--muted);
  }
  .section {
    padding: 5px 12px 3px;
    border-bottom: 1px solid var(--line);
    background: var(--band);
    font-size: 12px;
    font-weight: 650;
    color: var(--muted);
  }
  .entry.suggestion:not(.other) .address {
    color: var(--accent-text);
    font-weight: 650;
  }
  .entry.create {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: 600;
  }
  .address {
    flex: none;
    min-width: 70px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .extra {
    flex: none;
    display: flex;
    gap: 10px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .none {
    padding: 18px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .grow {
    flex: 1;
  }
  .muted {
    color: var(--muted);
  }
</style>
