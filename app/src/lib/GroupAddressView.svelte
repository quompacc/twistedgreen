<script lang="ts">
  // Eine Gruppenadresse: Welche Objekte welcher Geraete senden darauf, welche hoeren zu?
  import EditableText from "./EditableText.svelte";
  import Icon from "./Icon.svelte";
  import type { GroupAddressEntry } from "./types";
  import { sizeText } from "./pages";
  import { resizableColumns } from "./resize";

  interface Props {
    group: GroupAddressEntry;
    ondevice: (id: string) => void;
    onupdate: (fields: { name?: string; datapoint?: string }) => void;
    /** Loescht die Adresse aus dem Projekt (nur angeboten, solange nichts mit ihr verknuepft ist). */
    ondelete: () => void;
  }
  let { group, ondevice, onupdate, ondelete }: Props = $props();

  const senders = $derived(group.uses.filter((u) => u.sending).length);
  const sizes = $derived([...new Set(group.uses.map((u) => sizeText(u.sizeBits)))]);
</script>

<div class="view">
  <header class="head">
    <div class="emblem"><Icon name="group" size={26} /></div>
    <div>
      <h1>
        <span class="mono">{group.text}</span>
        <EditableText value={group.name} label="Name der Gruppenadresse" placeholder="ohne Namen" onsave={(name) => onupdate({ name })} />
      </h1>
      <div class="facts">
        <span>
          Datenpunkttyp
          <EditableText value={group.datapoint ?? ""} label="Datenpunkttyp" placeholder="nicht festgelegt" mono onsave={(datapoint) => onupdate({ datapoint })} />
        </span>
        <span>{group.uses.length} {group.uses.length === 1 ? "Objekt" : "Objekte"}</span>
        <span>{senders} als Hauptadresse, {group.uses.length - senders} nur hörend</span>
        {#if sizes.length > 0}<span>Länge {sizes.join(" / ")}</span>{/if}
      </div>
    </div>
    {#if group.uses.length === 0 && group.hiddenLinks === 0}
      <button class="btn delete" onclick={ondelete} title="Die Adresse ist mit nichts verknüpft und kann aus dem Projekt entfernt werden.">Adresse löschen</button>
    {/if}
  </header>
  {#if group.description}
    <div class="description">{group.description}</div>
  {/if}
  {#if group.hiddenLinks > 0}
    <div class="notice">
      {group.hiddenLinks} weitere {group.hiddenLinks === 1 ? "Verknüpfung hängt" : "Verknüpfungen hängen"} an Objekten, die bei den
      aktuellen Parametern nicht aktiv sind oder deren Gerät sich nicht auswerten lässt.
    </div>
  {/if}
  {#if sizes.length > 1}
    <div class="notice">Die verknüpften Objekte haben unterschiedliche Längen. Das deutet auf eine fehlerhafte Verknüpfung hin.</div>
  {/if}
  <div class="scroll">
    <table use:resizableColumns={"gruppenadresse"}>
      <thead>
        <tr>
          <th>Rolle</th>
          <th>Gerät</th>
          <th class="num">Objekt</th>
          <th>Name</th>
          <th>Funktion</th>
          <th>Länge</th>
          <th>Datenpunkttyp</th>
        </tr>
      </thead>
      <tbody>
        {#each group.uses as u}
          <tr>
            <td class="dir" title={u.sending ? "Erste Adresse des Objekts: Darauf sendet es, falls es sendet, und es hört darauf." : "Weitere Adresse des Objekts: Es hört darauf, sendet aber nicht."}>
              <Icon name={u.sending ? "send" : "listen"} size={14} />{u.sending ? "Hauptadresse" : "nur hörend"}
            </td>
            <td>
              <button class="link" onclick={() => ondevice(u.deviceId)} title="Gerät öffnen">
                <span class="mono">{u.deviceAddress ?? "–"}</span>
                {u.deviceName}
              </button>
            </td>
            <td class="num mono">{u.number}</td>
            <td>{u.name}</td>
            <td>{u.function}</td>
            <td class="nowrap">{sizeText(u.sizeBits)}</td>
            <td class="mono">{u.datapointTypes.join(", ")}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if group.uses.length === 0}
      <div class="none">Mit dieser Gruppenadresse ist kein Objekt verknüpft.</div>
    {/if}
  </div>
</div>

<style>
  .delete {
    margin-left: auto;
    align-self: center;
  }
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px 24px;
    border-bottom: 1px solid var(--line);
  }
  .emblem {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--band);
  }
  h1 {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: 21px;
    font-weight: 650;
  }
  .facts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    margin-top: 3px;
    color: var(--muted);
  }
  .facts > span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .facts > span + span::before {
    content: "|";
    margin: 0 12px;
    color: var(--line-strong);
  }
  .description {
    margin: 12px 24px 0;
    color: var(--muted);
    white-space: pre-wrap;
  }
  .notice {
    margin: 12px 24px 0;
    padding: 8px 12px;
    border-radius: 6px;
    background: var(--warn-bg);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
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
    font-weight: 650;
    color: var(--muted);
    padding: 7px 12px;
    border-bottom: 1px solid var(--line-strong);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  th:first-child,
  td:first-child {
    padding-left: 24px;
  }
  td {
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    vertical-align: middle;
  }
  tbody tr:hover {
    background: var(--hover);
  }
  .num {
    text-align: right;
    width: 70px;
  }
  .nowrap {
    white-space: nowrap;
  }
  .dir {
    white-space: nowrap;
    color: var(--muted);
  }
  .dir :global(svg) {
    display: inline-block;
    vertical-align: -2px;
    margin-right: 5px;
  }
  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent-text);
    text-align: left;
  }
  .link:hover {
    text-decoration: underline;
  }
  .none {
    padding: 40px;
    text-align: center;
    color: var(--muted);
  }
  .link .mono {
    font-weight: 650;
    margin-right: 6px;
  }
</style>
