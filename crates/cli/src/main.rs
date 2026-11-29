//! Kommandozeile des KNX-Kerns.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use twistedgreen_kern::archive::{ArchiveCheck, check_archive};
use twistedgreen_kern::diag::Cx;
use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, Role, check_image, check_objects};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::view::{ViewNode, build_view};
use rayon::prelude::*;

#[derive(Parser)]
#[command(name = "twistedgreen", about = "TwistedGreen – herstellerneutrales Konfigurationswerkzeug für KNX-Anlagen", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Kataloge streng lesen und alles melden, was der Kern nicht versteht
    Pruefen {
        /// Dateien (.knxprod/.knxproj) oder Ordner
        #[arg(required = true)]
        pfade: Vec<PathBuf>,
        /// Jedes Applikationsprogramm einzeln auflisten
        #[arg(long)]
        apps: bool,
        /// Auch das Merkmalsinventar und die bewusst uebersprungenen Teile zeigen
        #[arg(long)]
        inventar: bool,
    },
    /// Zeigt, was die Stammdaten ueber eine Maskenversion festlegen
    Maske {
        /// z. B. MV-0705
        id: String,
        /// Kataloge (Dateien oder Ordner)
        #[arg(long, required = true, num_args = 1..)]
        katalog: Vec<PathBuf>,
    },
    /// Prueft Speicherabbilder echter Geraete: Jedes Bit muss durch Katalog und Stammdaten erklaert sein
    Abbild {
        /// Abbilder im JSON-Format (Felder `pa`, `app`, `segments`)
        #[arg(required = true)]
        abbilder: Vec<PathBuf>,
        #[arg(long, required = true, num_args = 1..)]
        katalog: Vec<PathBuf>,
        /// Jedes Segment einzeln zeigen
        #[arg(long)]
        segmente: bool,
        /// Werte von Ansichten ohne Speicher, als JSON: Abbild-Dateiname -> Ansicht-Id -> Wert.
        /// Ohne diese Angabe gelten die Vorgabewerte des Katalogs.
        #[arg(long)]
        schalter: Option<PathBuf>,
    },
    /// Zeigt die Parameterseiten eines Geraets mit den Werten aus seinem Speicherabbild
    Parameter {
        abbild: PathBuf,
        #[arg(long, required = true, num_args = 1..)]
        katalog: Vec<PathBuf>,
        /// Werte von Ansichten ohne Speicher (siehe `abbild --schalter`)
        #[arg(long)]
        schalter: Option<PathBuf>,
        /// Projekt, aus dem die Werte von Ansichten ohne Speicher kommen, wenn die Schalterdatei das
        /// Abbild nicht kennt (Geraet mit derselben Adresse und Applikation)
        #[arg(long)]
        projekt: Option<PathBuf>,
        /// Alle sichtbaren Parameter zeigen, nicht nur die vom Vorgabewert abweichenden
        #[arg(long)]
        alle: bool,
        /// Sprache der Texte
        #[arg(long, default_value = "de-DE")]
        sprache: String,
    },
    /// Gibt aus, was die Oberflaeche vom Kern bekommt (JSON)
    Api {
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        #[arg(long)]
        abbilder: Option<PathBuf>,
        #[arg(long)]
        schalter: Option<PathBuf>,
        /// Projektdatei, auf die sich project, pdevice und pgroup beziehen
        #[arg(long)]
        projekt: Option<PathBuf>,
        /// status | devices | device <Datei> | catalog | product <Applikations-Id> |
        /// project | pdevice <Geraetekennung> | pgroup <Gruppenadresse>
        #[arg(required = true, num_args = 1..=2)]
        befehl: Vec<String>,
    },
    /// Entwicklungsdienst: bietet die Befehle der Oberflaeche ueber HTTP an (nur fuer diesen Rechner).
    /// Damit laeuft die Oberflaeche im gewoehnlichen Browser gegen den echten Kern, z. B. fuer Bedientests.
    Dienst {
        #[arg(long, default_value_t = 1421)]
        port: u16,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        #[arg(long)]
        abbilder: Option<PathBuf>,
        #[arg(long)]
        schalter: Option<PathBuf>,
        #[arg(long)]
        projekt: Option<PathBuf>,
        /// KNXnet/IP-Schnittstelle zum Bus (IP-Adresse, wahlweise mit :Port)
        #[arg(long)]
        schnittstelle: Option<String>,
        /// Programmieren freigeben. Ohne diese Angabe kann die Sitzung nur lesen.
        #[arg(long)]
        programmieren: bool,
    },
    /// Uebernimmt Sollstaende aus Abbildern (z. B. aus einer Planung) ins Projekt und speichert es.
    /// Der eingelesene Stand der Geraete bleibt Grundlage; je Geraet steht danach, wie viele Bytes
    /// eine Programmierung schreiben wuerde.
    Sollstand {
        projekt: PathBuf,
        /// Ordner mit den Abbildern des Sollstands
        #[arg(long)]
        soll: PathBuf,
        /// Werte ohne Speicher fuer die Sollabbilder (Ansicht-Id oder Parametername -> Wert)
        #[arg(long)]
        soll_schalter: Option<PathBuf>,
        /// Werte, die danach wie von Hand gesetzt werden (je Abbild: Ansicht-Id oder Parametername -> Wert)
        #[arg(long)]
        soll_werte: Option<PathBuf>,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        /// Ordner mit den eingelesenen Abbildern der Geraete (Grundlage fuer den Abgleich)
        #[arg(long)]
        abbilder: Option<PathBuf>,
        #[arg(long)]
        schalter: Option<PathBuf>,
    },
    /// Bus: Geraete ueber eine KNXnet/IP-Schnittstelle lesen (nur lesend)
    Bus {
        #[command(subcommand)]
        befehl: BusBefehl,
    },
    /// Uebernimmt Namen aus Listen in ein Projekt und speichert es
    Namen {
        projekt: PathBuf,
        /// CSV mit Gruppenadressen (Export der ETS oder Liste `Adresse;Name;Typ`)
        #[arg(long)]
        gruppenadressen: Option<PathBuf>,
        /// CSV mit Geraeten: Adresse;Name;Raum;Beschreibung
        #[arg(long)]
        geraete: Option<PathBuf>,
        /// Neuer Name des Projekts
        #[arg(long)]
        name: Option<String>,
    },
    /// Legt ein Projekt an: aus einem ETS-Projekt und/oder aus eingelesenen Geraeten
    Projekt {
        /// Zieldatei, z. B. haus.projekt.json
        #[arg(short = 'o', long)]
        ausgabe: PathBuf,
        /// ETS-Projekt (.knxproj) als Grundlage: Namen, Gebaeude, Parameter, Verknuepfungen
        #[arg(long)]
        ets: Option<PathBuf>,
        /// Name des Projekts, falls kein ETS-Projekt die Grundlage ist
        #[arg(long, default_value = "Neues Projekt")]
        name: String,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        /// Ordner mit Geraeteabbildern: Ihr Stand wird ins Projekt uebernommen
        #[arg(long)]
        abbilder: Option<PathBuf>,
        #[arg(long)]
        schalter: Option<PathBuf>,
    },
    /// Zeigt Kopf, Speichersegmente, Tabellen und Ladeprozedur einer Applikation
    App {
        /// z. B. M-0083_A-0030-20-FCCB
        id: String,
        #[arg(long, required = true, num_args = 1..)]
        katalog: Vec<PathBuf>,
    },
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("knxprod") || e.eq_ignore_ascii_case("knxproj")) {
        out.push(path.to_path_buf());
    }
}

