//! Ladeschritte (`LdCtrl*`), wie sie in Applikationen und in `knx_master.xml` stehen.
//!
//! Eine Ladeprozedur ist die Folge von Schritten, mit der ein Geraet programmiert wird.
//! Je nach `LoadProcedureStyle` der Applikation kommt sie aus der Applikation
//! (`ProductProcedure`), aus dem Master (`DefaultProcedure`) oder aus beiden
//! (`MergedProcedure`: der Master gibt das Geruest vor, `LdCtrlMerge` markiert die Stellen,
//! an denen die Schritte der Applikation mit gleicher `MergeId` eingesetzt werden).

use serde::Serialize;

use crate::diag::Cx;
use crate::xml::El;

/// Auf welches Ladeobjekt sich ein Schritt bezieht. Aeltere Systeme zaehlen die
/// Ladezustandsmaschinen durch (`LsmIdx`), neuere benennen Objekttyp und Vorkommen.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Target {
    pub lsm_idx: Option<u32>,
    pub obj_idx: Option<u32>,
    pub obj_type: Option<u32>,
    pub occurrence: Option<u32>,
    /// In Modulen: Argument, dessen Wert zum Vorkommen addiert wird.
    pub base_occurrence_arg: Option<String>,
}

impl Target {
    fn read(e: &El, cx: &mut Cx) -> Self {
        Target {
            lsm_idx: e.num("LsmIdx", cx),
            obj_idx: e.num("ObjIdx", cx),
            obj_type: e.num("ObjType", cx),
            occurrence: e.num("Occurrence", cx),
            base_occurrence_arg: e.opt_string("BaseOccurrence"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Step {
    Connect,
    Disconnect,
    Restart,
    Unload { target: Target },
    Load { target: Target },
    LoadCompleted { target: Target },
    AbsSegment { lsm_idx: u32, seg_type: u32, address: u32, size: u32, access: u32, mem_type: u32, seg_flags: u32 },
    RelSegment { target: Target, size: u32, mode: u32, fill: u32 },
    TaskSegment { lsm_idx: u32, address: u32 },
    TaskPtr { lsm_idx: u32, init_ptr: u32, save_ptr: u32, serial_ptr: u32 },
    TaskCtrl1 { lsm_idx: u32, address: u32, count: u32 },
    TaskCtrl2 { lsm_idx: u32, address: u32, callback: u32, seg0: u32, seg1: u32 },
    WriteMem { address_space: Option<String>, address: u32, size: u32, verify: bool, inline_data: Option<Vec<u8>> },
    /// `invert`: Der Schritt gilt als erfuellt, wenn der Vergleich NICHT passt.
    CompareMem { address: u32, size: u32, inline_data: Vec<u8>, mask: Option<Vec<u8>>, invert: bool },
    LoadImageMem { address: u32, size: u32 },
    CompareRelMem { target: Target, offset: u32, size: u32, inline_data: Vec<u8>, mask: Option<Vec<u8>>, invert: bool },
    WriteRelMem { target: Target, offset: u32, size: u32, verify: bool, inline_data: Option<Vec<u8>> },
    WriteProp {
        target: Target,
        prop_id: u32,
        start_element: Option<u32>,
        count: Option<u32>,
        verify: bool,
        inline_data: Option<Vec<u8>>,
    },
    CompareProp {
        target: Target,
        prop_id: u32,
        start_element: Option<u32>,
        count: Option<u32>,
        inline_data: Vec<u8>,
        /// Nur die gesetzten Bits werden verglichen.
        mask: Option<Vec<u8>>,
        invert: bool,
    },
    LoadImageProp { target: Target, prop_id: u32, start_element: Option<u32>, count: Option<u32> },
    /// Legt eine Property im Geraet an bzw. beschreibt sie.
    DeclarePropDesc {
        target: Target,
        prop_id: u32,
        prop_type: String,
        max_elements: u32,
        read_access: u32,
        write_access: u32,
        writable: bool,
    },
    /// Ruft eine Funktions-Property im Geraet auf.
    InvokeFunctionProp { target: Target, prop_id: u32, inline_data: Vec<u8> },
    /// Fortschrittsmeldung fuer den Benutzer.
    ProgressText { message_ref: String },
    Delay { milliseconds: u32 },
    SetControlVariable { name: String, value: bool },
    MapError { original: u32, mapped: u32 },
    ClearLcFilterTable { use_function_prop: Option<bool> },
    MasterReset { erase_code: u32, channel_number: u32 },
    /// Einsetzstelle fuer die Schritte der Applikation (nur im Master).
    Merge { merge_id: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LdStep {
    /// Fuer welche Download-Art der Schritt gilt (`AppliesTo`), falls angegeben.
    pub applies_to: Option<String>,
    pub step: Step,
    /// Was bei einem Fehler dieses Schritts geschehen soll.
    pub on_error: Vec<OnError>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OnError {
    pub cause: String,
    pub ignore: bool,
    pub message_ref: Option<String>,
}

/// Liest einen Ladeschritt. Liefert `None`, wenn das Element kein bekannter Schritt ist;
/// der Aufrufer meldet es dann als unbekannt.
pub fn read_step(e: &El, cx: &mut Cx) -> Option<LdStep> {
    let applies_to = e.opt_string("AppliesTo");
    let step = match e.name() {
        "LdCtrlConnect" => Step::Connect,
        "LdCtrlDisconnect" => Step::Disconnect,
        "LdCtrlRestart" => Step::Restart,
        "LdCtrlUnload" => Step::Unload { target: Target::read(e, cx) },
        "LdCtrlLoad" => Step::Load { target: Target::read(e, cx) },
        "LdCtrlLoadCompleted" => Step::LoadCompleted { target: Target::read(e, cx) },
        "LdCtrlAbsSegment" => Step::AbsSegment {
            lsm_idx: e.req_num("LsmIdx", cx),
            seg_type: e.req_num("SegType", cx),
            address: e.req_num("Address", cx),
            size: e.req_num("Size", cx),
            access: e.req_num("Access", cx),
            mem_type: e.req_num("MemType", cx),
            seg_flags: e.req_num("SegFlags", cx),
        },
        "LdCtrlRelSegment" => Step::RelSegment {
            target: Target::read(e, cx),
            size: e.req_num("Size", cx),
            mode: e.req_num("Mode", cx),
            fill: e.req_num("Fill", cx),
        },
        "LdCtrlTaskSegment" => Step::TaskSegment { lsm_idx: e.req_num("LsmIdx", cx), address: e.req_num("Address", cx) },
        "LdCtrlTaskPtr" => Step::TaskPtr {
            lsm_idx: e.req_num("LsmIdx", cx),
            init_ptr: e.req_num("InitPtr", cx),
            save_ptr: e.req_num("SavePtr", cx),
            serial_ptr: e.req_num("SerialPtr", cx),
        },
        "LdCtrlTaskCtrl1" => Step::TaskCtrl1 {
            lsm_idx: e.req_num("LsmIdx", cx),
            address: e.req_num("Address", cx),
            count: e.req_num("Count", cx),
        },
        "LdCtrlTaskCtrl2" => Step::TaskCtrl2 {
            lsm_idx: e.req_num("LsmIdx", cx),
            address: e.req_num("Address", cx),
            callback: e.req_num("Callback", cx),
            seg0: e.req_num("Seg0", cx),
            seg1: e.req_num("Seg1", cx),
        },
        "LdCtrlWriteMem" => Step::WriteMem {
            address_space: e.opt_string("AddressSpace"),
            address: e.req_num("Address", cx),
            size: e.req_num("Size", cx),
            verify: e.flag("Verify", cx).unwrap_or(false),
            inline_data: e.hex("InlineData", cx),
        },
        "LdCtrlCompareMem" => Step::CompareMem {
            address: e.req_num("Address", cx),
            size: e.req_num("Size", cx),
            inline_data: e.hex("InlineData", cx).unwrap_or_default(),
            mask: e.hex("Mask", cx),
            invert: e.flag("Invert", cx).unwrap_or(false),
        },
        "LdCtrlLoadImageMem" => Step::LoadImageMem { address: e.req_num("Address", cx), size: e.req_num("Size", cx) },
        "LdCtrlCompareRelMem" => Step::CompareRelMem {
            target: Target::read(e, cx),
            offset: e.req_num("Offset", cx),
            size: e.req_num("Size", cx),
            inline_data: e.hex("InlineData", cx).unwrap_or_default(),
            mask: e.hex("Mask", cx),
            invert: e.flag("Invert", cx).unwrap_or(false),
        },
        "LdCtrlWriteRelMem" => Step::WriteRelMem {
            target: Target::read(e, cx),
            offset: e.req_num("Offset", cx),
            size: e.req_num("Size", cx),
            verify: e.flag("Verify", cx).unwrap_or(false),
            inline_data: e.hex("InlineData", cx),
        },
        "LdCtrlWriteProp" => Step::WriteProp {
            target: Target::read(e, cx),
            prop_id: e.req_num("PropId", cx),
            start_element: e.num("StartElement", cx),
            count: e.num("Count", cx),
            verify: e.flag("Verify", cx).unwrap_or(false),
            inline_data: e.hex("InlineData", cx),
        },
        "LdCtrlCompareProp" => Step::CompareProp {
            target: Target::read(e, cx),
            prop_id: e.req_num("PropId", cx),
            start_element: e.num("StartElement", cx),
            count: e.num("Count", cx),
            inline_data: e.hex("InlineData", cx).unwrap_or_default(),
            mask: e.hex("Mask", cx),
            invert: e.flag("Invert", cx).unwrap_or(false),
        },
        "LdCtrlLoadImageProp" => Step::LoadImageProp {
            target: Target::read(e, cx),
            prop_id: e.req_num("PropId", cx),
            start_element: e.num("StartElement", cx),
            count: e.num("Count", cx),
        },
        "LdCtrlDeclarePropDesc" => Step::DeclarePropDesc {
            target: Target::read(e, cx),
            prop_id: e.req_num("PropId", cx),
            prop_type: e.req_string("PropType", cx),
            max_elements: e.req_num("MaxElements", cx),
            read_access: e.req_num("ReadAccess", cx),
            write_access: e.req_num("WriteAccess", cx),
            writable: e.flag("Writable", cx).unwrap_or(false),
        },
        "LdCtrlInvokeFunctionProp" => Step::InvokeFunctionProp {
            target: Target::read(e, cx),
            prop_id: e.req_num("PropId", cx),
            inline_data: e.hex("InlineData", cx).unwrap_or_default(),
        },
        "LdCtrlProgressText" => Step::ProgressText { message_ref: e.req_string("MessageRef", cx) },
        "LdCtrlDelay" => Step::Delay { milliseconds: e.req_num("MilliSeconds", cx) },
        "LdCtrlSetControlVariable" => {
            Step::SetControlVariable { name: e.req_string("Name", cx), value: e.flag("Value", cx).unwrap_or(false) }
        }
        "LdCtrlMapError" => {
            Step::MapError { original: e.req_num("OriginalError", cx), mapped: e.req_num("MappedError", cx) }
        }
        "LdCtrlClearLCFilterTable" => Step::ClearLcFilterTable { use_function_prop: e.flag("UseFunctionProp", cx) },
        "LdCtrlMasterReset" => {
            Step::MasterReset { erase_code: e.req_num("EraseCode", cx), channel_number: e.req_num("ChannelNumber", cx) }
        }
        "LdCtrlMerge" => Step::Merge { merge_id: e.req_num("MergeId", cx) },
        _ => return None,
    };
    cx.note("Ladeschritt", e.name());
    e.done(cx);
    let mut on_error = Vec::new();
    for k in e.kids() {
        if k.name() != "OnError" {
            k.unknown(cx);
            continue;
        }
        on_error.push(OnError {
            cause: k.req_string("Cause", cx),
            ignore: k.flag("Ignore", cx).unwrap_or(false),
            message_ref: k.opt_string("MessageRef"),
        });
        k.leaf(cx);
    }
    Some(LdStep { applies_to, step, on_error })
}
