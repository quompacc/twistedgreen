<script lang="ts">
  import { onMount } from "svelte";
  import { api, confirmAction, pickFile, pickSaveFile, setWindowTitle } from "./lib/api";
  import DeviceGroups from "./lib/DeviceGroups.svelte";
  import EditableText from "./lib/EditableText.svelte";
  import GroupAddressView from "./lib/GroupAddressView.svelte";
  import Icon from "./lib/Icon.svelte";
  import MenuBar, { type Menu } from "./lib/MenuBar.svelte";
  import ObjectTable from "./lib/ObjectTable.svelte";
  import ParameterPane from "./lib/ParameterPane.svelte";
  import DeviceCompare from "./lib/DeviceCompare.svelte";
  import LinkDialog from "./lib/LinkDialog.svelte";
  import SuggestionsDialog from "./lib/SuggestionsDialog.svelte";
  import ProgramDialog from "./lib/ProgramDialog.svelte";
  import SourcesDialog from "./lib/SourcesDialog.svelte";
  import Splitter from "./lib/Splitter.svelte";
  import { recall, remember } from "./lib/resize";
  import Tree from "./lib/Tree.svelte";
  import { PRODUKT } from "./lib/produkt";
  import { applyTheme, loadTheme, type Theme } from "./lib/theme";
  import { allDevices, allGroups, targetKey, type Rename, type Target } from "./lib/tree";
  import type { CatalogView, CompareView, DeviceView, ObjectRow, ProgramPlan, Finding, GroupAddressEntry, ProjectOverview, Sources, Status, ViewNode } from "./lib/types";

  type Tab = "parameter" | "objekte" | "gruppen" | "abgleich";

  let status = $state<Status | null>(null);
  let project = $state<ProjectOverview | null>(null);
  let imageCount = $state(0);
  let catalog = $state<CatalogView | null>(null);
  let catalogLoading = $state(false);
  let selection = $state<Target | null>(null);
  let view = $state<DeviceView | null>(null);
  let groupView = $state<GroupAddressEntry | null>(null);
  // Abgleich des gewaehlten Geraets mit seinem eingelesenen Stand (oder warum es keinen gibt).
  let compare = $state<CompareView | null>(null);
  let compareError = $state<string | null>(null);
  // Objekt, fuer das gerade eine Gruppenadresse gewaehlt wird, und warum die letzte Wahl nicht ging.
  let linking = $state<ObjectRow | null>(null);
  let linkError = $state<string | null>(null);
  // Sammeldialog: alle Vorschlaege des gewaehlten Geraets.
  let showSuggestions = $state(false);
  let suggestionsError = $state<string | null>(null);
  let applyingSuggestions = $state(false);
  // Einlesen vom Bus: laeuft gerade, und was das letzte Mal herauskam.
  let reading = $state(false);
  let readResult = $state<{ ok: boolean; text: string } | null>(null);
  // Programmieren: der Plan, der gerade zur Bestaetigung gezeigt wird, und ob gerade geschrieben wird.
  let programPlan = $state<ProgramPlan | null>(null);
  let planning = $state(false);
  let programming = $state(false);
  // Ergebnis der Projektpruefung; `null`, solange nicht geprueft wurde.
  let findings = $state<Finding[] | null>(null);
  let checking = $state(false);
  let tab = $state<Tab>("parameter");
  let loading = $state(false);
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  // Fehlgeschlagene Aenderung (z. B. ungueltiger Datenpunkttyp); bleibt stehen, bis die naechste gelingt.
  let editError = $state<string | null>(null);
  let showSources = $state(false);
  let showAbout = $state(false);
  // Freischalten des Programmierens: Dialog offen, Risiko bestaetigt.
  let showUnlock = $state(false);
  let unlockConfirmed = $state(false);
  let applying = $state(false);
  let initialPage = $state(0);
  let onlyChanged = $state(false);
  let theme = $state<Theme>(loadTheme());
  // Breite der Seitenleiste: am Rand ziehbar, wird gemerkt.
  const SIDEBAR = 340;
  let sidebarWidth = $state(recall("seitenleiste.breite", SIDEBAR));
  let sidebarBase = SIDEBAR;
  let request = 0;

  const counts = $derived(view ? countParams(view.parameters) : { all: 0, changed: 0 });
  const linked = $derived(view ? view.objects.filter((o) => o.groupAddresses.length > 0).length : 0);
  /** Namen der Gruppenadressen laut Projekt, nach Adresse in Textform. */
  const groupNames = $derived<Record<string, string>>(
    project ? Object.fromEntries(allGroups(project).map((g) => [g.text, g.name])) : {},
  );

  $effect(() => {
    setWindowTitle(project ? `${project.name}${project.dirty ? " *" : ""} – ${PRODUKT.name}` : `${PRODUKT.name} – Inbetriebnahme für KNX`);
  });

  function countParams(nodes: ViewNode[]): { all: number; changed: number } {
    let all = 0;
    let changed = 0;
    for (const n of nodes) {
      if (n.kind === "param") {
        // Hinweistexte ohne Wert zaehlen nicht als Parameter.
        if (n.control !== "none") all += 1;
        if (n.changed) changed += 1;
      } else if (n.kind !== "separator") {
        const inner = countParams(n.children);
        all += inner.all;
        changed += inner.changed;
      }
    }
    return { all, changed };
  }

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  async function select(target: Target, keepTab = false) {
    const mine = ++request;
    selection = target;
    error = null;
    view = null;
    groupView = null;
    compare = null;
    compareError = null;
    readResult = null;
    if (!keepTab) {
      tab = "parameter";
      initialPage = 0;
    }
    loading = true;
    try {
      if (target.type === "group") {
        const result = await api.projectGroup(target.group.address);
        if (mine === request) groupView = result;
      } else {
        const result =
          target.type === "device" ? await api.projectDevice(target.device.id) : await api.product(target.product.applications[0]);
        if (mine === request) view = result;
        if (mine === request && target.type === "device" && !result.unsupported) void loadCompare(target.device.id, mine);
      }
    } catch (e) {
      if (mine === request) error = message(e);
    } finally {
      if (mine === request) loading = false;
    }
  }

  /** Berechnet den Abgleich neu; ein Fehler steht im Reiter, nicht als Meldung ueber allem. */
  async function loadCompare(id: string, mine = request) {
    try {
      const result = await api.projectCompare(id);
      if (mine === request) [compare, compareError] = [result, null];
    } catch (e) {
      if (mine === request) [compare, compareError] = [null, message(e)];
    }
  }

  const findingKinds = $derived.by(() => {
    const kinds = new Map<string, Finding[]>();
    for (const f of findings ?? []) kinds.set(f.kind, [...(kinds.get(f.kind) ?? []), f]);
    return [...kinds.entries()];
  });

  async function checkProject() {
    clearSelection();
    checking = true;
    try {
      findings = await api.projectCheck();
    } catch (e) {
      error = message(e);
    } finally {
      checking = false;
    }
  }

  function openFinding(f: Finding) {
    if (!project) return;
    if (f.group !== null) {
      const group = allGroups(project).find((g) => g.address === f.group);
      if (group) select({ type: "group", group });
    } else if (f.deviceId) {
      const device = allDevices(project).find((d) => d.id === f.deviceId);
      if (device) select({ type: "device", device });
    }
  }

  function openGroup(text: string) {
    const group = project && allGroups(project).find((g) => g.text === text);
    if (group) select({ type: "group", group });
  }

  function openDevice(id: string) {
    const device = project && allDevices(project).find((d) => d.id === id);
    if (device) {
      tab = "objekte";
      select({ type: "device", device }, true);
    }
  }

  async function loadCatalog() {
    if (catalog || catalogLoading) return;
    catalogLoading = true;
    try {
      catalog = await api.catalog();
    } catch (e) {
      error = message(e);
    } finally {
      catalogLoading = false;
    }
  }

  function clearSelection() {
    request++;
    selection = null;
    view = null;
    groupView = null;
    error = null;
    loading = false;
  }

  function openUnlock() {
    unlockConfirmed = false;
    showUnlock = true;
  }

  async function unlockProgramming() {
    status = await api.setProgramming(true);
    showUnlock = false;
  }

  async function lockProgramming() {
    status = await api.setProgramming(false);
  }

  async function reload() {
    status = await api.status();
    catalog = null;
    [project, imageCount] = await Promise.all([api.project(), api.images().then((l) => l.length, () => 0)]);
  }

  /** Liest das Projekt neu und gleicht die Auswahl mit dem neuen Stand ab. */
  async function refreshProject() {
    project = await api.project();
    if (!project || !selection) return;
    if (selection.type === "device") {
      const id = selection.device.id;
      const device = allDevices(project).find((d) => d.id === id);
      if (device) selection = { type: "device", device };
    } else if (selection.type === "group") {
      const address = selection.group.address;
      const group = allGroups(project).find((g) => g.address === address);
      if (group) {
        selection = { type: "group", group };
        groupView = await api.projectGroup(address);
      }
    }
  }

  /** Fuehrt eine Aenderung aus (Umbenennen, Typ setzen) und zeigt danach den neuen Stand. */
  async function change(action: () => Promise<unknown>) {
    try {
      await action();
      editError = null;
      await refreshProject();
    } catch (e) {
      editError = message(e);
    }
  }

  /**
   * Aendert das gewaehlte Geraet (Parameter, Verknuepfungen). Die Antwort des Kerns ist die neue
   * Ansicht samt allen Folgen. Liefert, ob es gelungen ist; `report` nimmt die Fehlermeldung.
   */
  async function changeDevice(action: (id: string) => Promise<DeviceView>, report: (text: string | null) => void = (t) => (editError = t)): Promise<boolean> {
    if (selection?.type !== "device") return false;
    const id = selection.device.id;
    try {
      const result = await action(id);
      report(null);
      if (selection?.type === "device" && selection.device.id === id) view = result;
      await Promise.all([refreshProject(), loadCompare(id)]);
      return true;
    } catch (e) {
      report(message(e));
      return false;
    }
  }

  const setParameter = (refId: string, value: string) => changeDevice((id) => api.projectSetParameter(id, refId, value));

  /** Gruppenadresse in Textform ("1/2/3") als Zahl. */
  function groupNumber(text: string): number {
    const [main, middle, sub] = text.split("/").map(Number);
    return (main << 11) | (middle << 8) | sub;
  }

  async function link(address: number, name: string | null, sending: boolean) {
    const object = linking;
    if (!object) return;
    if (await changeDevice((id) => api.projectLink(id, object.number, address, name, sending), (t) => (linkError = t))) linking = null;
  }

  /** Liest das gewaehlte Geraet vom Bus und gleicht das Projekt mit dem neuen Stand ab. */
  async function readFromBus() {
    if (selection?.type !== "device" || reading) return;
    const id = selection.device.id;
    reading = true;
    readResult = null;
    try {
      const { read, view: result } = await api.projectBusRead(id);
      if (selection?.type === "device" && selection.device.id === id) {
        view = result;
        const notes = read.notes.length ? ` Hinweise: ${read.notes.join(" ")}` : "";
        readResult = { ok: true, text: `Eingelesen: ${read.bytes.toLocaleString("de-DE")} Byte in ${Math.round(read.seconds)} s, abgelegt als ${read.file}.${notes}` };
      }
      imageCount += 1;
      await Promise.all([refreshProject(), loadCompare(id)]);
    } catch (e) {
      if (selection?.type === "device" && selection.device.id === id) readResult = { ok: false, text: message(e) };
    } finally {
      reading = false;
    }
  }

  /** Holt den Plan der Programmierung (beruehrt den Bus nicht) und zeigt ihn zur Bestaetigung. */
  async function planProgram(full: boolean) {
    if (selection?.type !== "device") return;
    planning = true;
    try {
      programPlan = await api.projectProgramPlan(selection.device.id, full);
      readResult = null;
    } catch (e) {
      programPlan = null;
      readResult = { ok: false, text: message(e) };
    } finally {
      planning = false;
    }
  }

  /** Programmiert das gewaehlte Geraet. Aufgerufen nur aus dem Bestaetigungsdialog. */
  async function program() {
    const plan = programPlan;
    if (selection?.type !== "device" || !plan || programming) return;
    const id = selection.device.id;
    programPlan = null;
    programming = true;
    readResult = null;
    try {
      const { result, view: after } = await api.projectProgram(id, plan.address, plan.full);
      if (selection?.type === "device" && selection.device.id === id) {
        view = after;
        const notes = result.notes.length ? ` ${result.notes.join(" ")}` : "";
        readResult = result.verified
          ? { ok: true, text: `Programmiert und geprüft: ${result.bytes.toLocaleString("de-DE")} Byte in ${Math.round(result.seconds)} s.${notes}` }
          : { ok: false, text: `Programmiert, aber die Nachkontrolle ist nicht bestanden.${notes}` };
      }
    } catch (e) {
      if (selection?.type === "device" && selection.device.id === id) readResult = { ok: false, text: message(e) };
    } finally {
      programming = false;
      // Auch nach einem Abbruch zeigen, was jetzt gilt.
      await Promise.all([refreshProject(), loadCompare(id)]);
      imageCount = await api.images().then((l) => l.length, () => imageCount);
    }
  }

  async function applySuggestions(links: { object: number; address: string }[]) {
    applyingSuggestions = true;
    const ok = await changeDevice(
      (id) => api.projectLinkMany(id, links.map((l) => ({ object: l.object, address: groupNumber(l.address) }))),
      (t) => (suggestionsError = t),
    );
    applyingSuggestions = false;
    if (ok) showSuggestions = false;
  }

  async function removeDormantLinks() {
    const n = view?.dormantLinks ?? 0;
    if (await confirmAction(`${n} ruhende ${n === 1 ? "Verknüpfung" : "Verknüpfungen"} endgültig aus dem Projekt entfernen?`, "Verknüpfungen entfernen")) {
      await changeDevice((id) => api.projectRemoveDormantLinks(id));
    }
  }

  async function deleteGroup(address: number) {
    try {
      await api.projectDeleteGroup(address);
      editError = null;
      selection = null;
      groupView = null;
      await refreshProject();
    } catch (e) {
      editError = message(e);
    }
  }

  function rename(what: Rename, name: string) {
    if (what.kind === "device") change(() => api.projectUpdateDevice(what.id, { name }));
    else if (what.kind === "group") change(() => api.projectUpdateGroup(what.address, { name }));
    else if (what.kind === "range") change(() => api.projectRenameRange(what.start, what.end, name));
    else if (what.kind === "area") change(() => api.projectRenameTopology(what.area, null, name));
    else change(() => api.projectRenameTopology(what.area, what.line, name));
  }

  async function importNames(kind: "groups" | "devices") {
    const path = await pickFile(kind === "groups" ? "Gruppenadressen (CSV)" : "Geräte (CSV)", ["csv", "txt"]);
    if (!path) return;
    await projectAction("Namen werden übernommen …", () =>
      kind === "groups" ? api.projectImportGroupNames(path) : api.projectImportDeviceNames(path),
    );
  }

  /** Fuehrt eine Aktion am Projekt aus und liest danach den Stand neu. */
  async function projectAction(label: string, action: () => Promise<unknown>, keepSelection = false) {
    busy = label;
    error = null;
    try {
      await action();
      if (!keepSelection) {
        clearSelection();
        findings = null;
      }
      project = await api.project();
    } catch (e) {
      error = message(e);
    } finally {
      busy = null;
    }
  }

  /** Vor dem Ersetzen eines Projekts mit ungespeicherten Aenderungen nachfragen. */
  async function mayReplace(): Promise<boolean> {
    if (!project?.dirty) return true;
    return confirmAction(
      `Das Projekt „${project.name}“ hat ungespeicherte Änderungen. Sie gehen verloren. Trotzdem fortfahren?`,
      "Ungespeicherte Änderungen",
    );
  }

  async function importEts() {
    if (!(await mayReplace())) return;
    const path = await pickFile("ETS-Projekt", ["knxproj"]);
    if (path) await projectAction("ETS-Projekt wird eingelesen …", () => api.projectImportEts(path));
  }

  async function newFromImages() {
    if (!(await mayReplace())) return;
    await projectAction("Geräte werden übernommen …", async () => {
      await api.projectNew("Neues Projekt");
      await api.projectApplyImages();
    });
  }

  async function applyImages() {
    const ok = await confirmAction(
      "Für jedes eingelesene Gerät werden Parameter und Verknüpfungen im Projekt durch den Stand des Geräts ersetzt. Fortfahren?",
      "Gerätestände übernehmen",
    );
    if (ok) await projectAction("Gerätestände werden übernommen …", () => api.projectApplyImages());
  }

  async function openProject() {
    if (!(await mayReplace())) return;
    const path = await pickFile("Projekt", ["json"]);
    if (path) await projectAction("Projekt wird geöffnet …", () => api.projectOpen(path));
  }

  async function saveProject(askForPath: boolean) {
    if (!project) return;
    let path: string | null = null;
    if (askForPath || !project.path) {
      const suggestion = project.path ?? `${project.name.replace(/[^\p{L}\p{N}_-]+/gu, "_")}.projekt.json`;
      path = await pickSaveFile("Projekt speichern", suggestion);
      if (!path) return;
    }
    await projectAction("Projekt wird gespeichert …", () => api.projectSave(path), true);
  }

  async function closeProject() {
    if (!(await mayReplace())) return;
    await projectAction("Projekt wird geschlossen …", () => api.projectClose());
  }

  async function refresh() {
    clearSelection();
    try {
      // Dieselben Quellen noch einmal setzen liest die Kataloge neu ein.
      if (status) status = await api.setSources(status.sources);
      await reload();
    } catch (e) {
      error = message(e);
    }
  }

  async function applySources(sources: Sources) {
    applying = true;
    try {
      status = await api.setSources(sources);
      clearSelection();
      showSources = false;
      await reload();
    } catch (e) {
      error = message(e);
    } finally {
      applying = false;
    }
  }

  function setTheme(next: Theme) {
    theme = next;
    applyTheme(next);
  }

  const menus = $derived<Menu[]>([
    {
      label: "Projekt",
      items: [
        { label: "ETS-Projekt importieren …", action: importEts },
        { label: "Neues Projekt aus eingelesenen Geräten", action: newFromImages, disabled: imageCount === 0 },
        { label: "Öffnen …", action: openProject, separator: true },
        { label: "Speichern", action: () => saveProject(false), disabled: !project },
        { label: "Speichern unter …", action: () => saveProject(true), disabled: !project },
        { label: "Schließen", action: closeProject, disabled: !project },
        {
          label: `Gerätestände aus ${imageCount} Abbildern übernehmen`,
          action: applyImages,
          disabled: !project || imageCount === 0,
          separator: true,
        },
        {
          label: "Gruppenadressen aus CSV übernehmen (anlegen und benennen) …",
          action: () => importNames("groups"),
          disabled: !project,
        },
        {
          label: "Namen und Räume der Geräte aus CSV übernehmen …",
          action: () => importNames("devices"),
          disabled: !project,
        },
        { label: "Projekt prüfen", action: checkProject, disabled: !project, separator: true },
        { label: "Datenquellen …", action: () => (showSources = true), separator: true },
        { label: "Kataloge neu einlesen", action: refresh },
        status?.programming
          ? { label: "Programmieren sperren", action: lockProgramming, separator: true }
          : { label: "Programmieren freischalten …", action: openUnlock, separator: true },
      ],
    },
    {
      label: "Ansicht",
      items: [
        { label: "Projektübersicht", action: clearSelection, disabled: !project },
        { label: "Nur geänderte Parameter", checked: onlyChanged, action: () => (onlyChanged = !onlyChanged), separator: true },
        { label: "Darstellung nach System", checked: theme === "system", action: () => setTheme("system"), separator: true },
        { label: "Helle Darstellung", checked: theme === "light", action: () => setTheme("light") },
        { label: "Dunkle Darstellung", checked: theme === "dark", action: () => setTheme("dark") },
      ],
    },
    { label: "Hilfe", items: [{ label: `Über ${PRODUKT.name}`, action: () => (showAbout = true) }] },
  ]);

  onMount(async () => {
    applyTheme(theme);
    try {
      await reload();
    } catch (e) {
      error = message(e);
      return;
    }
    // Einsprung fuer Entwicklung und Tests, z. B. #geraet=1.1.7&tab=objekte&seite=2,
    // #ga=0/1/1, #produkt=<Applikation>, #thema=dark, #geaendert=1
    const hash = new URLSearchParams(location.hash.slice(1));
    if (hash.get("geaendert") === "1") onlyChanged = true;
    const wantedTab = hash.get("tab");
    const wanted = hash.get("geraet") ?? (await api.startDevice());
    const product = hash.get("produkt");
    const ga = hash.get("ga");
    if (wanted && project) {
      const device = allDevices(project).find((d) => d.id === wanted || d.address === wanted);
      if (device) {
        if (wantedTab === "objekte" || wantedTab === "gruppen" || wantedTab === "abgleich") tab = wantedTab;
        await select({ type: "device", device }, true);
        initialPage = Number(hash.get("seite") ?? 0);
      }
    } else if (ga) {
      openGroup(ga);
    } else if (product) {
      await loadCatalog();
      for (const manufacturer of catalog?.manufacturers ?? []) {
        const p = manufacturer.products.find((x) => x.applications.includes(product));
        if (p) {
          await select({ type: "product", product: p, manufacturer });
          break;
        }
      }
    }
  });