#[derive(Subcommand)]
enum BusBefehl {
    /// Liest Geraete vom Bus und legt je Geraet ein Abbild im Abbildordner ab
    Lesen {
        /// Physikalische Adressen, z. B. 1.1.9
        #[arg(required = true)]
        adressen: Vec<String>,
        /// IP-Adresse der Schnittstelle (Router oder Interface), wahlweise mit :Port
        #[arg(long)]
        schnittstelle: String,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        /// Ordner, in dem die Abbilder abgelegt werden
        #[arg(long)]
        abbilder: PathBuf,
        /// Projekt: bestimmt bei mehreren Fassungen einer Applikation, welche gemeint ist
        #[arg(long)]
        projekt: Option<PathBuf>,
    },
    /// Programmiert ein Geraet eines Projekts. Ohne --bestaetigen nur ein Probelauf: Der Plan wird
    /// gezeigt, der Bus nicht beruehrt.
    Programmieren {
        /// Physikalische Adresse des Geraets, z. B. 1.1.10
        adresse: String,
        #[arg(long)]
        projekt: PathBuf,
        #[arg(long)]
        schnittstelle: Option<String>,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        #[arg(long)]
        abbilder: PathBuf,
        #[arg(long)]
        schalter: Option<PathBuf>,
        /// Alle Speicherbereiche vollstaendig schreiben statt nur der Aenderungen
        #[arg(long)]
        vollstaendig: bool,
        /// Die Adresse noch einmal, als Bestaetigung: Erst damit wird wirklich geschrieben
        #[arg(long)]
        bestaetigen: Option<String>,
    },
    /// Nachgebildete Schnittstelle: beantwortet Lesezugriffe aus den Abbildern eines Ordners.
    /// Zum Entwickeln und Testen ohne Bus.
    Attrappe {
        #[arg(long, default_value_t = 3671)]
        port: u16,
        #[arg(long, num_args = 1..)]
        katalog: Vec<PathBuf>,
        #[arg(long)]
        abbilder: PathBuf,
    },
}

