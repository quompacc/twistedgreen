//! Datenmodell eines Applikationsprogramms, so wie es im Katalog steht.
//!
//! Das Modell ist herstellerneutral: Es bildet das KNX-Katalogschema ab, nicht ein bestimmtes
//! Geraet. Verweise innerhalb der Applikation sind beim Lesen bereits zu Indizes aufgeloest;
//! ein Verweis ins Leere ist ein Lesefehler.

use std::collections::HashMap;

use serde::Serialize;

use crate::load::LdStep;

/// Index in eine der Listen des Modells.
pub type Idx = u32;

#[derive(Debug, Serialize)]
pub struct AppProgram {
    pub id: String,
    /// Hersteller-Id, z. B. `M-0083`.
    pub manufacturer: String,
    pub name: String,
    pub visible_description: Option<String>,
    pub app_number: u32,
    pub app_version: u32,
    pub program_type: String,
    /// Maskenversion, z. B. `MV-0705`. Sie bestimmt ueber `knx_master.xml`, wie das Geraet
    /// verwaltet und geladen wird.
    pub mask_version: String,
    pub load_procedure_style: String,
    pub pei_type: u32,
    pub default_language: String,
    pub dynamic_table_management: bool,
    pub linkable: bool,
    pub min_ets_version: Option<String>,
    pub original_manufacturer: Option<String>,
    pub replaces_versions: Vec<u32>,
    pub ip_config: Option<String>,
    pub pre_ets4_style: bool,
    pub converted_from_pre_ets4: bool,
    /// Weitere Kopfattribute, die noch keine eigene Bedeutung im Modell haben.
    pub other: Vec<(String, String)>,

    pub segments: Vec<Segment>,
    pub types: Vec<ParamType>,
    pub address_table: Option<TableRef>,
    pub association_table: Option<TableRef>,
    pub com_object_table: Option<TableRef>,
    pub load_procedures: Vec<LoadProcedure>,
    /// Optionen, die das Download-Verhalten steuern (Name -> Wert).
    pub options: Vec<(String, String)>,
    pub allocators: Vec<Allocator>,
    pub script: Option<String>,
    pub baggage_refs: Vec<String>,
    /// Verlangte ETS-Erweiterungen des Herstellers (Art, Name). Ein Geraet mit solchen Eintraegen
    /// laesst sich nicht allein aus dem Katalog parametrieren bzw. laden.
    pub plugins: Vec<(String, String)>,
    pub binary_data: Vec<BinaryData>,
    pub bus_interfaces: Vec<BusInterface>,
    pub fixups: Vec<Fixup>,
    pub messages: Vec<Message>,
    pub security_roles: Vec<SecurityRole>,

    // Die folgenden Listen gelten applikationsweit. Eintraege mit `module: Some(i)` gehoeren zur
    // Modul-Definition `i` und werden erst durch eine Instanz in `Dynamic` wirksam. Verweise
    // duerfen ueber diese Grenze gehen: Ein Modul darf Ansichten der Applikation benutzen.
    pub params: Vec<Parameter>,
    pub unions: Vec<Union>,
    pub refs: Vec<ParamRef>,
    pub com_objects: Vec<ComObject>,
    pub com_refs: Vec<ComObjectRef>,
    pub calculations: Vec<Calculation>,
    pub validations: Vec<Validation>,
    /// Oberflaeche der Applikation.
    pub dynamic: Vec<DynItem>,
    /// Wiederverwendbare Bausteine (z. B. ein Kanal), die in `Dynamic` instanziiert werden.
    pub module_defs: Vec<ModuleDef>,
    pub translations: Translations,
}

#[derive(Debug, Serialize)]
pub struct ModuleDef {
    pub id: String,
    pub name: String,
    /// Bei Untermodulen: die umgebende Modul-Definition.
    pub parent: Option<Idx>,
    pub arguments: Vec<Argument>,
    /// Oberflaeche des Moduls.
    pub dynamic: Vec<DynItem>,
}

