<script lang="ts">
  // Text, der sich an Ort und Stelle aendern laesst: Stift oder Doppelklick oeffnet das Feld,
  // Eingabetaste oder Verlassen uebernimmt, Escape verwirft.
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    /** Wofuer der Text steht, z. B. "Name des Geräts" (fuer Vorlesehilfen und Tooltips). */
    label: string;
    /** Anzeige, solange der Text leer ist. */
    placeholder?: string;
    mono?: boolean;
    onsave: (value: string) => void;
  }
  let { value, label, placeholder = "", mono = false, onsave }: Props = $props();

  let editing = $state(false);
  let draft = $state("");

  function start() {
    draft = value;
    editing = true;
  }

  function commit() {
    if (!editing) return;
    editing = false;
    const next = draft.trim();
    if (next !== value) onsave(next);
  }

  function focus(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

{#if editing}
  <input
    class="input"
    class:mono
    aria-label={label}
    bind:value={draft}
    use:focus
    size={Math.max(8, draft.length + 2)}
    onkeydown={(e) => {
      if (e.key === "Enter") commit();
      else if (e.key === "Escape") editing = false;
    }}
    onblur={commit}
  />
{:else}
  <span class="wrap">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span class="text" class:mono class:empty={!value} ondblclick={start}>{value || placeholder}</span>
    <button class="pencil" onclick={start} title="{label} ändern" aria-label="{label} ändern"><Icon name="edit" size={15} /></button>
  </span>
{/if}

<style>
  .wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .text.empty {
    color: var(--faint);
    font-weight: 400;
  }
  .pencil {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--faint);
    flex: none;
  }
  .pencil:hover {
    background: var(--hover);
    color: var(--text);
  }
  .input {
    font: inherit;
    color: inherit;
    padding: 1px 6px;
    border: 1px solid var(--accent);
    border-radius: 4px;
    background: var(--field);
    outline: 2px solid var(--accent-soft);
    max-width: 100%;
  }
</style>