fn bus(befehl: BusBefehl) -> Result<(), String> {
    use std::io::Write;
    match befehl {
        BusBefehl::Lesen { adressen, schnittstelle, katalog, abbilder, projekt } => {
            let mut session = twistedgreen_api::Session::new(twistedgreen_api::Sources {
                catalogs: katalog,
                dumps: Some(abbilder),
                switches: None,
                project: projekt,
                gateway: Some(schnittstelle),
            });
            let mut failed = 0;
            for adresse in &adressen {
                eprint!("{adresse}: ");
                let mut shown = 0;
                let result = session.bus_read(adresse, &mut |done, total| {
                    // Fortschritt in Zehnteln, ohne die Zeile zu ueberschreiben (auch in Protokollen lesbar).
                    let tenth = done * 10 / total.max(1);
                    if tenth > shown {
                        shown = tenth;
                        eprint!("{}% ", tenth * 10);
                        let _ = std::io::stderr().flush();
                    }
                });
                match result {
                    Ok(r) => {
                        eprintln!();
                        println!(
                            "{}: {} ({}), Maske {}, {} Byte in {:.1} s, {} Wiederholungen -> {}",
                            r.address, r.application_name, r.application, r.mask, r.bytes, r.seconds, r.repeats, r.file
                        );
                        for n in r.notes {
                            println!("  Hinweis: {n}");
                        }
                    }
                    Err(e) => {
                        eprintln!();
                        println!("{adresse}: FEHLER {e}");
                        failed += 1;
                    }
                }
            }
            if failed > 0 { Err(format!("{failed} von {} Geraeten nicht gelesen", adressen.len())) } else { Ok(()) }
        }
        BusBefehl::Programmieren { adresse, projekt, schnittstelle, katalog, abbilder, schalter, vollstaendig, bestaetigen } => {
            let mut session = twistedgreen_api::Session::new(twistedgreen_api::Sources {
                catalogs: katalog,
                dumps: Some(abbilder),
                switches: schalter,
                project: Some(projekt),
                gateway: schnittstelle,
            });
            let overview = session.project_overview().ok_or("Das Projekt ließ sich nicht öffnen.")?;
            let id = overview
                .areas
                .iter()
                .flat_map(|a| &a.lines)
                .flat_map(|l| &l.devices)
                .find(|d| d.address.as_deref() == Some(adresse.as_str()))
                .map(|d| d.id.clone())
                .ok_or_else(|| format!("Das Gerät {adresse} gibt es im Projekt nicht."))?;
            let Some(confirm) = bestaetigen else {
                // Probelauf: der Plan nach dem zuletzt eingelesenen Stand, ohne den Bus zu beruehren.
                let plan = session.project_program_plan(&id, vollstaendig)?;
                println!(
                    "{}: {} Schritte, {} Byte zu schreiben ({}), Grundlage {}",
                    plan.address,
                    plan.steps.len(),
                    plan.bytes,
                    if vollstaendig { "vollständig" } else { "nur Änderungen" },
                    plan.source.as_deref().unwrap_or("kein eingelesener Stand")
                );
                for (i, step) in plan.steps.iter().enumerate() {
                    println!("  {:3}. {step}", i + 1);
                }
                println!("PROBELAUF: Es wurde nichts gesendet. Zum Programmieren: --bestaetigen {}", plan.address);
                return Ok(());
            };
            // Der echte Lauf liest das Geraet zuerst frisch und plant danach; jeder Schritt steht im Protokoll.
            eprintln!("{adresse}: wird frisch gelesen, programmiert und zur Kontrolle wieder gelesen ...");
            session.programming = true;
            let (result, _) = session.project_program(&id, &confirm, vollstaendig)?;
            println!(
                "{}: {} Byte geschrieben in {:.1} s, Nachkontrolle {}",
                result.address,
                result.bytes,
                result.seconds,
                if result.verified { "bestanden" } else { "NICHT bestanden" }
            );
            for n in &result.notes {
                println!("  Hinweis: {n}");
            }
            if let Some(log) = &result.log {
                println!("  Protokoll: {log}");
            }
            // Der frisch gelesene Stand ist jetzt der eingelesene Stand des Geraets: festhalten.
            let saved = session.project_save(None)?;
            println!("  Projekt gespeichert: {}", saved.display());
            if result.verified { Ok(()) } else { Err("Die Nachkontrolle hat Abweichungen gefunden.".into()) }
        }
        BusBefehl::Attrappe { port, katalog, abbilder } => {
            let mut session =
                twistedgreen_api::Session::new(twistedgreen_api::Sources { catalogs: katalog, dumps: Some(abbilder), switches: None, project: None, gateway: None });
            let devices = session.sim_devices()?;
            eprintln!("Nachgebildete Schnittstelle auf 127.0.0.1:{port} mit {} Geraeten", devices.len());
            twistedgreen_bus::sim::Simulator::start(port, devices, twistedgreen_bus::sim::Faults::default())?.wait();
            Ok(())
        }
    }
}

