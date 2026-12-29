use arc_compiler::provenance::{NormRef, parse_norm_ref};

use crate::ecad::pcb::drc::{DrcViolation, ViolationKind};
use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::ir::{Point2D, Stackup};

pub const IPC2223_MIN_STATIC_BEND_RATIO: f64 = 10.0;
pub const IPC2223_MIN_MULTILAYER_BEND_RATIO: f64 = 20.0;
pub const IPC2223_MIN_DYNAMIC_BEND_RATIO: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoardConstruction {
    Rigid,
    Flex,
    RigidFlex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlexLayerKind {
    PolyimideCore,
    PolyimideCoverlay,
    Adhesive,
    Stiffener,
    Copper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BendMode {
    Static,
    Dynamic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlexLayer {
    pub name: String,
    pub kind: FlexLayerKind,
    pub thickness_mm: f64,
}

impl FlexLayer {
    pub fn validate(&self) -> Result<(), PcbError> {
        if self.name.trim().is_empty() {
            return Err(PcbError::InvalidGeometry {
                reason: "flex layer name must not be empty".to_owned(),
            });
        }
        require_positive_mm(self.thickness_mm, "flex_layer.thickness_mm")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlexZone {
    pub name: String,
    pub construction: BoardConstruction,
    pub bend_mode: BendMode,
    pub bend_radius_mm: f64,
    pub flex_thickness_mm: f64,
    pub copper_layers_in_bend: u32,
    pub min_stiffener_keepout_mm: f64,
    pub position: Point2D,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BendCheckResult {
    pub zone_name: String,
    pub measured_radius_mm: f64,
    pub min_required_radius_mm: f64,
    pub thickness_mm: f64,
    pub ratio: f64,
    pub min_ratio: f64,
    pub passed: bool,
    pub norm_ref: NormRef,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RigidFlexStackup {
    pub name: String,
    pub construction: BoardConstruction,
    pub rigid_stackup: Option<Stackup>,
    pub flex_layers: Vec<FlexLayer>,
    pub flex_zones: Vec<FlexZone>,
}

impl RigidFlexStackup {
    #[must_use]
    pub fn new_flex(
        name: impl Into<String>,
        flex_layers: Vec<FlexLayer>,
        flex_zones: Vec<FlexZone>,
    ) -> Self {
        Self {
            name: name.into(),
            construction: BoardConstruction::Flex,
            rigid_stackup: None,
            flex_layers,
            flex_zones,
        }
    }

    #[must_use]
    pub fn new_rigid_flex(
        name: impl Into<String>,
        rigid_stackup: Stackup,
        flex_layers: Vec<FlexLayer>,
        flex_zones: Vec<FlexZone>,
    ) -> Self {
        Self {
            name: name.into(),
            construction: BoardConstruction::RigidFlex,
            rigid_stackup: Some(rigid_stackup),
            flex_layers,
            flex_zones,
        }
    }

    #[must_use]
    pub fn total_rigid_thickness_mm(&self) -> f64 {
        self.rigid_stackup
            .as_ref()
            .map_or(0.0, Stackup::total_thickness_mm)
    }

    #[must_use]
    pub fn total_flex_thickness_mm(&self) -> f64 {
        self.flex_layers
            .iter()
            .filter(|layer| layer.kind != FlexLayerKind::Stiffener)
            .map(|layer| layer.thickness_mm)
            .sum()
    }

    #[must_use]
    pub fn total_stiffened_thickness_mm(&self) -> f64 {
        self.flex_layers.iter().map(|layer| layer.thickness_mm).sum()
    }

    pub fn validate(&self) -> Result<(), PcbError> {
        if self.name.trim().is_empty() {
            return Err(PcbError::InvalidGeometry {
                reason: "rigid-flex stackup name must not be empty".to_owned(),
            });
        }
        for layer in &self.flex_layers {
            layer.validate()?;
        }
        for zone in &self.flex_zones {
            if zone.name.trim().is_empty() {
                return Err(PcbError::InvalidGeometry {
                    reason: "flex zone name must not be empty".to_owned(),
                });
            }
            require_positive_mm(zone.bend_radius_mm, "flex_zone.bend_radius_mm")?;
            require_positive_mm(zone.flex_thickness_mm, "flex_zone.flex_thickness_mm")?;
            if !zone.min_stiffener_keepout_mm.is_finite() || zone.min_stiffener_keepout_mm < 0.0 {
                return Err(PcbError::InvalidGeometry {
                    reason: format!(
                        "flex zone '{}' has invalid stiffener keepout {}",
                        zone.name, zone.min_stiffener_keepout_mm
                    ),
                });
            }
        }
        Ok(())
    }

    pub fn check_bend_radii(&self) -> Result<Vec<BendCheckResult>, PcbError> {
        self.validate()?;
        let mut results = Vec::with_capacity(self.flex_zones.len());
        for zone in &self.flex_zones {
            results.push(check_bend_radius(zone)?);
        }
        Ok(results)
    }

    pub fn check_flex_drc(&self) -> Result<Vec<DrcViolation>, PcbError> {
        let checks = self.check_bend_radii()?;
        let mut violations = Vec::new();
        for (zone, res) in self.flex_zones.iter().zip(checks) {
            if !res.passed {
                violations.push(DrcViolation {
                    kind: ViolationKind::BendRadius,
                    layer: "FLEX".to_owned(),
                    net_a: zone.name.clone(),
                    net_b: None,
                    position: zone.position,
                    measured_mm: res.measured_radius_mm,
                    required_mm: res.min_required_radius_mm,
                    norm_ref: res.norm_ref,
                    message: format!(
                        "flex zone '{}' bend radius {:.4} mm < IPC-2223 {:.4} mm ({:.1}x {:.4} mm)",
                        zone.name,
                        res.measured_radius_mm,
                        res.min_required_radius_mm,
                        res.min_ratio,
                        res.thickness_mm
                    ),
                });
            }
        }
        Ok(violations)
    }
}

pub fn norm_ref_ipc2223_bend() -> Result<NormRef, PcbError> {
    Ok(parse_norm_ref("IPC-2223#5.2.3")?)
}

#[must_use]
pub fn ipc2223_min_bend_ratio(mode: BendMode, copper_layers: u32) -> f64 {
    match mode {
        BendMode::Dynamic => IPC2223_MIN_DYNAMIC_BEND_RATIO,
        BendMode::Static => {
            if copper_layers > 2 {
                IPC2223_MIN_MULTILAYER_BEND_RATIO
            } else {
                IPC2223_MIN_STATIC_BEND_RATIO
            }
        }
    }
}

pub fn ipc2223_min_bend_radius_mm(
    thickness_mm: f64,
    mode: BendMode,
    copper_layers: u32,
) -> Result<f64, PcbError> {
    require_positive_mm(thickness_mm, "flex_thickness_mm")?;
    if copper_layers == 0 {
        return Err(PcbError::InvalidGeometry {
            reason: "flex bend zone must have at least one copper layer".to_owned(),
        });
    }
    let ratio = ipc2223_min_bend_ratio(mode, copper_layers);
    let min_radius = ratio * thickness_mm;
    if !min_radius.is_finite() {
        return Err(PcbError::NonFiniteValue {
            context: "ipc2223_min_bend_radius_mm",
        });
    }
    Ok(min_radius)
}

pub fn check_bend_radius(zone: &FlexZone) -> Result<BendCheckResult, PcbError> {
    require_positive_mm(zone.bend_radius_mm, "bend_radius_mm")?;
    let min_ratio = ipc2223_min_bend_ratio(zone.bend_mode, zone.copper_layers_in_bend);
    let min_required_radius_mm = ipc2223_min_bend_radius_mm(
        zone.flex_thickness_mm,
        zone.bend_mode,
        zone.copper_layers_in_bend,
    )?;
    let ratio = zone.bend_radius_mm / zone.flex_thickness_mm;
    if !ratio.is_finite() {
        return Err(PcbError::NonFiniteValue {
            context: "bend_radius_ratio",
        });
    }
    let passed = zone.bend_radius_mm + 1e-9 >= min_required_radius_mm;
    let norm_ref = norm_ref_ipc2223_bend()?;
    Ok(BendCheckResult {
        zone_name: zone.name.clone(),
        measured_radius_mm: zone.bend_radius_mm,
        min_required_radius_mm,
        thickness_mm: zone.flex_thickness_mm,
        ratio,
        min_ratio,
        passed,
        norm_ref,
    })
}

fn require_positive_mm(value: f64, name: &'static str) -> Result<(), PcbError> {
    if !value.is_finite() {
        return Err(PcbError::NonFiniteValue { context: name });
    }
    if value <= 0.0 {
        return Err(PcbError::NonPositiveValue {
            name,
            value: format!("{value}"),
        });
    }
    Ok(())
}
