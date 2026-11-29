// Datenformen der Sitzungsschicht (Rust: crates/api und crates/kern/src/view.rs).

export interface Sources {
  catalogs: string[];
  dumps: string | null;
  switches: string | null;
  /** Zuletzt geöffnetes Projekt. */
  project: string | null;
  /** KNXnet/IP-Schnittstelle zum Bus: IP-Adresse oder Name, wahlweise mit `:Port`. */
  gateway: string | null;
}

/** Plan einer Programmierung (Probelauf, ohne Bus). */
export interface ProgramPlan {
  address: string;
  source: string | null;
  full: boolean;
  steps: string[];
  bytes: number;
  changes: number;
}

/** Ergebnis einer Programmierung. */
export interface ProgramResult {
  address: string;
  bytes: number;
  seconds: number;
  /** Nachkontrolle bestanden: Gerät und Projekt stimmen überein, alles ist geladen. */
  verified: boolean;
  log: string | null;
  notes: string[];
}

/** Ergebnis des Einlesens eines Geräts vom Bus. */
export interface BusRead {
  file: string;
  address: string;
  mask: string;
  application: string;
  applicationName: string;
  bytes: number;
  seconds: number;
  repeats: number;
  notes: string[];
}

export interface Status {
  sources: Sources;
  applicationCount: number;
  masterVersion: number | null;
  language: string;
  error: string | null;
  /** Programmieren ist in dieser Sitzung freigegeben (Start mit `--programmieren`). */
  programming: boolean;
}

export interface DeviceEntry {
  file: string;
  address: string;
  time: string | null;
  applicationId: string;
  applicationName: string | null;
  error: string | null;
}

export interface AppInfo {
  id: string;
  name: string;
  manufacturerId: string;
  manufacturerName: string | null;
  maskVersion: string;
  maskName: string | null;
  managementModel: string | null;
  loadProcedureStyle: string;
  plugins: string[];
  secure: boolean;
  moduleCount: number;
  parameterCount: number;
  objectCount: number;
}

export interface ParamView {
  refIdx: number;
  id: string;
  label: string;
  control: "choice" | "checkbox" | "number" | "text" | "none" | "other";
  value: string;
  /** Bei Auswahlfeldern: alle Möglichkeiten in Anzeigereihenfolge. */
  options: string[];
  /** Zu jeder Möglichkeit der Wert, wie er zu setzen ist. */
  optionValues: string[];
  /** Stelle des aktuellen Werts in `options`. */
  selected: number | null;
  /** Aktueller Wert und Standardwert in Katalogschreibweise. */
  raw: string;
  defaultRaw: string;
  min: number | null;
  max: number | null;
  maxLength: number | null;
  /** Warum sich der Wert nicht ändern lässt; `null`, wenn er änderbar ist. */
  lock: string | null;
  default: string;
  suffix: string | null;
  readOnly: boolean;
  changed: boolean;
  projectOnly: boolean;
}

export type ViewNode =
  | { kind: "channel"; id: string; title: string; children: ViewNode[] }
  | { kind: "block"; id: string; title: string; inline: boolean; children: ViewNode[] }
  | ({ kind: "param" } & ParamView)
  | { kind: "separator"; text: string; uiHint: string | null };

/** Kommunikationsobjekt ohne Verknüpfungen. */
export interface ObjectInfo {
  number: number;
  name: string;
  function: string;
  sizeBits: number | null;
  datapointTypes: string[];
  communication: boolean;
  read: boolean;
  write: boolean;
  transmit: boolean;
  update: boolean;
  readOnInit: boolean;
  priority: string;
}

export interface GroupAddressUse extends ObjectInfo {
  deviceId: string;
  deviceAddress: string | null;
  deviceName: string;
  /** Erste Verknüpfung des Objekts: seine Hauptadresse. */
  sending: boolean;
}

export interface GroupAddressEntry {
  address: number;
  text: string;
  name: string;
  datapoint: string | null;
  description: string;
  uses: GroupAddressUse[];
  /** Verknüpfungen an Objekten, die gerade nicht aktiv sind. */
  hiddenLinks: number;
}

/** Ein Befund der Projektprüfung. */
export interface Finding {
  severity: "fehler" | "hinweis";
  kind: string;
  text: string;
  group: number | null;
  deviceId: string | null;
}