fn sollstand(
    projekt: &Path,
    soll: &Path,
    soll_schalter: Option<&Path>,
    soll_werte: Option<&Path>,
    katalog: Vec<PathBuf>,
    abbilder: Option<PathBuf>,
    schalter: Option<PathBuf>,
) -> Result<(), String> {
    let mut session = twistedgreen_api::Session::new(twistedgreen_api::Sources {
        catalogs: katalog,
        dumps: abbilder,
        switches: schalter,
        project: Some(projekt.to_path_buf()),
        gateway: None,
    });
    session.project_overview().ok_or("Das Projekt ließ sich nicht öffnen.")?;
    let results = session.project_apply_target_images(soll, soll_schalter, soll_werte)?;
    let mut bytes = 0;
    for r in &results {
        bytes += r.changed_bytes.unwrap_or(0);
        println!(
            "{:8} {:>5} Byte zu schreiben, {:>3} Werte nachgesetzt{}",
            r.address,
            r.changed_bytes.map(|b| b.to_string()).unwrap_or_else(|| "?".into()),
            r.values_set,
            if r.notes.is_empty() { String::new() } else { format!("  ({} Hinweise)", r.notes.len()) }
        );
    }
    let overview = session.project_overview().ok_or("Das Projekt ließ sich nicht lesen.")?;
    for n in &overview.notes {
        println!("Hinweis: {n}");
    }
    println!("{} Geräte übernommen, zusammen {bytes} Byte zu schreiben.", results.len());
    let saved = session.project_save(None)?;
    println!("Gespeichert: {}", saved.display());
    Ok(())
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Pruefen { pfade, apps, inventar } => pruefen(&pfade, apps, inventar),
        Command::Maske { id, katalog } => report(maske(&id, &katalog)),
        Command::App { id, katalog } => report(app(&id, &katalog)),
        Command::Api { katalog, abbilder, schalter, projekt, befehl } => report(api(katalog, abbilder, schalter, projekt, &befehl)),
        Command::Dienst { port, katalog, abbilder, schalter, projekt, schnittstelle, programmieren } => {
            report(dienst(port, katalog, abbilder, schalter, projekt, schnittstelle, programmieren))
        }
        Command::Bus { befehl } => report(bus(befehl)),
        Command::Sollstand { projekt, soll, soll_schalter, soll_werte, katalog, abbilder, schalter } => {
            report(sollstand(&projekt, &soll, soll_schalter.as_deref(), soll_werte.as_deref(), katalog, abbilder, schalter))
        }
        Command::Namen { projekt, gruppenadressen, geraete, name } => {
            report(namen(&projekt, gruppenadressen.as_deref(), geraete.as_deref(), name.as_deref()))
        }
        Command::Projekt { ausgabe, ets, name, katalog, abbilder, schalter } => {
            report(projekt(&ausgabe, ets.as_deref(), &name, katalog, abbilder, schalter))
        }
        Command::Parameter { abbild, katalog, schalter, projekt, alle, sprache } => {
            report(parameter(&abbild, &katalog, schalter.as_deref(), projekt.as_deref(), alle, &sprache))
        }
        Command::Abbild { abbilder, katalog, segmente, schalter } => {
            report(abbild(&abbilder, &katalog, segmente, schalter.as_deref()))
        }
    }
}

fn pruefen(pfade: &[PathBuf], show_apps: bool, inventar: bool) -> ExitCode {
    let mut files = Vec::new();
    for p in pfade {
        collect(p, &mut files);
    }
    if files.is_empty() {
        eprintln!("Keine .knxprod- oder .knxproj-Dateien gefunden.");
        return ExitCode::from(2);
    }
    let start = std::time::Instant::now();
    let checks: Vec<ArchiveCheck> = files.par_iter().map(|f| check_archive(f)).collect();

    let mut total = Cx::default();
    let (mut n_apps, mut n_clean_files) = (0, 0);
    println!("{:<58} {:>4} {:>6} {:>5} {:>9}", "Archiv", "Apps", "Master", "Sch.", "Probleme");
    for c in &checks {
        let name = c.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let short: String = name.chars().take(58).collect();
        println!(
            "{:<58} {:>4} {:>6} {:>5} {:>9}",
            short,
            c.apps.len(),
            c.master_version.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            c.schema.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            c.cx.problem_count()
        );
        if show_apps {
            for a in &c.apps {
                println!(
                    "    {:<30} {:<8} {:<17} Param {:>6}  Ansichten {:>6}  KO {:>5}  Oberflaeche {:>7}  Module {:>3}  {:>5} ms  {}",
                    a.id, a.mask_version, a.load_procedure_style, a.params, a.refs, a.com_objects, a.dyn_nodes,
                    a.module_defs, a.millis, if a.problems == 0 { "ok" } else { "PROBLEME" }
                );
            }
        }
        n_apps += c.apps.len();
        if c.cx.is_clean() {
            n_clean_files += 1;
        }
    }
    for c in checks {
        total.merge(c.cx);
    }

    println!(
        "\n{} Archive, {} Applikationsprogramme, {:.1} s. Ohne Befund: {} von {} Archiven.",
        files.len(),
        n_apps,
        start.elapsed().as_secs_f64(),
        n_clean_files,
        files.len()
    );

    if !total.problems.is_empty() {
        println!("\nPROBLEME (nicht verstandene oder fehlerhafte Bestandteile):");
        for ((kind, ctx, name), e) in &total.problems {
            println!("  {:<22} {:<28} {:<34} {:>8}x  z. B. {}", kind.label(), ctx, name, e.count, e.example);
        }
    }
    if inventar {
        println!("\nBEWUSST NICHT AUSGEWERTET:");
        for ((el, reason), n) in &total.skipped {
            println!("  {:<44} {:>8}x  {}", el, n, reason);
        }
        println!("\nMERKMALE:");
        for ((topic, value), n) in &total.notes {
            println!("  {:<20} {:<52} {:>8}x", topic, value, n);
        }
    }
    if total.is_clean() { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

fn report(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Fehler: {e}");
            ExitCode::from(1)
        }
    }
}

