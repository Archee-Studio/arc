pub(crate) mod bridge;
pub(crate) mod erc;
pub mod kicad;

use std::collections::BTreeMap;

use crate::ecad::pcb::Net as PcbNet;
use crate::ecad::spice::ir::ECAD_SCHEMA_VERSION;

pub use crate::ecad::schematic::bridge::{to_pcb_netlist, to_spice_netlist};
pub use crate::ecad::schematic::erc::{extract_nets, run_erc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinDirection {
    Input,
    Output,
    Bidirectional,
    PowerIn,
    PowerOut,
    Passive,
}

impl PinDirection {
    #[must_use]
    pub fn as_kicad_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::Bidirectional => "bidirectional",
            Self::PowerIn => "power_in",
            Self::PowerOut => "power_out",
            Self::Passive => "passive",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchPoint {
    pub x_mm: f64,
    pub y_mm: f64,
}

impl SchPoint {
    #[must_use]
    pub const fn new(x_mm: f64, y_mm: f64) -> Self {
        Self { x_mm, y_mm }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub number: String,
    pub name: String,
    pub direction: PinDirection,
    pub offset: SchPoint,
    pub rotation_deg: f64,
    pub no_connect: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub ref_des: String,
    pub lib_id: String,
    pub value: String,
    pub footprint: String,
    pub position: SchPoint,
    pub rotation_deg: f64,
    pub pins: Vec<Pin>,
    pub sheet_path: String,
    pub power_rating_w: Option<f64>,
    pub diode_model: Option<String>,
    pub diode_vf_v: Option<f64>,
}

impl Symbol {
    #[must_use]
    pub fn pin_world_pos(&self, pin: &Pin) -> SchPoint {
        let rad = self.rotation_deg.to_radians();
        let cos_r = rad.cos();
        let sin_r = rad.sin();
        let rx = pin.offset.x_mm * cos_r - pin.offset.y_mm * sin_r;
        let ry = pin.offset.x_mm * sin_r + pin.offset.y_mm * cos_r;
        SchPoint::new(self.position.x_mm + rx, self.position.y_mm + ry)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub start: SchPoint,
    pub end: SchPoint,
    pub sheet_path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetLabel {
    pub name: String,
    pub position: SchPoint,
    pub is_global: bool,
    pub sheet_path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerRail {
    pub name: String,
    pub voltage_v: f64,
    pub position: SchPoint,
    pub sheet_path: String,
    pub is_ground: bool,
    pub is_driven: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetPin {
    pub name: String,
    pub direction: PinDirection,
    pub position: SchPoint,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HierarchicalSheet {
    pub name: String,
    pub filename: String,
    pub parent_path: String,
    pub position: SchPoint,
    pub width_mm: f64,
    pub height_mm: f64,
    pub sheet_pins: Vec<SheetPin>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Schematic {
    pub title: String,
    pub version: String,
    pub symbols: Vec<Symbol>,
    pub wires: Vec<Wire>,
    pub net_labels: Vec<NetLabel>,
    pub power_rails: Vec<PowerRail>,
    pub sheets: Vec<HierarchicalSheet>,
}

impl Schematic {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version: ECAD_SCHEMA_VERSION.to_owned(),
            symbols: Vec::new(),
            wires: Vec::new(),
            net_labels: Vec::new(),
            power_rails: Vec::new(),
            sheets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PinRef {
    pub ref_des: String,
    pub pin_number: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedNet {
    pub name: String,
    pub is_ground: bool,
    pub voltage_v: f64,
    pub pins: Vec<PinRef>,
    pub has_wire_or_label: bool,
    pub has_power_rail: bool,
    pub rail_driven: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErcKind {
    UnconnectedPin,
    FloatingNet,
    DuplicateRefDes,
    OutputToOutputShort,
    MissingPowerRailDriver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErcViolation {
    pub kind: ErcKind,
    pub subject: String,
    pub net_name: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErcReport {
    pub schematic_title: String,
    pub net_count: usize,
    pub violations: Vec<ErcViolation>,
}

impl ErcReport {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    #[must_use]
    pub fn count_by_kind(&self, kind: ErcKind) -> usize {
        self.violations.iter().filter(|v| v.kind == kind).count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PcbNetEntry {
    pub name: String,
    pub peak_voltage_v: f64,
    pub connections: Vec<PinRef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcbComponentEntry {
    pub ref_des: String,
    pub value: String,
    pub footprint: String,
    pub pin_nets: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PcbNetlist {
    pub title: String,
    pub nets: Vec<PcbNetEntry>,
    pub components: Vec<PcbComponentEntry>,
}

impl PcbNetlist {
    #[must_use]
    pub fn to_pcb_nets(&self) -> Vec<PcbNet> {
        self.nets
            .iter()
            .map(|entry| PcbNet {
                name: entry.name.clone(),
                peak_voltage_v: entry.peak_voltage_v,
                max_current_a: 0.0,
                temp_rise_c: 20.0,
                min_width_override_mm: None,
            })
            .collect()
    }
}
