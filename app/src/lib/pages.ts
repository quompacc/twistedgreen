// Macht aus dem Baum der Parameteransicht eine Seitenliste fuer die Navigation.

import type { ViewNode } from "./types";

export interface Page {
  key: string;
  title: string;
  /** Einrueckung in der Navigation. */
  depth: number;
  /** Reine Ueberschrift ohne eigenen Inhalt (Kanal oder Sammelseite). */
  heading: boolean;
  /** Parameter, Trennzeilen und eingebettete Gruppen der Seite. */
  items: ViewNode[];
  paramCount: number;
  changedCount: number;
}

function count(nodes: ViewNode[]): [number, number] {
  let params = 0;
  let changed = 0;
  for (const n of nodes) {
    if (n.kind === "param") {
      if (n.control !== "none") params += 1;
      if (n.changed) changed += 1;
    } else if (n.kind === "block" || n.kind === "channel") {
      const [p, c] = count(n.children);
      params += p;
      changed += c;
    }
  }
  return [params, changed];
}

export function buildPages(nodes: ViewNode[]): Page[] {
  const pages: Page[] = [];
  const loose: ViewNode[] = [];
  // Der Schluessel einer Seite ist ihre Kennung im Katalog (bei mehrfachem Vorkommen mit laufender
  // Nummer). So bleibt die gewaehlte Seite dieselbe, wenn eine Aenderung Seiten hinzufuegt oder
  // entfernt oder wenn sich ihr Titel aendert (Titel koennen den Wert eines Parameters enthalten).
  const used = new Map<string, number>();
  const add = (id: string, title: string, depth: number): Page => {
    const n = used.get(id) ?? 0;
    used.set(id, n + 1);
    const page: Page = { key: n === 0 ? id : `${id} #${n + 1}`, title, depth, heading: false, items: [], paramCount: 0, changedCount: 0 };
    pages.push(page);
    return page;
  };

  const visit = (list: ViewNode[], depth: number, target: Page | null) => {
    for (const n of list) {
      if (n.kind === "channel") {
        const title = n.title.trim();
        if (title) add(n.id, title, depth);
        visit(n.children, title ? depth + 1 : depth, null);
      } else if (n.kind === "block" && !n.inline) {
        // Manche Kataloge ruecken Unterseiten mit fuehrenden Leerzeichen im Titel ein.
        const indent = Math.min(2, Math.floor((n.title.length - n.title.trimStart().length) / 4));
        const page = add(n.id, n.title.trim() || "Allgemein", depth + indent);
        visit(n.children, depth + indent + 1, page);
      } else if (target) {
        target.items.push(n);
      } else {
        loose.push(n);
      }
    }
  };
  visit(nodes, 0, null);

  if (loose.length > 0) {
    pages.unshift({ key: "allgemein", title: "Allgemein", depth: 0, heading: false, items: loose, paramCount: 0, changedCount: 0 });
  }
  for (const page of pages) {
    [page.paramCount, page.changedCount] = count(page.items);
    page.heading = page.items.length === 0;
  }
  return pages;
}

export function sizeText(bits: number | null): string {
  if (bits === null) return "variabel";
  if (bits < 8) return `${bits} Bit`;
  const bytes = bits / 8;
  return bytes === 1 ? "1 Byte" : `${bytes} Bytes`;
}