fn maske(id: &str, katalog: &[PathBuf]) -> Result<(), String> {
    let master = Library::scan(katalog)?.load_master()?;
    let mask = master.mask(id).ok_or_else(|| format!("Maske {id} steht nicht in den Stammdaten (Version {})", master.version))?;
    println!(
        "{} \"{}\"  Verwaltungsmodell {}  Medium {}  (Stammdaten Version {}, Schema {})",
        mask.id, mask.name, mask.management_model, mask.medium, master.version, master.schema
    );
    for (i, cfg) in mask.configs.iter().enumerate() {
        println!("\nKonfiguration {} (LegacyVersion {:?})", i + 1, cfg.legacy_version);
        println!("  Merkmale: {}", cfg.features.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "));
        println!("  Ressourcen:");
        for r in &cfg.resources {
            let loc = r
                .location
                .as_ref()
                .map(|l| {
                    let mut s = l.address_space.clone();
                    if let Some(a) = l.start_address {
                        s += &format!(" @{a:#06x}");
                    }
                    if let (Some(o), Some(p)) = (l.interface_object_ref, l.property_id) {
                        s += &format!(" Objekt {o} Property {p}");
                    }
                    if let Some(p) = &l.ptr_resource {
                        s += &format!(" -> {p}");
                    }
                    s
                })
                .unwrap_or_default();
            println!("    {:<34} {:<26} Laenge {:>3}  {}", r.name, r.flavour.as_deref().unwrap_or("-"), r.length, loc);
        }
        println!("  Prozeduren:");
        for p in &cfg.procedures {
            println!("    {} / {} ({} Schritte)", p.procedure_type, p.sub_type, p.steps.len());
        }
    }
    Ok(())
}

fn app(id: &str, katalog: &[PathBuf]) -> Result<(), String> {
    let app = Library::scan(katalog)?.load_app(id)?;
    println!("{} \"{}\"  Maske {}  Ladeart {}  PEI {}", app.id, app.name, app.mask_version, app.load_procedure_style, app.pei_type);
    println!(
        "Parameter {}  Ansichten {}  Objekte {}  Objekt-Ansichten {}  Module {}",
        app.params.len(),
        app.refs.len(),
        app.com_objects.len(),
        app.com_refs.len(),
        app.module_defs.len()
    );
    println!("Segmente:");
    for s in &app.segments {
        println!("  {:<44} {:?}  Groesse {}  Vorgabedaten {} Byte", s.id, s.kind, s.size, s.data.len());
    }
    println!("Adresstabelle:     {:?}", app.address_table);
    println!("Zuordnungstabelle: {:?}", app.association_table);
    println!("Objekttabelle:     {:?}", app.com_object_table);
    println!("Optionen: {:?}", app.options);
    for lp in &app.load_procedures {
        println!("Ladeprozedur (MergeId {:?}, Modul {:?}):", lp.merge_id, lp.module);
        for item in &lp.items {
            println!("  {item:?}");
        }
    }
    Ok(())
}

fn hex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("ungueltige Hex-Daten".into());
    }
    Ok((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect())
}