#[derive(Debug, Serialize)]
pub struct Argument {
    pub id: String,
    pub name: String,
    /// `Numeric` (Standard) oder `Text`.
    pub kind: Option<String>,
    /// Wie viele Eintraege eine Instanz aus einem Allocator belegt.
    pub allocates: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Allocator {
    pub id: String,
    pub name: String,
    pub start: u32,
    pub max_inclusive: u32,
    pub error_message_ref: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Segment {
    pub id: String,
    pub name: Option<String>,
    pub kind: SegmentKind,
    pub size: u32,
    /// Auslieferungszustand laut Katalog (kann leer sein).
    #[serde(skip)]
    pub data: Vec<u8>,
    #[serde(skip)]
    pub mask: Vec<u8>,
}

#[derive(Debug, Serialize)]
pub enum SegmentKind {
    /// Feste Speicheradresse im Geraet.
    Absolute { address: u32, memory_type: Option<String>, user_memory: bool },
    /// Lage relativ zu einem Ladeobjekt (Systeme mit Interface-Objekten).
    Relative { load_state_machine: u32, offset: u32 },
}

/// Lage einer Tabelle (Adressen, Zuordnungen, Kommunikationsobjekte) im Speicher.
#[derive(Debug, Serialize)]
pub struct TableRef {
    pub segment: Option<Idx>,
    pub offset: u32,
    pub max_entries: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct LoadProcedure {
    /// Bei Ladeschritten eines Moduls: die Modul-Definition.
    pub module: Option<Idx>,
    pub merge_id: Option<u32>,
    pub items: Vec<LdItem>,
}

/// Bestandteil einer Ladeprozedur: ein Schritt oder eine Fallunterscheidung ueber einen
/// Parameterwert.
#[derive(Debug, Serialize)]
pub enum LdItem {
    Step(LdStep),
    Choose { param_ref: Idx, whens: Vec<LdWhen> },
}

#[derive(Debug, Serialize)]
pub struct LdWhen {
    pub default: bool,
    pub test: Vec<TestTok>,
    pub items: Vec<LdItem>,
}

#[derive(Debug, Serialize)]
pub struct BinaryData {
    pub id: Option<String>,
    pub name: Option<String>,
    #[serde(skip)]
    pub data: Vec<u8>,
}

/// Zusaetzliche Busadresse eines Geraets, z. B. ein Tunnel eines IP-Routers.
#[derive(Debug, Serialize)]
pub struct BusInterface {
    pub id: String,
    pub address_index: u32,
    pub access_type: String,
    pub text: Option<String>,
}

/// Stelle im Programmcode, an der die ETS die Adresse einer Systemfunktion eintraegt.
#[derive(Debug, Serialize)]
pub struct Fixup {
    pub segment: Idx,
    pub function_ref: String,
    pub offsets: Vec<u32>,
}

#[derive(Debug, Serialize)]
pub struct Message {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct SecurityRole {
    pub id: String,
    pub mask: String,
    pub text: String,
}

/// Pruefregel ueber mehrere Parameter, als Funktion im Skript der Applikation.
#[derive(Debug, Serialize)]
pub struct Validation {
    pub id: String,
    pub module: Option<Idx>,
    pub name: String,
    pub func: String,
    pub func_parameters: Option<String>,
    pub params: Vec<(Idx, Option<String>)>,
}

// ---------------------------------------------------------------- Parameter

#[derive(Debug, Serialize)]
pub struct ParamType {
    pub id: String,
    pub name: String,
    pub kind: TypeKind,
    /// Der Typ verlangt ein ETS-Plug-in des Herstellers (nicht herstellerneutral auswertbar).
    pub plugin: Option<String>,
    pub validation_error_ref: Option<String>,
}

#[derive(Debug, Serialize)]
pub enum TypeKind {
    Number { size_in_bit: u32, signed: bool, min: i64, max: i64, increment: Option<i64>, ui_hint: Option<String> },
    Float {
        encoding: String,
        min: f64,
        max: f64,
        increment: Option<f64>,
        display_format: Option<String>,
        /// Anzeige = Wert * Faktor + Versatz.
        display_factor: Option<f64>,
        display_offset: Option<f64>,
        ui_hint: Option<String>,
    },
    Restriction { size_in_bit: u32, base: String, ui_hint: Option<String>, enums: Vec<EnumValue> },
    Text { size_in_bit: u32, pattern: Option<String> },
    Time { size_in_bit: u32, unit: String, min: i64, max: i64, ui_hint: Option<String> },
    Date { encoding: String },
    IpAddress { address_type: String, version: Option<String> },
    Color { space: String },
    Picture { baggage_ref: String, horizontal_alignment: Option<String> },
    /// Rohdaten bis zu einer Hoechstlaenge in Byte.
    RawData { max_size: u32 },
    None,
}

impl TypeKind {
    /// Breite im Speicher in Bit (0, wenn der Typ keinen Speicher belegt).
    pub fn size_in_bit(&self) -> Option<u32> {
        match self {
            TypeKind::Number { size_in_bit, .. }
            | TypeKind::Restriction { size_in_bit, .. }
            | TypeKind::Text { size_in_bit, .. }
            | TypeKind::Time { size_in_bit, .. } => Some(*size_in_bit),
            TypeKind::None | TypeKind::Picture { .. } => Some(0),
            // Breite ergibt sich aus Kodierung bzw. Adressart; wird bei der Auswertung bestimmt.
            TypeKind::Float { .. }
            | TypeKind::IpAddress { .. }
            | TypeKind::Color { .. }
            | TypeKind::Date { .. }
            | TypeKind::RawData { .. } => None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct EnumValue {
    pub id: String,
    pub value: i64,
    /// Bei `Base="BinaryValue"`: der Wert als Bytefolge statt als Zahl.
    pub binary_value: Option<String>,
    pub text: String,
    pub display_order: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Access {
    None,
    Read,
    ReadWrite,
}

/// Wo ein Parameterwert im Geraet liegt.
#[derive(Debug, Clone, Serialize)]
pub enum Location {
    /// Nur im Projekt, nicht im Geraet (steuert z. B. die Sichtbarkeit anderer Parameter).
    None,
    Memory {
        segment: Idx,
        offset: u32,
        bit_offset: u32,
        /// In Modulen: Argument, dessen Wert zum Offset addiert wird.
        base_offset_arg: Option<String>,
    },
    /// Wert liegt in einer Property eines Interface-Objekts.
    Property {
        obj_index: Option<u32>,
        obj_type: Option<u32>,
        occurrence: Option<u32>,
        /// In Modulen: Argument, dessen Wert zum Vorkommen addiert wird.
        base_occurrence_arg: Option<String>,
        prop_id: u32,
        offset: u32,
        bit_offset: u32,
    },
}

#[derive(Debug, Serialize)]
pub struct Parameter {
    pub id: String,
    pub module: Option<Idx>,
    pub name: String,
    pub text: String,
    pub type_idx: Idx,
    /// Vorgabewert laut Katalog.
    pub value: String,
    pub access: Access,
    pub suffix_text: Option<String>,
    /// Bei Parametern ausserhalb einer Union: die eigene Lage.
    pub location: Location,
    /// Bei Parametern in einer Union: die Union und die Lage relativ zu ihr.
    pub union: Option<Idx>,
    pub union_offset: u32,
    pub union_bit_offset: u32,
    pub default_union_parameter: bool,
    pub legacy_patch_always: bool,
    /// Wert, mit dem das Projekt startet, falls er vom Vorgabewert abweicht.
    pub initial_value: Option<String>,
    pub customer_adjustable: Option<bool>,
    /// In Modulen: Argument, dessen Wert auf den Vorgabewert addiert wird.
    pub base_value_arg: Option<String>,
}

/// Mehrere Parameter teilen sich dieselbe Speicherstelle; welcher gilt, entscheidet die
/// Sichtbarkeit.
#[derive(Debug, Serialize)]
pub struct Union {
    pub module: Option<Idx>,
    pub size_in_bit: u32,
    pub location: Location,
    pub members: Vec<Idx>,
}

/// Eine Ansicht auf einen Parameter. Die Oberflaeche und das Projekt arbeiten mit Ansichten,
/// nicht mit Parametern: Derselbe Parameter kann mehrfach mit anderem Text, Vorgabewert oder
/// Zugriff auftauchen.
#[derive(Debug, Serialize)]
pub struct ParamRef {
    pub id: String,
    pub module: Option<Idx>,
    pub param: Idx,
    pub name: Option<String>,
    pub text: Option<String>,
    pub value: Option<String>,
    pub access: Option<Access>,
    pub suffix_text: Option<String>,
    pub display_order: Option<i64>,
    pub tag: Option<String>,
    pub initial_value: Option<String>,
    pub customer_adjustable: Option<bool>,
    pub text_param_ref: Option<Idx>,
}

// ---------------------------------------------------------------- Kommunikationsobjekte

#[derive(Debug, Serialize)]
pub struct ComObject {
    pub id: String,
    pub module: Option<Idx>,
    pub name: String,
    pub text: String,
    pub number: u32,
    pub function_text: String,
    pub object_size: ObjectSize,
    pub datapoint_types: Vec<String>,
    pub priority: Option<String>,
    pub flags: Flags,
    /// Flags, die der Benutzer nicht aendern darf.
    pub locked: Flags,
    pub security_required: Option<String>,
    pub visible_description: Option<String>,
    /// In Modulen: Argument, dessen Wert zur Nummer addiert wird.
    pub base_number_arg: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ObjectSize {
    Bits(u32),
    /// Objekt veraenderlicher Laenge aus aelteren Geraetegenerationen.
    LegacyVarData,
}

/// Flags eines Kommunikationsobjekts. `None` heisst: nicht angegeben (bei einer Ansicht gilt
/// dann der Wert des Objekts).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Flags {
    pub communication: Option<bool>,
    pub read: Option<bool>,
    pub write: Option<bool>,
    pub transmit: Option<bool>,
    pub update: Option<bool>,
    pub read_on_init: Option<bool>,
}

/// Ansicht auf ein Kommunikationsobjekt, analog zu `ParamRef`.
#[derive(Debug, Serialize)]
pub struct ComObjectRef {
    pub id: String,
    pub module: Option<Idx>,
    pub com_object: Idx,
    pub name: Option<String>,
    pub text: Option<String>,
    pub function_text: Option<String>,
    pub object_size: Option<ObjectSize>,
    pub datapoint_types: Option<Vec<String>>,
    pub priority: Option<String>,
    pub flags: Flags,
    pub locked: Flags,
    pub security_required: Option<String>,
    /// Sicherheitsrollen (KNX Secure), denen das Objekt zugeordnet ist.
    pub roles: Option<String>,
    pub tag: Option<String>,
    /// Ansicht eines Text-Parameters, dessen Wert in den Objektnamen eingesetzt wird.
    pub text_param_ref: Option<Idx>,
    pub visible_description: Option<String>,
}

/// Abhaengigkeit zwischen Parametern, als JavaScript formuliert.
#[derive(Debug, Serialize)]
pub struct Calculation {
    pub id: String,
    pub module: Option<Idx>,
    pub name: String,
    pub language: String,
    /// Skripttext direkt an der Regel (aeltere Form) ...
    pub lr_transformation: String,
    pub rl_transformation: String,
    /// ... oder Name einer Funktion im Skript der Applikation samt festen Argumenten.
    pub lr_func: Option<String>,
    pub lr_func_parameters: Option<String>,
    pub rl_func: Option<String>,
    pub rl_func_parameters: Option<String>,
    pub l_params: Vec<(Idx, Option<String>)>,
    pub r_params: Vec<(Idx, Option<String>)>,
}

// ---------------------------------------------------------------- Oberflaeche (Dynamic)

/// Der dynamische Teil beschreibt die Parameter-Oberflaeche und damit, welche Parameter und
/// Kommunikationsobjekte bei welchen Einstellungen aktiv sind.
#[derive(Debug, Serialize)]
pub enum DynItem {
    Channel(Box<Channel>),
    IndependentBlock(Vec<DynItem>),
    Block(Box<Block>),
    Choose(Choose),
    Param { ref_idx: Idx, cell: Option<String>, indent_level: Option<u32> },
    ComObject { ref_idx: Idx },
    Assign { target: Idx, source: Option<Idx>, value: Option<String> },
    Separator(Box<Separator>),
    Module(Box<ModuleInst>),
    /// Wiederholt seinen Inhalt; die Anzahl ist fest oder kommt aus einer Parameter-Ansicht.
    Repeat(Box<Repeat>),
    /// Schaltflaeche, die eine Funktion im Skript der Applikation ausfuehrt.
    Button(Box<Button>),
    Rename { id: String, name: Option<String>, target_id: String, text: String },
}

#[derive(Debug, Serialize)]
pub struct Repeat {
    pub id: String,
    pub name: String,
    pub count: Option<u32>,
    pub param_ref: Option<Idx>,
    pub items: Vec<DynItem>,
}

#[derive(Debug, Serialize)]
pub struct Button {
    pub id: String,
    pub name: Option<String>,
    pub text: String,
    pub cell: Option<String>,
    pub access: Option<Access>,
    pub event_handler: String,
    pub event_handler_online: Option<String>,
    pub event_handler_parameters: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub number: String,
    pub text: String,
    pub text_param_ref: Option<Idx>,
    pub items: Vec<DynItem>,
}

#[derive(Debug, Serialize)]
pub struct Block {
    pub id: String,
    pub name: Option<String>,
    pub text: Option<String>,
    /// Der Block steht nicht als eigene Seite, sondern innerhalb der umgebenden Seite.
    pub inline: bool,
    /// `Grid`/`Table`: Die Inhalte werden ueber `cell` in Zeilen und Spalten angeordnet.
    pub layout: Option<String>,
    pub cell: Option<String>,
    pub show_in_com_object_tree: Option<bool>,
    pub rows: Vec<GridLine>,
    pub columns: Vec<GridLine>,
    pub access: Option<Access>,
    /// Ansicht, die diesen Block als Ganzes darstellt (z. B. Kopfzeile).
    pub param_ref: Option<Idx>,
    pub text_param_ref: Option<Idx>,
    pub items: Vec<DynItem>,
}

/// Zeile oder Spalte eines Blocks mit Tabellenlayout.
#[derive(Debug, Serialize)]
pub struct GridLine {
    pub id: String,
    pub name: Option<String>,
    pub text: Option<String>,
    pub text_param_ref: Option<Idx>,
    /// Nur Spalten.
    pub width: Option<String>,
    /// Nur Zeilen.
    pub collapse_if_empty: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Separator {
    pub id: String,
    pub name: Option<String>,
    pub text: String,
    pub ui_hint: Option<String>,
    pub access: Option<Access>,
    pub cell: Option<String>,
    pub text_param_ref: Option<Idx>,
    pub text_alignment: Option<String>,
    pub horizontal_ruler: Option<bool>,
}

/// Fallunterscheidung ueber den Wert einer Parameter-Ansicht.
#[derive(Debug, Serialize)]
pub struct Choose {
    pub param_ref: Idx,
    pub whens: Vec<When>,
}

#[derive(Debug, Serialize)]
pub struct When {
    /// `default="true"`: gilt, wenn kein anderer Zweig passt.
    pub default: bool,
    /// Der Zweig gilt, wenn eine der Bedingungen zutrifft.
    pub test: Vec<TestTok>,
    pub items: Vec<DynItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TestTok {
    Num(Op, f64),
    Text(String),
}

#[derive(Debug, Serialize)]
pub struct ModuleInst {
    pub id: String,
    pub name: Option<String>,
    pub def: Idx,
    pub args: Vec<ModuleArg>,
}

#[derive(Debug, Serialize)]
pub struct ModuleArg {
    /// Index des Arguments in der Modul-Definition.
    pub argument: Idx,
    pub value: Option<String>,
    pub text: bool,
    /// Der Wert wird aus diesem Allocator vergeben statt fest angegeben.
    pub allocator: Option<Idx>,
    /// In Untermodulen: Argument des umgebenden Moduls, dessen Wert addiert wird.
    pub base_value_arg: Option<String>,
}

// ---------------------------------------------------------------- Uebersetzungen

/// Sprache -> Id -> (Attributname, Text).
#[derive(Debug, Default, Clone, Serialize)]
pub struct Translations {
    pub languages: Vec<Language>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Language {
    pub identifier: String,
    #[serde(skip)]
    pub texts: HashMap<String, Vec<(String, String)>>,
}

impl Translations {
    pub fn get(&self, language: &str, id: &str, attribute: &str) -> Option<&str> {
        let lang = self.languages.iter().find(|l| l.identifier == language)?;
        lang.texts.get(id)?.iter().find(|(a, _)| a == attribute).map(|(_, t)| t.as_str())
    }
}
