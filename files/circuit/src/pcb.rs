mod arcl;
mod firmware;
mod kicad;
mod sexpr;

use std::path::Path;

use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use arcl::generate_enclosure_arcl;
pub use firmware::{FirmwarePinMap, FirmwareTarget, PinAssignment, generate_firmware_bundle};
pub use kicad::parse_kicad_pcb;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PcbError {
    #[error("pcb parse error: {0}")]
    Parse(String),
    #[error("pcb io error: {0}")]
    Io(String),
    #[error("unsupported pcb format: {0}")]
    Unsupported(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PcbEdge {
    North,
    South,
    East,
    West,
}

impl PcbEdge {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PcbSide {
    #[default]
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbMountHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub drill_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbPort {
    pub name: String,
    pub kind: String,
    pub edge: PcbEdge,
    pub offset_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    #[serde(default)]
    pub z_offset_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbKeepout {
    pub name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub z_height_mm: f64,
    #[serde(default)]
    pub side: PcbSide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbThermalZone {
    pub name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub power_w: f64,
    #[serde(default = "default_max_temp")]
    pub max_temp_c: f64,
}

const fn default_max_temp() -> f64 {
    85.0
}

const fn default_thickness() -> f64 {
    1.6
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbSpec {
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    #[serde(default = "default_thickness")]
    pub thickness_mm: f64,
    #[serde(default)]
    pub origin_mm: [f64; 2],
    #[serde(default)]
    pub mounting_holes: Vec<PcbMountHole>,
    #[serde(default)]
    pub ports: Vec<PcbPort>,
    #[serde(default)]
    pub keepouts: Vec<PcbKeepout>,
    #[serde(default)]
    pub thermal_zones: Vec<PcbThermalZone>,
    #[serde(default)]
    pub tallest_component_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnclosureOpts {
    pub wall_mm: f64,
    pub clearance_mm: f64,
    pub standoff_h_mm: f64,
    pub lid_clearance_mm: f64,
    pub port_margin_mm: f64,
    pub material: String,
}

impl Default for EnclosureOpts {
    fn default() -> Self {
        Self {
            wall_mm: 2.5,
            clearance_mm: 1.5,
            standoff_h_mm: 5.0,
            lid_clearance_mm: 3.0,
            port_margin_mm: 0.6,
            material: "6061".to_owned(),
        }
    }
}

#[derive(Deserialize)]
struct JsonBoard {
    width_mm: f64,
    height_mm: f64,
    #[serde(default = "default_thickness")]
    thickness_mm: f64,
    #[serde(default)]
    origin_mm: [f64; 2],
}

#[derive(Deserialize)]
struct JsonManifest {
    #[serde(default)]
    name: Option<String>,
    board: JsonBoard,
    #[serde(default)]
    mounting_holes: Vec<PcbMountHole>,
    #[serde(default)]
    ports: Vec<PcbPort>,
    #[serde(default)]
    keepouts: Vec<PcbKeepout>,
    #[serde(default)]
    thermal_zones: Vec<PcbThermalZone>,
    #[serde(default)]
    tallest_component_mm: Option<f64>,
}

pub(crate) fn compute_tallest(keepouts: &[PcbKeepout], ports: &[PcbPort]) -> f64 {
    let mut tallest = 2.0_f64;
    for k in keepouts {
        if k.side == PcbSide::Top && k.z_height_mm.is_finite() {
            tallest = tallest.max(k.z_height_mm);
        }
    }
    for p in ports {
        let top = p.z_offset_mm + p.height_mm;
        if top.is_finite() {
            tallest = tallest.max(top);
        }
    }
    tallest
}

fn validate_positive(name: &str, value: f64) -> Result<(), PcbError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(PcbError::Parse(format!(
            "{name} must be positive and finite"
        )));
    }
    Ok(())
}

pub fn parse_pcb_json(src: &str, name_hint: &str) -> Result<PcbSpec, PcbError> {
    let manifest: JsonManifest =
        serde_json::from_str(src).map_err(|err| PcbError::Parse(err.to_string()))?;
    validate_positive("board.width_mm", manifest.board.width_mm)?;
    validate_positive("board.height_mm", manifest.board.height_mm)?;
    validate_positive("board.thickness_mm", manifest.board.thickness_mm)?;
    let tallest = manifest
        .tallest_component_mm
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| compute_tallest(&manifest.keepouts, &manifest.ports));
    let name = manifest
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| name_hint.to_owned());
    Ok(PcbSpec {
        name,
        width_mm: manifest.board.width_mm,
        height_mm: manifest.board.height_mm,
        thickness_mm: manifest.board.thickness_mm,
        origin_mm: manifest.board.origin_mm,
        mounting_holes: manifest.mounting_holes,
        ports: manifest.ports,
        keepouts: manifest.keepouts,
        thermal_zones: manifest.thermal_zones,
        tallest_component_mm: tallest,
    })
}

#[must_use]
pub fn is_pcb_file(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    lower.ends_with(".kicad_pcb") || lower.ends_with(".pcb.json")
}

pub fn parse_pcb_file(path: &Path) -> Result<PcbSpec, PcbError> {
    let raw = std::fs::read_to_string(path)
        .map_err(|err| PcbError::Io(format!("{}: {err}", path.display())))?;
    let stem = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("board")
        .trim_end_matches(".kicad_pcb")
        .trim_end_matches(".pcb.json")
        .trim_end_matches(".json");
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".kicad_pcb") {
        parse_kicad_pcb(&raw, stem)
    } else if lower.ends_with(".json") {
        parse_pcb_json(&raw, stem)
    } else {
        Err(PcbError::Unsupported(path.display().to_string()))
    }
}

#[must_use]
pub fn board_summary(board: &PcbSpec) -> String {
    let mut out = String::new();
    out.line(format_args!(
        "pcb {}: {:.2} x {:.2} x {:.2} mm (origin [{:.2}, {:.2}], tallest {:.2} mm)",
        board.name,
        board.width_mm,
        board.height_mm,
        board.thickness_mm,
        board.origin_mm[0],
        board.origin_mm[1],
        board.tallest_component_mm
    ));
    out.line(format_args!(
        "  mounting holes: {}, edge ports: {}, keepouts: {}, thermal zones: {}",
        board.mounting_holes.len(),
        board.ports.len(),
        board.keepouts.len(),
        board.thermal_zones.len()
    ));
    for (idx, h) in board.mounting_holes.iter().enumerate() {
        let lbl = h.label.as_deref().unwrap_or("M");
        out.line(format_args!(
            "  hole[{idx}] {lbl}: ({:.2}, {:.2}) mm, drill {:.2} mm",
            h.x_mm - board.origin_mm[0],
            h.y_mm - board.origin_mm[1],
            h.drill_mm
        ));
    }
    for p in &board.ports {
        out.line(format_args!(
            "  port {} ({}): {} edge @ {:.2} mm, {:.2} x {:.2} mm",
            p.name,
            p.kind,
            p.edge.as_str(),
            p.offset_mm,
            p.width_mm,
            p.height_mm
        ));
    }
    for z in &board.thermal_zones {
        out.line(format_args!(
            "  thermal {}: ({:.2}, {:.2}) {:.2} x {:.2} mm, {:.2} W (max {:.1} C)",
            z.name, z.x_mm, z.y_mm, z.width_mm, z.height_mm, z.power_w, z.max_temp_c
        ));
    }
    out
}

#[cfg(test)]
#[path = "pcb.test.rs"]
mod tests;