fn abbild(files: &[PathBuf], katalog: &[PathBuf], show_segments: bool, schalter: Option<&Path>) -> Result<(), String> {
    let schalter: serde_json::Value = match schalter {
        Some(p) => serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| format!("{}: {e}", p.display()))?,
        None => serde_json::Value::Null,
    };
    let lib = Library::scan(katalog)?;
    let master = lib.load_master()?;
    let mut apps = std::collections::HashMap::new();
    let mut bad = 0;
    println!(
        "{:<8} {:<24} {:>4} {:>5} {:>5} {:>10} {:>11} {:>9} {:>10}  {}",
        "Adresse", "Applikation", "GAs", "Zuord", "Obj.", "Param-Bits", "unerklaert", "sichtbar", "Obj. ok", "Bemerkung"
    );
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
        let Some(segments) = json["segments"].as_object() else { continue };
        let app_id = json["app"].as_str().ok_or_else(|| format!("{}: Feld app fehlt", f.display()))?;
        if !apps.contains_key(app_id) {
            apps.insert(app_id.to_string(), lib.load_app(app_id)?);
        }
        let app = &apps[app_id];
        let mut mem = DeviceMemory::default();
        for (addr, data) in segments {
            let a = u32::from_str_radix(addr, 16).map_err(|_| format!("{}: Segmentadresse {addr}", f.display()))?;
            mem.segments.insert(a, hex(data.as_str().unwrap_or(""))?);
        }
        let r = check_image(app, &master, &mem)?;
        let stale: usize = r.segments.iter().map(|s| s.stale_table_bits).sum();
        let mut notes = Vec::new();
        if stale > 0 {
            notes.push(format!("{stale} Bit Reste hinter Tabellenende"));
        }
        notes.extend(r.inconsistencies.iter().cloned());
        // Auswertung: Werte aus dem Geraet, Ansichten ohne Speicher laut --schalter.
        let file_name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut project_only = Vec::new();
        if let Some(map) = schalter.get(&file_name).and_then(|v| v.as_object()) {
            for (ref_id, v) in map {
                let idx = app.refs.iter().position(|r| r.id == *ref_id).ok_or_else(|| format!("Ansicht {ref_id} unbekannt"))?;
                let value = match v {
                    serde_json::Value::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap()),
                    serde_json::Value::Number(n) => Value::Float(n.as_f64().unwrap()),
                    serde_json::Value::String(t) => Value::Text(t.clone()),
                    other => return Err(format!("Wert {other} fuer {ref_id} nicht deutbar")),
                };
                project_only.push((idx as u32, value));
            }
        }
        let values = Values::from_device(app, &mem, &project_only)?;
        let ev = evaluate(app, &values)?;
        let oc = check_objects(app, &master, &ev, &r)?;
        if !oc.is_ok() {
            let show = |v: &[(u32, (u8, u8), (u8, u8))]| {
                v.iter().take(4).map(|(n, g, w)| format!("{n}: {:02x}/{:02x} statt {:02x}/{:02x}", g.0, g.1, w.0, w.1)).collect::<Vec<_>>().join(", ")
            };
            if !oc.active_wrong.is_empty() {
                notes.push(format!("{} aktive Objekte abweichend ({})", oc.active_wrong.len(), show(&oc.active_wrong)));
            }
            if !oc.inactive_wrong.is_empty() {
                notes.push(format!("{} inaktive Objekte abweichend ({})", oc.inactive_wrong.len(), show(&oc.inactive_wrong)));
            }
            if !oc.linked_but_inactive.is_empty() {
                notes.push(format!("verknuepft, aber inaktiv: {:?}", oc.linked_but_inactive));
            }
        }
        if r.unexplained_bits() > 0 || !r.inconsistencies.is_empty() || !oc.is_ok() {
            bad += 1;
        }
        println!(
            "{:<8} {:<24} {:>4} {:>5} {:>5} {:>10} {:>11} {:>9} {:>10}  {}",
            json["pa"].as_str().unwrap_or("?"),
            app_id,
            r.address_table.as_ref().map(|t| t.group_addresses.len()).unwrap_or(0),
            r.association_table.as_ref().map(|t| t.entries.len()).unwrap_or(0),
            r.object_table.as_ref().map(|t| t.entries.len()).unwrap_or(0),
            r.segments.iter().map(|s| s.parameter_bits).sum::<usize>(),
            r.unexplained_bits(),
            ev.visible.iter().filter(|v| **v).count(),
            format!("{}/{}", oc.active_ok + oc.inactive_ok, r.object_table.as_ref().map(|t| t.entries.len()).unwrap_or(0)),
            notes.join("; ")
        );
        if show_segments {
            for s in &r.segments {
                println!(
                    "         @{:04X} {:>5} Byte  {:<10} Parameter {:>6} Bit  Tabellen {:>5} Byte  unerklaert {:>4} Bit{}",
                    s.address,
                    s.size,
                    if s.role == Role::Ram { "fluechtig" } else { "dauerhaft" },
                    s.parameter_bits,
                    s.table_bytes,
                    s.unexplained_bits - s.stale_table_bits,
                    s.first_unexplained.map(|i| format!("  (erstes bei Offset {i})")).unwrap_or_default()
                );
            }
        }
    }
    if bad > 0 { Err(format!("{bad} Abbilder mit Abweichungen")) } else { Ok(()) }
}

