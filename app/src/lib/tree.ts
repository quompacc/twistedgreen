// Baut den Navigationsbaum aus dem Projekt (Topologie, Gebaeude, Gruppenadressen) und dem
// Katalog der Hersteller.

import type { IconName } from "./Icon.svelte";
import type {
  CatalogManufacturer,
  CatalogProduct,
  CatalogView,
  DeviceItem,
  GroupItem,
  ProjectOverview,
  RangeView,
  SpaceView,
} from "./types";

export type Target =
  | { type: "device"; device: DeviceItem }
  | { type: "group"; group: GroupItem }
  | { type: "product"; product: CatalogProduct; manufacturer: CatalogManufacturer };

/** Was sich an einem Knoten umbenennen laesst. */
export type Rename =
  | { kind: "device"; id: string }
  | { kind: "group"; address: number }
  | { kind: "range"; start: number; end: number }
  | { kind: "area"; area: number }
  | { kind: "line"; area: number; line: number };

export interface TreeNode {
  key: string;
  label: string;
  icon: IconName;
  /** Kleiner Zusatz rechts, z. B. Adresse oder Anzahl. */
  hint?: string;
  /** Abgeschwaecht dargestellt, z. B. Geraete ohne Katalog. */
  faint?: boolean;
  /** Mit einem Punkt gekennzeichnet; der Text erklaert, warum (z. B. seit dem Einlesen geaendert). */
  mark?: string;
  children?: TreeNode[];
  target?: Target;
  /** Umbenennbar: was geaendert wird und der Name ohne Zusaetze wie die Adresse. */
  rename?: Rename;
  name?: string;
}

export function targetKey(t: Target): string {
  if (t.type === "device") return `d:${t.device.id}`;
  if (t.type === "group") return `g:${t.group.address}`;
  return `p:${t.product.applications[0]}`;
}

function deviceNode(d: DeviceItem): TreeNode {
  return {
    key: `d:${d.id}`,
    label: d.name || "(ohne Namen)",
    icon: "device",
    hint: d.address ?? "–",
    faint: !d.known,
    mark: d.readFromDevice && d.modified ? "Seit dem Einlesen geändert, noch nicht im Gerät" : undefined,
    target: { type: "device", device: d },
    rename: { kind: "device", id: d.id },
    name: d.name,
  };
}

function topology(p: ProjectOverview): TreeNode {
  const children: TreeNode[] = p.areas.map((a) => ({
    key: `top/${a.address}`,
    label: a.name ? `${a.address} ${a.name}` : `Bereich ${a.address}`,
    icon: "area" as IconName,
    rename: { kind: "area", area: a.address } as Rename,
    name: a.name,
    children: a.lines.map((l) => ({
      key: `top/${a.address}/${l.address}`,
      label: l.name ? `${a.address}.${l.address} ${l.name}` : `Linie ${a.address}.${l.address}`,
      icon: "line" as IconName,
      rename: { kind: "line", area: a.address, line: l.address } as Rename,
      name: l.name,
      hint: String(l.devices.length),
      children: l.devices.map(deviceNode),
    })),
  }));
  if (p.unassigned.length > 0) {
    children.push({
      key: "top/ohne",
      label: "Ohne Adresse",
      icon: "folder",
      hint: String(p.unassigned.length),
      children: p.unassigned.map(deviceNode),
    });
  }
  return { key: "topologie", label: "Topologie", icon: "topology", hint: String(p.deviceCount), children };
}

const SPACE_ICONS: Record<string, IconName> = {
  Building: "home",
  BuildingPart: "home",
  Floor: "area",
  Room: "folder",
  DistributionBoard: "list",
};

function spaceNodes(spaces: SpaceView[], path: string): TreeNode[] {
  return spaces.map((s, i) => {
    const key = `${path}/${i}`;
    return {
      key,
      label: s.name || "(ohne Namen)",
      icon: SPACE_ICONS[s.kind] ?? "folder",
      children: [...spaceNodes(s.spaces, key), ...s.devices.map((d) => ({ ...deviceNode(d), key: `${key}/d:${d.id}` }))],
    };
  });
}

function groupNode(g: GroupItem): TreeNode {
  return {
    key: `g:${g.address}`,
    label: g.name ? `${g.text}  ${g.name}` : g.text,
    icon: "group",
    hint: String(g.uses),
    faint: g.uses === 0,
    target: { type: "group", group: g },
    rename: { kind: "group", address: g.address },
    name: g.name,
  };
}

