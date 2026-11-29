<script lang="ts" module>
  export interface MenuItem {
    label: string;
    action?: () => void;
    checked?: boolean;
    disabled?: boolean;
    /** Trennlinie vor diesem Eintrag. */
    separator?: boolean;
  }
  export interface Menu {
    label: string;
    items: MenuItem[];
  }
</script>

<script lang="ts">
  // Menueleiste. Enthaelt nur Eintraege, die auch etwas tun.
  import Icon from "./Icon.svelte";

  let { menus }: { menus: Menu[] } = $props();
  let openIndex = $state<number | null>(null);

  function run(item: MenuItem) {
    openIndex = null;
    item.action?.();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && (openIndex = null)} />

{#if openIndex !== null}
  <div class="veil" role="presentation" onclick={() => (openIndex = null)}></div>
{/if}
<nav class="menubar" aria-label="Menü">
  {#each menus as menu, i}
    <div class="menu">
      <button
        class="title"
        class:open={openIndex === i}
        aria-haspopup="menu"
        aria-expanded={openIndex === i}
        onclick={() => (openIndex = openIndex === i ? null : i)}
        onmouseenter={() => openIndex !== null && (openIndex = i)}
      >
        {menu.label}
      </button>
      {#if openIndex === i}
        <div class="drop" role="menu">
          {#each menu.items as item}
            {#if item.separator}<div class="sep"></div>{/if}
            <button class="item" role="menuitem" disabled={item.disabled} onclick={() => run(item)}>
              <span class="tick">{#if item.checked}<Icon name="check" size={14} />{/if}</span>
              {item.label}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</nav>

<style>
  .menubar {
    display: flex;
    align-items: stretch;
    position: relative;
    z-index: 6;
  }
  .menu {
    position: relative;
  }
  .title {
    border: 0;
    background: none;
    padding: 6px 12px;
    border-radius: 4px;
  }
  .title:hover,
  .title.open {
    background: var(--hover);
  }
  .drop {
    position: absolute;
    top: 100%;
    left: 0;
    min-width: 230px;
    padding: 5px;
    background: var(--panel);
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    border: 0;
    border-radius: 4px;
    background: none;
    text-align: left;
    padding: 6px 12px 6px 6px;
  }
  .item:hover:not(:disabled) {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .item:disabled {
    color: var(--faint);
    cursor: default;
  }
  .tick {
    width: 16px;
    display: inline-flex;
  }
  .sep {
    height: 1px;
    margin: 5px 4px;
    background: var(--line);
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 5;
  }
</style>