/// Laedt ein Abbild samt Applikation und den Werten aller Ansichten.
fn load_device(
    file: &Path,
    lib: &Library,
    schalter: Option<&Path>,
    projekt: Option<&Path>,
) -> Result<(String, twistedgreen_kern::model::AppProgram, DeviceMemory, Values), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let segments = json["segments"].as_object().ok_or_else(|| format!("{}: enthaelt keine Segmente", file.display()))?;
    let app = lib.load_app(json["app"].as_str().ok_or("Feld app fehlt")?)?;
    let mut mem = DeviceMemory::default();
    for (addr, data) in segments {
        let a = u32::from_str_radix(addr, 16).map_err(|_| format!("Segmentadresse {addr}"))?;
        mem.segments.insert(a, hex(data.as_str().unwrap_or(""))?);
    }
    let pa = json["pa"].as_str().unwrap_or("?").to_string();
    let mut project_only = Vec::new();
    let mut source = None;
    if let Some(p) = schalter {
        let all: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| format!("{}: {e}", p.display()))?;
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(map) = all.get(&name).and_then(|v| v.as_object()) {
            for (ref_id, v) in map {
                let idx = app.refs.iter().position(|r| r.id == *ref_id).ok_or_else(|| format!("Ansicht {ref_id} unbekannt"))?;
                project_only.push((idx as u32, Value::Int(v.as_i64().ok_or("Schalterwert ist keine ganze Zahl")?)));
            }
            source = Some(format!("Schalterdatei {}", p.display()));
        }
    }
    if source.is_none()
        && let Some(p) = projekt
    {
        let project = twistedgreen_kern::project::Project::load(p)?;
        match project.project_only_values(&pa, &app)? {
            Some(v) => {
                project_only = v;
                source = Some(format!("Projekt {}", p.display()));
            }
            None => eprintln!("Hinweis: Das Projekt {} hat kein Geraet {pa} mit der Applikation {}.", p.display(), app.id),
        }
    }
    // Ohne Quelle gelten fuer Ansichten ohne Speicher die Vorgabewerte. Steuern sie die Sichtbarkeit,
    // fehlen Seiten oder es erscheinen falsche; das darf nicht unbemerkt bleiben.
    if source.is_none() {
        let mut memoryless = 0;
        for r in &app.refs {
            if twistedgreen_kern::codec::memory_bits(&app, &app.params[r.param as usize])?.is_none() {
                memoryless += 1;
            }
        }
        if memoryless > 0 {
            eprintln!(
                "Hinweis: Fuer {} sind die Werte von {memoryless} Ansichten ohne Speicher unbekannt; es gelten ihre Vorgabewerte. \
                 Steuern sie die Sichtbarkeit, fehlen Seiten. Werte mit --schalter oder --projekt angeben.",
                file.display()
            );
        }
    }
    let values = Values::from_device(&app, &mem, &project_only)?;
    Ok((pa, app, mem, values))
}

fn parameter(file: &Path, katalog: &[PathBuf], schalter: Option<&Path>, projekt: Option<&Path>, all: bool, lang: &str) -> Result<(), String> {
    let lib = Library::scan(katalog)?;
    let (pa, app, _mem, values) = load_device(file, &lib, schalter, projekt)?;
    let view = build_view(&app, &values, lang)?;
    println!("{pa}  {}  \"{}\"", app.id, app.name);

    /// Gibt einen Teilbaum aus; liefert, ob etwas ausgegeben wurde.
    fn show(nodes: &[ViewNode], path: &mut Vec<String>, printed: &mut Vec<String>, all: bool, stats: &mut (usize, usize)) {
        for n in nodes {
            match n {
                ViewNode::Channel { title, children, .. } | ViewNode::Block { title, children, .. } => {
                    path.push(title.clone());
                    show(children, path, printed, all, stats);
                    path.pop();
                }
                ViewNode::Param(p) => {
                    stats.0 += 1;
                    if p.changed {
                        stats.1 += 1;
                    }
                    if !(all || p.changed) {
                        continue;
                    }
                    if *printed != *path {
                        println!("\n  [{}]", path.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" > "));
                        *printed = path.clone();
                    }
                    let suffix = p.suffix.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
                    let mut note = String::new();
                    if p.changed {
                        note += &format!("   (Vorgabe: {})", p.default);
                    }
                    if p.project_only {
                        note += "   [nur im Projekt]";
                    }
                    let label: String = p.label.chars().take(52).collect();
                    if std::env::var_os("KNX_IDS").is_some() {
                        note += &format!("   <{}>", p.id.rsplit("_P-").next().unwrap_or(&p.id));
                    }
                    println!("   {} {:<52} = {}{}{}", if p.changed { "*" } else { " " }, label, p.value, suffix, note);
                }
                ViewNode::Separator { .. } => {}
            }
        }
    }
    let mut stats = (0, 0);
    show(&view, &mut Vec::new(), &mut vec!["\u{0}".to_string()], all, &mut stats);
    println!("\n{} sichtbare Parameter, {} davon vom Vorgabewert abweichend.", stats.0, stats.1);
    Ok(())
}

fn api(
    katalog: Vec<PathBuf>,
    abbilder: Option<PathBuf>,
    schalter: Option<PathBuf>,
    projekt: Option<PathBuf>,
    befehl: &[String],
) -> Result<(), String> {
    let mut session =
        twistedgreen_api::Session::new(twistedgreen_api::Sources { catalogs: katalog, dumps: abbilder, switches: schalter, project: None, gateway: None });
    if let Some(p) = &projekt {
        session.project_open(p)?;
    }
    let arg = befehl.get(1).map(String::as_str);
    let json = |v: Result<String, serde_json::Error>| v.map_err(|e| e.to_string());
    let out = match (befehl[0].as_str(), arg) {
        ("status", None) => json(serde_json::to_string(&session.status()))?,
        ("devices", None) => json(serde_json::to_string(&session.devices()?))?,
        ("device", Some(file)) => json(serde_json::to_string(&session.device(file)?))?,
        ("catalog", None) => json(serde_json::to_string(&*session.catalog()?))?,
        ("product", Some(id)) => json(serde_json::to_string(&session.product(id)?))?,
        ("project", None) => json(serde_json::to_string(&session.project_overview()))?,
        ("pcheck", None) => json(serde_json::to_string(&session.project_check()?))?,
        ("pdevice", Some(id)) => json(serde_json::to_string(&session.project_device(id)?))?,
        ("pcompare", Some(id)) => json(serde_json::to_string(&session.project_compare(id)?))?,
        ("pgroup", Some(text)) => {
            let parts: Vec<u16> = text.split('/').filter_map(|p| p.parse().ok()).collect();
            let [main, middle, sub] = parts[..] else { return Err(format!("Gruppenadresse {text:?} nicht deutbar")) };
            json(serde_json::to_string(&session.project_group((main << 11) | (middle << 8) | sub)?))?
        }
        _ => {
            return Err("Befehl: status | devices | device <Datei> | catalog | product <Applikations-Id> | project | \
                        pcheck | pdevice <Geraetekennung> | pcompare <Geraetekennung> | pgroup <Gruppenadresse>"
                .into());
        }
    };
    println!("{out}");
    Ok(())
}

