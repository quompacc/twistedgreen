<script lang="ts">
  // Gruppenadressen eines Geraets mit den Objekten, die daran haengen.
  import Icon from "./Icon.svelte";
  import type { ObjectRow } from "./types";
  import { sizeText } from "./pages";
  import { resizableColumns } from "./resize";

  interface Props {
    objects: ObjectRow[];
    /** Namen der Gruppenadressen laut Projekt (Adresse in Textform -> Name). */
    names: Record<string, string>;
    ongroup: (address: string) => void;
  }
  let { objects, names, ongroup }: Props = $props();

  interface Line {
    address: string;
    object: ObjectRow;
    sending: boolean;
  }
  const lines = $derived.by(() => {
    const out: Line[] = [];
    for (const o of objects) {
      o.groupAddresses.forEach((address, i) => out.push({ address, object: o, sending: i === 0 }));
    }
    const key = (a: string) => a.split("/").map((p) => Number(p).toString().padStart(5, "0")).join("/");
    return out.sort((a, b) => key(a.address).localeCompare(key(b.address)) || a.object.number - b.object.number);
  });
</script>

<div class="scroll">
  <table use:resizableColumns={"geraet-gruppen"}>
    <thead>
      <tr>
        <th>Gruppenadresse</th>
        <th>Name der Adresse</th>
        <th>Rolle</th>
        <th class="num">Objekt</th>
        <th>Name</th>
        <th>Funktion</th>
        <th>Länge</th>
        <th>Datenpunkttyp</th>
      </tr>
    </thead>
    <tbody>
      {#each lines as l}
        <tr>
          <td><button class="ga mono" onclick={() => ongroup(l.address)} title="Anzeigen, wer diese Adresse noch benutzt">{l.address}</button></td>
          <td>{names[l.address] ?? ""}</td>
          <td class="dir" title={l.sending ? "Erste Adresse des Objekts: Darauf sendet es, falls es sendet, und es hört darauf." : "Weitere Adresse des Objekts: Es hört darauf, sendet aber nicht."}>
            <Icon name={l.sending ? "send" : "listen"} size={14} />
            {l.sending ? "Hauptadresse" : "nur hörend"}
          </td>
          <td class="num mono">{l.object.number}</td>
          <td>{l.object.name}</td>
          <td>{l.object.function}</td>
          <td class="nowrap">{sizeText(l.object.sizeBits)}</td>
          <td class="mono">{l.object.datapointTypes.join(", ")}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if lines.length === 0}
    <div class="none">Dieses Gerät ist mit keiner Gruppenadresse verknüpft.</div>
  {/if}
</div>

<style>
  .scroll {
    height: 100%;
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
    margin-right: 4px;
  }
  .ga {
    padding: 1px 8px;
    border-radius: 4px;
    border: 1px solid var(--line-strong);
    background: none;
    color: var(--accent-text);
  }
  .ga:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .none {
    padding: 40px;
    text-align: center;
    color: var(--muted);
  }
</style>