export interface DeviceItem {
  id: string;
  address: string | null;
  name: string;
  /** Das Applikationsprogramm liegt in den Katalogen vor. */
  known: boolean;
  hasApplication: boolean;
  readFromDevice: boolean;
  /** Seit dem Einlesen geändert: Projekt und Gerät stimmen nicht mehr überein. */
  modified: boolean;
}

export interface LineView {
  address: number;
  name: string;
  devices: DeviceItem[];
}

export interface AreaView {
  address: number;
  name: string;
  lines: LineView[];
}

export interface SpaceView {
  name: string;
  kind: string;
  spaces: SpaceView[];
  devices: DeviceItem[];
}

export interface GroupItem {
  address: number;
  text: string;
  name: string;
  datapoint: string | null;
  description: string;
  uses: number;
}

export interface RangeView {
  name: string;
  start: number;
  end: number;
  ranges: RangeView[];
  addresses: GroupItem[];
}

export interface ProjectOverview {
  name: string;
  path: string | null;
  dirty: boolean;
  areas: AreaView[];
  unassigned: DeviceItem[];
  spaces: SpaceView[];
  groupRanges: RangeView[];
  deviceCount: number;
  groupAddressCount: number;
  notes: string[];
}

export interface RemovedLink {
  number: number;
  name: string;
  groupAddresses: string[];
}

export interface LinkSuggestion {
  address: string;
  name: string;
  datapoint: string | null;
  /** Welche Adressen des Objekts ihre Beschreibung nennt. */
  because: string[];
}

export interface ObjectRow {
  number: number;
  name: string;
  function: string;
  sizeBits: number | null;
  datapointTypes: string[];
  communication: boolean;
  read: boolean;
  write: boolean;
  transmit: boolean;
  update: boolean;
  readOnInit: boolean;
  priority: string;
  groupAddresses: string[];
  /** Gruppenadressen, deren Beschreibung eine Adresse dieses Objekts nennt (noch nicht verknüpft). */
  suggestions: LinkSuggestion[];
  /** Verknüpfungen im zuletzt eingelesenen Gerät (erste = sendende); `null`: kein Vergleich möglich. */
  deviceAddresses: string[] | null;
}

export interface DeviceView {
  /** Kennung im Projekt; fehlt bei Katalogprodukten. */
  deviceId: string | null;
  name: string | null;
  description: string | null;
  readFromDevice: boolean;
  modified: boolean;
  /** Verknüpfungen an Objekten, die gerade nicht aktiv sind: im Projekt, aber nicht im Gerät. */
  dormantLinks: number;
  /** Objekte, die im Gerät verknüpft, im Projekt aber nicht aktiv sind. */
  removedLinks: RemovedLink[];
  application: AppInfo;
  address: string | null;
  parameters: ViewNode[];
  objects: ObjectRow[];
  groupAddressCount: number;
  notes: string[];
  unsupported: string | null;
}

export interface CatalogProduct {
  manufacturer: string;
  sections: string[];
  name: string;
  orderNumber: string;
  description: string | null;
  applications: string[];
  archive: string;
}

export interface CatalogManufacturer {
  id: string;
  name: string;
  products: CatalogProduct[];
}

export interface CatalogView {
  manufacturers: CatalogManufacturer[];
  unreadable: number;
}

/** Abgleich eines Geräts im Projekt mit seinem zuletzt eingelesenen Speicher. */
export interface CompareView {
  /** Abbild, mit dem verglichen wurde; `null`, wenn das Gerät noch nicht eingelesen wurde. */
  source: string | null;
  /** Dauerhafte Speicherbereiche: Anfangsadresse (hexadezimal) und Größe in Byte. */
  segments: { address: string; size: number }[];
  changes: CompareChange[];
  changedBytes: number;
  notes: string[];
}

export interface CompareChange {
  /** Speicheradresse des ersten abweichenden Bytes, hexadezimal. */
  address: string;
  /** Inhalt im Gerät und laut Projekt, hexadezimal mit Leerzeichen. */
  old: string;
  new: string;
  /** Was dort liegt: Tabellen und Parameter mit ihrer Seite. */
  what: string[];
}
