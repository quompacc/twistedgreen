// Ziehen mit der Maus: Trenner zwischen Bereichen und Spaltenbreiten von Tabellen.

/** Liest eine gemerkte Einstellung der Oberflaeche. */
export function recall<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(`ui.${key}`);
    return raw === null ? fallback : (JSON.parse(raw) as T);
  } catch {
    return fallback;
  }
}

export function remember(key: string, value: unknown) {
  if (value === null || value === undefined) localStorage.removeItem(`ui.${key}`);
  else localStorage.setItem(`ui.${key}`, JSON.stringify(value));
}

/**
 * Verfolgt eine Ziehbewegung ab `pointerdown`. Der Zeiger wird am Element festgehalten, damit die
 * Bewegung auch ausserhalb weiterlaeuft. `move` bekommt den Versatz seit dem Beginn.
 */
export function startDrag(e: PointerEvent, axis: "x" | "y", move: (delta: number) => void, end?: () => void) {
  if (e.button !== 0) return;
  const target = e.currentTarget as HTMLElement;
  const origin = axis === "x" ? e.clientX : e.clientY;
  e.preventDefault();
  e.stopPropagation();
  target.setPointerCapture(e.pointerId);
  document.documentElement.classList.add(axis === "x" ? "resizing-x" : "resizing-y");
  const onMove = (ev: PointerEvent) => move((axis === "x" ? ev.clientX : ev.clientY) - origin);
  const onEnd = (ev: PointerEvent) => {
    if (target.hasPointerCapture(ev.pointerId)) target.releasePointerCapture(ev.pointerId);
    target.removeEventListener("pointermove", onMove);
    target.removeEventListener("pointerup", onEnd);
    target.removeEventListener("pointercancel", onEnd);
    document.documentElement.classList.remove("resizing-x", "resizing-y");
    end?.();
  };
  target.addEventListener("pointermove", onMove);
  target.addEventListener("pointerup", onEnd);
  target.addEventListener("pointercancel", onEnd);
}

/**
 * Macht die Spalten einer Tabelle in der Breite verstellbar. Jede Kopfzelle ausser der letzten
 * bekommt rechts einen Griff; die letzte Spalte nimmt den Rest. Ein Doppelklick auf einen Griff
 * stellt die selbsttaetige Aufteilung wieder her. Die Breiten werden unter `key` gemerkt.
 */
export function resizableColumns(table: HTMLTableElement, key: string) {
  const heads = () => Array.from(table.querySelectorAll<HTMLTableCellElement>("thead th"));
  let widths = recall<number[] | null>(`spalten.${key}`, null);

  const apply = () => {
    const cells = heads();
    if (!widths || widths.length !== cells.length - 1) {
      table.style.tableLayout = "";
      table.style.width = "";
      cells.forEach((c) => (c.style.width = ""));
      return;
    }
    const fixed = widths.reduce((a, b) => a + b, 0);
    table.style.tableLayout = "fixed";
    // Die letzte Spalte bleibt frei und fuellt den Rest, mindestens 120px.
    table.style.width = `max(100%, ${fixed + 120}px)`;
    cells.forEach((c, i) => (c.style.width = i < widths!.length ? `${widths![i]}px` : ""));
  };

  const cells = heads();
  cells.slice(0, -1).forEach((th, i) => {
    const grip = document.createElement("span");
    grip.className = "col-grip";
    grip.title = "Ziehen, um die Spaltenbreite zu ändern. Doppelklick: selbsttätig.";
    grip.addEventListener("pointerdown", (e) => {
      // Ausgangspunkt sind die Breiten, die gerade zu sehen sind.
      const now = heads().slice(0, -1).map((c) => Math.round(c.getBoundingClientRect().width));
      const base = now[i];
      widths = now;
      apply();
      startDrag(
        e,
        "x",
        (delta) => {
          widths![i] = Math.max(48, Math.round(base + delta));
          apply();
        },
        () => remember(`spalten.${key}`, widths),
      );
    });
    grip.addEventListener("dblclick", () => {
      widths = null;
      remember(`spalten.${key}`, null);
      apply();
    });
    grip.addEventListener("click", (e) => e.stopPropagation());
    th.append(grip);
  });
  apply();
}
