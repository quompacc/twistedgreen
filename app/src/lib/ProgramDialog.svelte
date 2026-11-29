<script lang="ts">
  // Programmieren bestaetigen: zeigt, was geschrieben wuerde, und schreibt erst nach dem Klick
  // auf den Knopf, der die Adresse des Geraets nennt.
  import type { ProgramPlan } from "./types";

  interface Props {
    plan: ProgramPlan;
    /** Der Plan wird gerade neu berechnet (Umschalten zwischen Aenderungen und vollstaendig). */
    busy: boolean;
    name: string;
    onfull: (full: boolean) => void;
    onconfirm: () => void;
    onclose: () => void;
  }
  let { plan, busy, name, onfull, onconfirm, onclose }: Props = $props();

  const nothing = $derived(!plan.full && plan.bytes === 0);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />
<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-label="Gerät programmieren">
  <h2>Gerät {plan.address} programmieren</h2>
  <p class="muted">{name}</p>

  {#if nothing}
    <p class="summary">
      Laut dem zuletzt eingelesenen Stand stimmen Projekt und Gerät überein. Es gibt nichts zu schreiben, außer du lässt alle
      Speicherbereiche vollständig schreiben.
    </p>
  {:else}
    <p class="summary">
      Geschrieben {plan.bytes === 1 ? "wird" : "werden"} <strong>{plan.bytes.toLocaleString("de-DE")} Byte</strong>
      {#if plan.full}(alle Speicherbereiche vollständig){:else}in {plan.changes === 1 ? "einem geänderten Bereich" : `${plan.changes} geänderten Bereichen`}{/if}.
      Vorher wird das Gerät frisch gelesen, danach neu gestartet, wieder gelesen und mit dem Projekt verglichen. Während des Ladens
      arbeitet es für einige Sekunden nicht.
    </p>
  {/if}

  <label class="toggle">
    <input type="checkbox" checked={plan.full} disabled={busy} onchange={(e) => onfull(e.currentTarget.checked)} />
    Alle Speicherbereiche vollständig schreiben
  </label>

  <details>
    <summary>{plan.steps.length} Schritte ansehen</summary>
    <ol class="steps mono">
      {#each plan.steps as step}
        <li>{step}</li>
      {/each}
    </ol>
  </details>

  <div class="actions">
    <button class="btn" onclick={onclose}>Abbrechen</button>
    <button class="btn primary" disabled={busy || nothing} onclick={onconfirm}>{plan.address} jetzt programmieren</button>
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
    width: min(680px, calc(100vw - 48px));
    max-height: 78vh;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.3);
    padding: 20px 24px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 18px;
  }
  p {
    margin: 0 0 12px;
  }
  .muted {
    color: var(--muted);
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
    cursor: pointer;
  }
  details {
    min-height: 0;
    display: flex;
    flex-direction: column;
    margin-bottom: 14px;
  }
  summary {
    cursor: pointer;
    color: var(--muted);
  }
  .steps {
    max-height: 34vh;
    overflow-y: auto;
    margin: 8px 0 0;
    padding: 8px 8px 8px 40px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: 12.5px;
  }
  .steps li {
    padding: 1px 0;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
</style>
