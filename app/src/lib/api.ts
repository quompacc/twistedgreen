// Zugriff auf die Sitzungsschicht. Jeder Aufruf nennt einen Befehl und seine Angaben; die
// Zuordnung steht im Kern (crates/api/src/dispatch.rs). In der Anwendung laeuft das ueber Tauri,
// im gewoehnlichen Browser (Entwicklung, Bedientests) ueber den Entwicklungsdienst `knx dienst`.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import type {
  BusRead,
  CatalogView,
  CompareView,
  DeviceEntry,
  DeviceView,
  Finding,
  GroupAddressEntry,
  ProgramPlan,
  ProgramResult,
  ProjectOverview,
  Sources,
  Status,
} from "./types";

export const inTauri = "__TAURI_INTERNALS__" in window;

async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (inTauri) {
    try {
      return await invoke<T>("call", { command, args });
    } catch (e) {
      throw new Error(typeof e === "string" ? e : String(e));
    }
  }
  let response: Response;
  try {
    response = await fetch("/api/call", { method: "POST", body: JSON.stringify({ command, args }) });
  } catch {
    throw new Error("Der Entwicklungsdienst ist nicht erreichbar (knx dienst).");
  }
  if (!response.ok) throw new Error("Der Entwicklungsdienst ist nicht erreichbar (knx dienst).");
  const answer = await response.json();
  if ("error" in answer) throw new Error(answer.error);
  return answer.ok as T;
}

export interface GroupFields {
  name?: string;
  /** `1.001` oder `DPST-1-1`; leer entfernt den Typ. */
  datapoint?: string;
  description?: string;
}

export const api = {
  status: () => call<Status>("status"),
  setSources: (sources: Sources) => call<Status>("set_sources", { sources }),
  /** Programmieren fuer diese Sitzung freischalten oder sperren (wird nie gespeichert). */
  setProgramming: (on: boolean) => call<Status>("set_programming", { on }),
  /** Die Geraeteabbilder im gewaehlten Ordner. */
  images: () => call<DeviceEntry[]>("devices"),
  product: (applicationId: string) => call<DeviceView>("product", { applicationId }),
  catalog: () => call<CatalogView>("catalog"),
  /** Geraet, das beim Start geoeffnet werden soll (Kommandozeile `--geraet`). */
  startDevice: async (): Promise<string | null> => (inTauri ? invoke<string | null>("start_device") : null),

  project: () => call<ProjectOverview | null>("project_overview"),
  projectDevice: (id: string) => call<DeviceView>("project_device", { id }),
  projectGroup: (address: number) => call<GroupAddressEntry>("project_group", { address }),
  /** Abgleich mit dem eingelesenen Gerät: was eine Programmierung schreiben würde. */
  projectCompare: (id: string) => call<CompareView>("project_compare", { id }),
  projectCheck: () => call<Finding[]>("project_check"),
  projectNew: (name: string) => call<void>("project_new", { name }),
  projectImportEts: (path: string) => call<void>("project_import_ets", { path }),
  projectApplyImages: () => call<number>("project_apply_images"),
  projectOpen: (path: string) => call<void>("project_open", { path }),
  projectSave: (path: string | null) => call<string>("project_save", { path }),
  projectClose: () => call<void>("project_close"),
  projectRename: (name: string) => call<void>("project_rename", { name }),
  projectUpdateDevice: (id: string, fields: { name?: string; description?: string }) =>
    call<void>("project_update_device", { id, name: fields.name ?? null, description: fields.description ?? null }),
  projectUpdateGroup: (address: number, fields: GroupFields) =>
    call<void>("project_update_group", {
      address,
      name: fields.name ?? null,
      datapoint: fields.datapoint ?? null,
      description: fields.description ?? null,
    }),
  projectRenameRange: (start: number, end: number, name: string) => call<void>("project_rename_range", { start, end, name }),
  projectRenameTopology: (area: number, line: number | null, name: string) => call<void>("project_rename_topology", { area, line, name }),
  projectImportGroupNames: (path: string) => call<string[]>("project_import_group_names", { path }),
  projectImportDeviceNames: (path: string) => call<string[]>("project_import_device_names", { path }),
  /** Verknüpft ein Objekt mit einer Gruppenadresse; eine unbekannte Adresse wird angelegt. */
  projectLink: (id: string, object: number, address: number, name: string | null, sending: boolean) =>
    call<DeviceView>("project_link", { id, object, address, name, sending }),
  /** Mehrere Objekte mit vorhandenen Adressen verknüpfen, als hörende Adressen; alles oder nichts. */
  projectLinkMany: (id: string, links: { object: number; address: number }[]) => call<DeviceView>("project_link_many", { id, links }),
  projectUnlink: (id: string, object: number, address: number) => call<DeviceView>("project_unlink", { id, object, address }),
  projectSetSending: (id: string, object: number, address: number) => call<DeviceView>("project_set_sending", { id, object, address }),
  projectRemoveDormantLinks: (id: string) => call<DeviceView>("project_remove_dormant_links", { id }),
  projectDeleteGroup: (address: number) => call<void>("project_delete_group", { address }),
  /** Liest das Gerät vom Bus (nur lesend) und macht das neue Abbild zu seinem eingelesenen Stand. */
  projectBusRead: (id: string) => call<{ read: BusRead; view: DeviceView }>("project_bus_read", { id }),
  /** Plan einer Programmierung auf Grundlage des zuletzt eingelesenen Stands; berührt den Bus nicht. */
  projectProgramPlan: (id: string, full: boolean) => call<ProgramPlan>("project_program_plan", { id, full }),
  /** Programmiert das Gerät. `confirm` ist seine physikalische Adresse, als ausdrückliche Bestätigung. */
  projectProgram: (id: string, confirm: string, full: boolean) =>
    call<{ result: ProgramResult; view: DeviceView }>("project_program", { id, confirm, full }),
  /** Setzt einen Parameter (Wert in Katalogschreibweise) und liefert die neue Ansicht des Geraets. */
  projectSetParameter: (id: string, refId: string, value: string) => call<DeviceView>("project_set_parameter", { id, refId, value }),
};

// Dateiauswahl: in der Anwendung der Dialog des Betriebssystems. Im Browser gibt es keinen
// Zugriff auf Pfade; dort fragt eine einfache Eingabe danach (nur fuer Entwicklung und Tests).

export async function pickFolder(title: string): Promise<string | null> {
  if (!inTauri) return window.prompt(`${title} – Pfad:`) || null;
  const result = await open({ directory: true, multiple: false, title });
  return typeof result === "string" ? result : null;
}

export async function pickFile(title: string, extensions: string[]): Promise<string | null> {
  if (!inTauri) return window.prompt(`${title} – Pfad der Datei:`) || null;
  const result = await open({ multiple: false, title, filters: [{ name: title, extensions }] });
  return typeof result === "string" ? result : null;
}

export async function pickSaveFile(title: string, suggestion: string): Promise<string | null> {
  if (!inTauri) return window.prompt(`${title} – Pfad der Datei:`, suggestion) || null;
  return await save({ title, defaultPath: suggestion, filters: [{ name: "Projekt", extensions: ["json"] }] });
}

/** Rueckfrage mit Ja/Nein. */
export async function confirmAction(question: string, title: string): Promise<boolean> {
  if (!inTauri) return window.confirm(question);
  return await ask(question, { title, kind: "warning", okLabel: "Ja", cancelLabel: "Abbrechen" });
}

export function setWindowTitle(title: string) {
  document.title = title;
  if (inTauri) void getCurrentWindow().setTitle(title);
}