</script>

<div class="app" style:--sidebar="{sidebarWidth}px">
  <div class="menurow">
    <MenuBar {menus} />
  </div>

  <div class="toolbar">
    <button class="tool" onclick={openProject}><Icon name="sources" size={18} /> Öffnen</button>
    <button class="tool" onclick={() => saveProject(false)} disabled={!project?.dirty} title={project?.path ?? "Projekt speichern"}>
      <Icon name="save" size={18} /> Speichern
    </button>
    <span class="divider"></span>
    <button class="tool" onclick={checkProject} disabled={!project || checking}><Icon name="check" size={18} /> Projekt prüfen</button>
    <span class="divider"></span>
    <button class="tool" onclick={() => (showSources = true)}><Icon name="catalog" size={18} /> Datenquellen</button>
    <span class="divider"></span>
    <button class="tool" class:pressed={onlyChanged} aria-pressed={onlyChanged} onclick={() => (onlyChanged = !onlyChanged)} title="Nur Parameter zeigen, die vom Standard abweichen">
      <Icon name="filter" size={18} /> Nur geänderte
    </button>
    <span class="grow"></span>
    {#if busy}<span class="busy">{busy}</span>{/if}
    <button
      class="tool icon"
      onclick={() => setTheme(theme === "system" ? "light" : theme === "light" ? "dark" : "system")}
      title={theme === "system" ? "Darstellung: nach System" : theme === "light" ? "Darstellung: hell" : "Darstellung: dunkel"}
    >
      <Icon name={theme === "system" ? "system" : theme === "light" ? "sun" : "moon"} size={18} />
    </button>
  </div>

  <Tree {project} {catalog} {catalogLoading} selected={selection ? targetKey(selection) : null} onselect={(t) => select(t)} oncatalog={loadCatalog} onrename={rename} />

  <Splitter
    axis="x"
    label="Breite der Seitenleiste"
    onstart={() => (sidebarBase = sidebarWidth)}
    onmove={(delta) => (sidebarWidth = Math.min(800, Math.max(200, Math.round(sidebarBase + delta))))}
    onend={() => remember("seitenleiste.breite", sidebarWidth)}
    onreset={() => {
      sidebarWidth = SIDEBAR;
      remember("seitenleiste.breite", null);
    }}
  />

  <main class="main">
    {#if editError}
      <div class="notice edit-error" role="alert">
        <span>{editError}</span>
        <button class="btn" onclick={() => (editError = null)}>Schließen</button>
      </div>
    {/if}
    {#if status && status.sources.catalogs.length === 0}
      <div class="welcome">
        <h1>Noch keine Kataloge gewählt</h1>
        <p>
          {PRODUKT.name} liest die Produktdatenbanken der Hersteller (<span class="mono">.knxprod</span>). Wähle einen Ordner,
          in dem sie liegen.
        </p>
        <button class="btn primary" onclick={() => (showSources = true)}>Datenquellen wählen</button>
      </div>
    {:else if status?.error}
      <div class="welcome">
        <h1>Die Kataloge lassen sich nicht lesen</h1>
        <p>{status.error}</p>
        <button class="btn primary" onclick={() => (showSources = true)}>Datenquellen prüfen</button>
      </div>
    {:else if !selection && !project}
      <div class="welcome">
        <h1>Kein Projekt geöffnet</h1>
        <p>
          Ein Projekt hält fest, welche Geräte es gibt, wie sie eingestellt und verknüpft sind und wie Adressen und Räume
          heißen. Am einfachsten beginnst du mit deinem vorhandenen ETS-Projekt.
        </p>
        <div class="choices">
          <button class="btn primary" onclick={importEts}>ETS-Projekt importieren …</button>
          <button class="btn" onclick={openProject}>Projekt öffnen …</button>
          <button class="btn" onclick={newFromImages} disabled={imageCount === 0} title={imageCount === 0 ? "Dafür muss bei den Datenquellen ein Ordner mit Geräteabbildern gewählt sein." : ""}>
            Neu aus {imageCount} eingelesenen Geräten
          </button>
        </div>
        {#if error}<p class="bad">{error}</p>{/if}
      </div>
    {:else if !selection && project}
      <div class="overview">
        <h1><EditableText value={project.name} label="Name des Projekts" onsave={(name) => change(() => api.projectRename(name))} /></h1>
        <p class="path">
          {#if project.path}<span class="mono">{project.path}</span>{:else}Noch nicht gespeichert{/if}
          {#if project.dirty}<span class="badge changed">ungespeicherte Änderungen</span>{/if}
        </p>
        <div class="numbers">
          <div><strong>{project.deviceCount}</strong> Geräte</div>
          <div><strong>{allDevices(project).filter((d) => d.readFromDevice).length}</strong> davon aus dem Gerät gelesen</div>
          <div><strong>{project.groupAddressCount}</strong> Gruppenadressen</div>
          <div><strong>{allGroups(project).filter((g) => g.name).length}</strong> davon mit Namen</div>
        </div>
        {#if allDevices(project).some((d) => d.hasApplication && !d.known)}
          <div class="notice">
            Bei {allDevices(project).filter((d) => d.hasApplication && !d.known).length} Geräten fehlt der Katalog des Herstellers. Sie
            stehen im Baum abgeschwächt. Füge die Kataloge bei den Datenquellen hinzu, dann lassen sich ihre Parameter zeigen.
          </div>
        {/if}
        {#if error}<div class="notice">{error}</div>{/if}
        {#if checking}
          <p class="hint">Projekt wird geprüft …</p>
        {:else if findings}
          <h2>Prüfung</h2>
          {#if findings.length === 0}
            <p class="fine"><Icon name="check" size={16} /> Keine Widersprüche gefunden.</p>
          {:else}
            <p class="hint first">
              {findings.length} {findings.length === 1 ? "Befund" : "Befunde"}. Ein Klick auf eine Zeile öffnet die betroffene Adresse oder das
              Gerät.
            </p>
            {#each findingKinds as [kind, list]}
              <h3>{kind} ({list.length})</h3>
              <ul class="findings">
                {#each list as f}
                  <li>
                    <button class:error={f.severity === "fehler"} onclick={() => openFinding(f)} disabled={f.group === null && !f.deviceId}>{f.text}</button>
                  </li>
                {/each}
              </ul>
            {/each}
          {/if}
        {/if}
        {#if project.notes.length > 0}
          <h2>Hinweise</h2>
          <ul class="notes">
            {#each project.notes as note}
              <li>{note}</li>
            {/each}
          </ul>
        {/if}
        <p class="hint">
          Links stehen die Geräte nach Linien{project.spaces.length > 0 ? ", die Gebäudestruktur" : ""} und die Gruppenadressen. Ein Klick
          zeigt die Einzelheiten.
        </p>
      </div>
    {:else if selection?.type === "group"}
      {#if groupView}
        <GroupAddressView
          group={groupView}
          ondevice={openDevice}
          ondelete={() => groupView && deleteGroup(groupView.address)}
          onupdate={(fields) => {
            const address = groupView!.address;
            change(() => api.projectUpdateGroup(address, fields));
          }}
        />
      {:else}
        <div class="welcome"><p>{error ?? "Wird gelesen …"}</p></div>
      {/if}
    {:else if selection}
      <header class="device">
        <div class="emblem"><Icon name={selection.type === "device" ? "device" : "product"} size={28} /></div>
        <div class="about">
          <h1>
            {#if selection.type === "device"}
              {@const id = selection.device.id}
              <EditableText value={selection.device.name} label="Name des Geräts" placeholder="ohne Namen" onsave={(name) => change(() => api.projectUpdateDevice(id, { name }))} />
            {:else}
              {selection.product.name || selection.product.orderNumber}
            {/if}
          </h1>
          <div class="facts">
            <span>{view?.application.manufacturerName ?? (selection.type === "product" ? selection.manufacturer.name : "")}</span>
            {#if selection.type === "device"}
              <span>Physikalische Adresse: <span class="mono">{selection.device.address ?? "nicht vergeben"}</span></span>
            {:else if selection.product.orderNumber}
              <span>Bestellnummer: {selection.product.orderNumber}</span>
            {/if}
            {#if view}
              <span title={view.application.id}>Applikation: {view.application.name}</span>
              <span title="Maskenversion: das Systemprofil des Geräts. Es bestimmt, wie das Gerät geladen wird.">
                Maske {view.application.maskName ?? view.application.maskVersion}{view.application.managementModel ? ` (${view.application.managementModel})` : ""}
              </span>
            {/if}
          </div>
        </div>
        <div class="badges">
          {#if selection.type === "device"}
            {#if selection.device.readFromDevice && (view?.modified ?? selection.device.modified)}
              <span class="badge changed" title="Das Projekt weicht vom eingelesenen Stand ab. Die Änderungen stehen noch nicht im Gerät.">Seit dem Einlesen geändert</span>
            {:else if selection.device.readFromDevice}
              <span class="badge ok" title="Parameter und Verknüpfungen stammen aus dem Speicherabbild des Geräts."><Icon name="check" size={13} /> Aus Gerät gelesen</span>
            {:else}
              <span class="badge" title="Der Stand stammt aus dem Projekt und ist nicht mit dem Gerät abgeglichen.">Stand laut Projekt</span>
            {/if}
          {:else}
            <span class="badge" title="Die Werte sind die Standardwerte des Katalogs.">Auslieferungszustand</span>
          {/if}
          {#if view && counts.changed > 0}
            <span class="badge changed" title="Parameter, die vom Standard des Katalogs abweichen">{counts.changed} Änderungen</span>
          {/if}
          {#if view?.application.plugins.length}
            <span class="badge warn" title="Dieses Gerät verlangt in der ETS eine Erweiterung des Herstellers ({view.application.plugins.join(', ')}). Funktionen, die nur dort liegen, kann dieses Werkzeug nicht bieten.">Hersteller-Plug-in</span>
          {/if}
          {#if view?.application.secure}<span class="badge accent">KNX Secure</span>{/if}
        </div>
      </header>

      {#if view?.description}
        <div class="description">{view.description}</div>
      {/if}
      {#if view}
        {#each view.notes as note}
          <div class="notice">{note}</div>
        {/each}
        {#if view.dormantLinks > 0}
          <div class="notice with-action">
            <span>
              {view.dormantLinks} {view.dormantLinks === 1 ? "Verknüpfung ruht" : "Verknüpfungen ruhen"}: Sie {view.dormantLinks === 1 ? "hängt" : "hängen"} an
              {view.dormantLinks === 1 ? "einem Objekt, das" : "Objekten, die"} bei den aktuellen Parametern nicht aktiv {view.dormantLinks === 1 ? "ist" : "sind"}. Sie
              {view.dormantLinks === 1 ? "bleibt" : "bleiben"} im Projekt und {view.dormantLinks === 1 ? "gilt" : "gelten"} wieder, sobald {view.dormantLinks === 1 ? "das Objekt" : "die Objekte"} zurückkommen.
            </span>
            <button class="btn" onclick={removeDormantLinks}>Entfernen</button>
          </div>
        {/if}
      {/if}

      {#if view && !view.unsupported}
        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={tab === "parameter"} class:active={tab === "parameter"} onclick={() => (tab = "parameter")}>Parameter</button>
          <button role="tab" aria-selected={tab === "objekte"} class:active={tab === "objekte"} onclick={() => (tab = "objekte")}>
            Kommunikationsobjekte ({view.objects.length})
          </button>
          {#if selection.type === "device"}
            <button role="tab" aria-selected={tab === "gruppen"} class:active={tab === "gruppen"} onclick={() => (tab = "gruppen")}>
              Gruppenadressen ({view.groupAddressCount})
            </button>
            <button role="tab" aria-selected={tab === "abgleich"} class:active={tab === "abgleich"} onclick={() => (tab = "abgleich")} title="Projekt gegen den eingelesenen Stand des Geräts">
              Abgleich{compare && compare.changes.length > 0 ? ` (${compare.changes.length})` : ""}
            </button>
          {/if}
        </div>
      {/if}

      <section class="body">
        {#if loading}
          <div class="welcome"><p>Wird gelesen …</p></div>
        {:else if error}
          <div class="welcome">
            <h1>Keine Parameter</h1>
            <p>{error}</p>
          </div>
        {:else if view?.unsupported}
          <div class="welcome">
            <h1>Noch nicht darstellbar</h1>
            <p>{view.unsupported}</p>
            <p>
              {view.application.moduleCount} {view.application.moduleCount === 1 ? "Modul" : "Module"}, {view.application.parameterCount}
              Parameter, {view.application.objectCount} Kommunikationsobjekte im Katalog.
            </p>
          </div>
        {:else if view}
          {#if tab === "parameter"}
            {#key targetKey(selection)}
              <ParameterPane nodes={view.parameters} {initialPage} {onlyChanged} onchange={selection.type === "device" ? setParameter : undefined} />
            {/key}
          {:else if tab === "abgleich" && selection.type === "device"}
            <DeviceCompare
              {compare}
              error={compareError}
              gateway={status?.sources.gateway ?? null}
              {reading}
              {readResult}
              onread={readFromBus}
              mayProgram={status?.programming ?? false}
              {programming}
              onprogram={() => planProgram(false)}
            />
          {:else if tab === "objekte" || selection.type !== "device"}
            {#if selection.type === "device"}
              <ObjectTable
                objects={view.objects}
                removed={view.removedLinks}
                device
                names={groupNames}
                ongroup={openGroup}
                onadd={(o) => {
                  linkError = null;
                  linking = o;
                }}
                onunlink={(o, g) => changeDevice((id) => api.projectUnlink(id, o.number, groupNumber(g)))}
                onsending={(o, g) => changeDevice((id) => api.projectSetSending(id, o.number, groupNumber(g)))}
                onsuggestions={() => {
                  suggestionsError = null;
                  showSuggestions = true;
                }}
              />
            {:else}
              <ObjectTable objects={view.objects} device={false} names={groupNames} ongroup={openGroup} />
            {/if}
          {:else}
            <DeviceGroups objects={view.objects} names={groupNames} ongroup={openGroup} />
          {/if}
        {/if}
      </section>
    {/if}
  </main>

  <footer class="statusbar">
    <span class="left">
      {#if selection?.type === "group" && groupView}
        <Icon name="group" size={15} /> Gruppenadresse {groupView.text} · {groupView.uses.length} Objekte
      {:else if view && !view.unsupported}
        <Icon name="list" size={15} />
        {counts.all} Parameter sichtbar · {counts.changed} geändert · {view.objects.length} Objekte aktiv{selection?.type === "device" ? `, ${linked} verknüpft` : ""}
      {/if}
    </span>
    <span class="right">
      {#if status?.programming}<span class="unlocked" title="Programmieren ist für diese Sitzung freigeschaltet (Menü Projekt › Programmieren sperren)">Programmieren freigeschaltet</span> · {/if}
      {#if project}{project.deviceCount} Geräte · {project.groupAddressCount} Gruppenadressen · {/if}{#if status}{status.applicationCount} Applikationen im Katalog{status.masterVersion ? ` · Stammdaten ${status.masterVersion}` : ""}{/if}
    </span>
  </footer>
</div>

{#if showSources && status}
  <SourcesDialog sources={status.sources} busy={applying} onapply={applySources} onclose={() => (showSources = false)} />
{/if}

{#if showSuggestions && view && selection?.type === "device"}
  <SuggestionsDialog
    objects={view.objects}
    error={suggestionsError}
    busy={applyingSuggestions}
    onapply={applySuggestions}
    onclose={() => (showSuggestions = false)}
  />
{/if}

{#if linking && project}
  <LinkDialog object={linking} groups={allGroups(project)} error={linkError} onlink={link} onclose={() => (linking = null)} />
{/if}

{#if programPlan && selection?.type === "device"}
  <ProgramDialog plan={programPlan} busy={planning} name={view?.name || selection.device.name} onfull={planProgram} onconfirm={program} onclose={() => (programPlan = null)} />
{/if}

{#if showUnlock}
  <div class="backdrop" role="presentation" onclick={() => (showUnlock = false)}></div>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Programmieren freischalten">
    <h2>Programmieren freischalten</h2>
    <p>Programmieren schreibt in den Speicher echter Geräte. Ein Fehler kann ein Gerät außer Betrieb setzen, bis es neu programmiert ist.</p>
    <ul class="small">
      <li>Bisher nur an einer Anlage mit Geräten von MDT getestet (Masken 0701 und 0705).</li>
      <li>Vor jedem Schreiben zeigt {PRODUKT.name} den Probelauf; geschrieben wird erst mit dem Knopf „… jetzt programmieren“.</li>
      <li>Die Freischaltung gilt nur bis zum Schließen der Anwendung.</li>
    </ul>
    <label class="confirm"><input type="checkbox" bind:checked={unlockConfirmed} /> Ich habe das gelesen und programmiere auf eigenes Risiko.</label>
    <div class="end">
      <button class="btn" onclick={() => (showUnlock = false)}>Abbrechen</button>
      <button class="btn primary" disabled={!unlockConfirmed} onclick={unlockProgramming}>Freischalten</button>
    </div>
  </div>
{/if}

{#if showAbout}
  <div class="backdrop" role="presentation" onclick={() => (showAbout = false)}></div>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Über {PRODUKT.name}">
    <h2>{PRODUKT.name}</h2>
    <p>{PRODUKT.untertitel}</p>
    <p class="small">Version {PRODUKT.version} · Vorabversion: Projekt bearbeiten, Geräte einlesen und abgleichen. Programmieren erst nach ausdrücklicher Freischaltung (Menü Projekt).</p>
    <p class="small">{PRODUKT.hinweis}</p>
    <div class="end"><button class="btn primary" onclick={() => (showAbout = false)}>Schließen</button></div>
  </div>
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: var(--sidebar) 7px minmax(0, 1fr);
    grid-template-rows: auto auto minmax(0, 1fr) auto;
    height: 100%;
    background: var(--panel);
  }
  .menurow {
    grid-column: 1 / -1;
    padding: 2px 8px 0;
    border-bottom: 1px solid var(--line);
    background: var(--panel-2);
  }
  .toolbar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--line);
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    border: 1px solid transparent;
    border-radius: 5px;
    background: none;
    padding: 5px 10px;
  }
  .tool:hover:not(:disabled) {
    background: var(--hover);
  }
  .tool:disabled {
    color: var(--faint);
    cursor: default;
  }
  .tool.pressed {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .tool.icon {
    padding: 5px 7px;
    margin-left: 8px;
    border-color: var(--line-strong);
  }
  .divider {
    width: 1px;
    height: 22px;
    margin: 0 8px;
    background: var(--line-strong);
  }
  .grow {
    flex: 1;
  }
  .busy {
    margin-right: 12px;
    color: var(--muted);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .device {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 14px 24px 12px;
  }
  .emblem {
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--band);
    flex: none;
  }
  .unlocked {
    color: var(--warn-text);
    font-weight: 600;
  }
  .confirm {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 12px 0 4px;
  }
  .about {
    flex: 1;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 650;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    margin-top: 3px;
    color: var(--muted);
  }
  .facts span:empty {
    display: none;
  }
  .facts > span + span::before {
    content: "|";
    margin: 0 12px;
    color: var(--line-strong);
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
  .badges .badge {
    padding: 3px 11px;
    font-size: 12.5px;
  }
  .description {
    margin: 0 24px 10px;
    color: var(--muted);
    white-space: pre-wrap;
  }
  .edit-error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-top: 10px !important;
  }
  .notice {
    margin: 0 24px 10px;
    padding: 8px 12px;
    border-radius: 6px;
    background: var(--warn-bg);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .notice.with-action {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .notice.with-action span {
    flex: 1;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    border: 0;
    border-bottom: 3px solid transparent;
    background: none;
    padding: 8px 18px 7px;
    font-size: 14.5px;
    color: var(--text);
    border-radius: 4px 4px 0 0;
  }
  .tabs button:hover {
    background: var(--hover);
  }
  .tabs button.active {
    color: var(--accent-text);
    border-bottom-color: var(--accent);
    background: var(--accent-soft);
    font-weight: 650;
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .statusbar {
    grid-column: 1 / -1;
    display: flex;
    justify-content: space-between;
    gap: 20px;
    padding: 5px 14px;
    border-top: 1px solid var(--line);
    background: var(--panel-2);
    font-size: 13px;
    color: var(--muted);
    white-space: nowrap;
  }
  .statusbar .left {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 18px;
  }
  .welcome {
    max-width: 600px;
    margin: 12vh auto 0;
    padding: 0 24px;
    text-align: center;
  }
  .welcome h1 {
    margin-bottom: 10px;
    font-size: 20px;
  }
  .welcome p {
    margin: 0 0 16px;
    color: var(--muted);
  }
  .welcome .bad {
    color: var(--changed);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 10px;
    margin-bottom: 16px;
  }
  .overview {
    padding: 28px 32px;
    overflow-y: auto;
    max-width: 980px;
  }
  .overview h1 {
    font-size: 24px;
  }
  .overview h2 {
    margin: 22px 0 6px;
    font-size: 15px;
  }
  .overview .path {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 4px 0 18px;
    color: var(--muted);
  }
  .numbers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px;
    margin-bottom: 18px;
  }
  .numbers div {
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel-2);
    color: var(--muted);
  }
  .numbers strong {
    display: block;
    font-size: 24px;
    font-weight: 650;
    color: var(--text);
  }
  .overview .notice {
    margin: 0 0 12px;
  }
  .overview h3 {
    margin: 14px 0 4px;
    font-size: 13.5px;
    color: var(--muted);
  }
  .fine {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--ok);
  }
  .hint.first {
    margin-top: 0;
  }
  .findings {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 8px;
    overflow: hidden;
  }
  .findings li + li {
    border-top: 1px solid var(--line);
  }
  .findings button {
    display: block;
    width: 100%;
    border: 0;
    border-left: 3px solid var(--line-strong);
    background: none;
    text-align: left;
    padding: 7px 12px;
  }
  .findings button.error {
    border-left-color: var(--changed);
  }
  .findings button:hover:not(:disabled) {
    background: var(--hover);
  }
  .notes {
    margin: 0;
    padding-left: 20px;
  }
  .notes li {
    margin-bottom: 4px;
  }
  .hint {
    margin-top: 20px;
    color: var(--muted);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(10, 14, 22, 0.45);
    z-index: 10;
  }
  .dialog {
    position: fixed;
    z-index: 11;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(460px, calc(100vw - 48px));
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.3);
    padding: 22px 26px;
  }
  .dialog h2 {
    margin: 0 0 4px;
    font-size: 20px;
  }
  .dialog p {
    margin: 0 0 10px;
  }
  .dialog .small {
    font-size: 12.5px;
    color: var(--muted);
  }
  .end {
    display: flex;
    justify-content: flex-end;
    margin-top: 16px;
  }
</style>