function rangeNodes(ranges: RangeView[], path: string): TreeNode[] {
  return ranges.map((r) => {
    const key = `${path}/${r.start}`;
    const children = [...rangeNodes(r.ranges, key), ...r.addresses.map(groupNode)];
    return {
      key,
      label: r.name || `${r.start}–${r.end}`,
      icon: "folder" as IconName,
      children,
      rename: { kind: "range", start: r.start, end: r.end } as Rename,
      name: r.name,
    };
  });
}

function catalogTree(catalog: CatalogView | null, loading: boolean): TreeNode {
  const root: TreeNode = { key: "katalog", label: "Katalog", icon: "catalog", children: [] };
  if (!catalog) {
    root.children = [{ key: "katalog/leer", label: loading ? "wird gelesen …" : "noch nicht geladen", icon: "info" }];
    return root;
  }
  let total = 0;
  for (const m of catalog.manufacturers) {
    total += m.products.length;
    const maker: TreeNode = { key: `kat/${m.id}`, label: m.name, icon: "folder", hint: String(m.products.length), children: [] };
    for (const p of m.products) {
      let node = maker;
      for (const name of p.sections) {
        let next = node.children!.find((c) => c.children && c.label === name);
        if (!next) {
          next = { key: `${node.key}/${name}`, label: name, icon: "folder", children: [] };
          node.children!.push(next);
        }
        node = next;
      }
      node.children!.push({
        key: `${node.key}/p:${p.applications[0]}:${p.orderNumber}`,
        label: p.name || p.orderNumber,
        icon: "product",
        hint: p.orderNumber,
        target: { type: "product", product: p, manufacturer: m },
      });
    }
    root.children!.push(maker);
  }
  root.hint = String(total);
  return root;
}

/** Die Bereiche der Seitenleiste. Ohne Projekt bleibt nur der Katalog. */
export function buildTree(project: ProjectOverview | null, catalog: CatalogView | null, catalogLoading: boolean): TreeNode[] {
  const out: TreeNode[] = [];
  if (project) {
    out.push(topology(project));
    if (project.spaces.length > 0) {
      out.push({ key: "gebaeude", label: "Gebäude", icon: "home", children: spaceNodes(project.spaces, "geb") });
    }
    out.push({
      key: "gruppenadressen",
      label: "Gruppenadressen",
      icon: "groups",
      hint: String(project.groupAddressCount),
      children: rangeNodes(project.groupRanges, "ga"),
    });
  }
  out.push(catalogTree(catalog, catalogLoading));
  return out;
}

/** Alle Geraete des Projekts. */
export function allDevices(p: ProjectOverview): DeviceItem[] {
  return [...p.areas.flatMap((a) => a.lines.flatMap((l) => l.devices)), ...p.unassigned];
}

/** Alle Gruppenadressen des Projekts. */
export function allGroups(p: ProjectOverview): GroupItem[] {
  const walk = (ranges: RangeView[]): GroupItem[] => ranges.flatMap((r) => [...r.addresses, ...walk(r.ranges)]);
  return walk(p.groupRanges);
}

/** Treffer der Suche als flache Liste. */
export function search(query: string, project: ProjectOverview | null, catalog: CatalogView | null): TreeNode[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const out: TreeNode[] = [];
  if (project) {
    for (const d of allDevices(project)) {
      if ((d.address ?? "").startsWith(q) || d.name.toLowerCase().includes(q)) out.push(deviceNode(d));
    }
    for (const g of allGroups(project)) {
      if (g.text.startsWith(q) || g.name.toLowerCase().includes(q)) out.push(groupNode(g));
    }
  }
  if (catalog && q.length >= 2) {
    let n = 0;
    for (const m of catalog.manufacturers) {
      const byMaker = m.name.toLowerCase().includes(q);
      for (const p of m.products) {
        if (byMaker || p.name.toLowerCase().includes(q) || p.orderNumber.toLowerCase().includes(q) || (p.description ?? "").toLowerCase().includes(q)) {
          out.push({
            key: `s/p:${p.applications[0]}:${p.orderNumber}:${n}`,
            label: `${p.name || p.orderNumber} · ${m.name}`,
            icon: "product",
            hint: p.orderNumber,
            target: { type: "product", product: p, manufacturer: m },
          });
          if (++n >= 200) return out;
        }
      }
    }
  }
  return out;
}