fn projekt(
    ausgabe: &Path,
    ets: Option<&Path>,
    name: &str,
    katalog: Vec<PathBuf>,
    abbilder: Option<PathBuf>,
    schalter: Option<PathBuf>,
) -> Result<(), String> {
    let take_images = abbilder.is_some();
    let mut session =
        twistedgreen_api::Session::new(twistedgreen_api::Sources { catalogs: katalog, dumps: abbilder, switches: schalter, project: None, gateway: None });
    match ets {
        Some(path) => session.project_import_ets(path)?,
        None => session.project_new(name),
    }
    if take_images {
        let n = session.project_apply_images()?;
        println!("{n} Geraetestaende aus Abbildern uebernommen.");
    }
    let overview = session.project_overview().ok_or("Kein Projekt entstanden.")?;
    session.project_save(Some(ausgabe))?;
    let devices = || overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).chain(&overview.unassigned);
    fn count_spaces(s: &[twistedgreen_api::project::SpaceView]) -> usize {
        s.iter().map(|x| 1 + count_spaces(&x.spaces)).sum()
    }
    println!(
        "Projekt \"{}\": {} Geraete ({} mit Applikation im Katalog, {} aus dem Geraet gelesen), {} Gruppenadressen, {} Gebaeudeteile.",
        overview.name,
        overview.device_count,
        devices().filter(|d| d.known).count(),
        devices().filter(|d| d.read_from_device).count(),
        overview.group_address_count,
        count_spaces(&overview.spaces)
    );
    for note in &overview.notes {
        println!("  Hinweis: {note}");
    }
    println!("Gespeichert: {}", ausgabe.display());
    Ok(())
}

fn namen(projekt: &Path, gruppenadressen: Option<&Path>, geraete: Option<&Path>, name: Option<&str>) -> Result<(), String> {
    let mut session = twistedgreen_api::Session::new(twistedgreen_api::Sources::default());
    session.project_open(projekt)?;
    if let Some(n) = name {
        session.project_rename(n)?;
    }
    for (path, groups) in [(gruppenadressen, true), (geraete, false)] {
        let Some(path) = path else { continue };
        let notes = if groups { session.project_import_group_names(path)? } else { session.project_import_device_names(path)? };
        for n in notes {
            println!("{n}");
        }
    }
    let saved = session.project_save(None)?;
    println!("Gespeichert: {}", saved.display());
    Ok(())
}

fn dienst(
    port: u16,
    katalog: Vec<PathBuf>,
    abbilder: Option<PathBuf>,
    schalter: Option<PathBuf>,
    projekt: Option<PathBuf>,
    schnittstelle: Option<String>,
    programmieren: bool,
) -> Result<(), String> {
    let mut session =
        twistedgreen_api::Session::new(twistedgreen_api::Sources { catalogs: katalog, dumps: abbilder, switches: schalter, project: projekt, gateway: schnittstelle });
    session.programming = programmieren;
    // Nur auf der lokalen Schleife: Der Dienst liest und schreibt Dateien im Namen des Aufrufers.
    let server = tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| format!("Port {port}: {e}"))?;
    eprintln!("Entwicklungsdienst auf http://127.0.0.1:{port}/api/call");
    let header = tiny_http::Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap();
    for mut request in server.incoming_requests() {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        let answer = if request.url() == "/api/ping" {
            serde_json::json!({ "ok": true })
        } else if request.url() == "/api/call" {
            match serde_json::from_str::<serde_json::Value>(&body) {
                Ok(v) => {
                    let command = v["command"].as_str().unwrap_or("");
                    match twistedgreen_api::dispatch::call(&mut session, command, &v["args"]) {
                        Ok(value) => serde_json::json!({ "ok": value }),
                        Err(error) => serde_json::json!({ "error": error }),
                    }
                }
                Err(e) => serde_json::json!({ "error": format!("Anfrage nicht lesbar: {e}") }),
            }
        } else {
            serde_json::json!({ "error": "unbekannte Adresse" })
        };
        let _ = request.respond(tiny_http::Response::from_string(answer.to_string()).with_header(header.clone()));
    }
    Ok(())
}
