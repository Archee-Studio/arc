use std::f64::consts::PI;
use std::fmt::{self, Write};

use serde::{Deserialize, Serialize};

const IDEAL_UNIT_TIME_S: f64 = 3.0;
const LOW_EFFICIENCY_THRESHOLD: f64 = 0.30;
const INV_3600: f64 = 1.0 / 3600.0;
const INV_60: f64 = 1.0 / 60.0;
const INV_1000: f64 = 0.001;
const INV_FILAMENT_AREA_M: f64 = 1.0 / (PI * 0.875 * 0.875 * 1000.0);
const STATION_COUNT: usize = 10;

const HANDLING_S: [f64; 4] = [1.50, 3.85, 4.00, 4.60];
const SYMMETRY_S: [f64; 3] = [0.00, 0.55, 1.10];
const INSERTION_S: [f64; 4] = [1.50, 2.50, 6.00, 8.00];
const FASTENING_S: [f64; 6] = [0.00, 0.00, 1.50, 4.50, 5.00, 7.00];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandlingClass {
    EasyOneHand,
    TangleNest,
    TwoHandsHeavy,
    DelicateFlexible,
}

impl HandlingClass {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::EasyOneHand => 0,
            Self::TangleNest => 1,
            Self::TwoHandsHeavy => 2,
            Self::DelicateFlexible => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SymmetryClass {
    Axisymmetric,
    TwoFold,
    Asymmetric,
}

impl SymmetryClass {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::Axisymmetric => 0,
            Self::TwoFold => 1,
            Self::Asymmetric => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InsertionClass {
    SelfLocatingSnap,
    DropInClear,
    HoldDownThreaded,
    BlindObstructedPress,
}

impl InsertionClass {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::SelfLocatingSnap => 0,
            Self::DropInClear => 1,
            Self::HoldDownThreaded => 2,
            Self::BlindObstructedPress => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FasteningMethod {
    None,
    SnapFit,
    PressFit,
    Threaded,
    Adhesive,
    Weld,
}

impl FasteningMethod {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::None => 0,
            Self::SnapFit => 1,
            Self::PressFit => 2,
            Self::Threaded => 3,
            Self::Adhesive => 4,
            Self::Weld => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EssentialReason {
    BasePart,
    RelativeMotion,
    DifferentMaterial,
    ServiceAccess,
    NonEssentialConsolidatable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfmaItem {
    pub name: String,
    pub repeat_count: u32,
    pub handling: HandlingClass,
    pub symmetry: SymmetryClass,
    pub insertion: InsertionClass,
    pub fastening: FasteningMethod,
    pub essential: EssentialReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DfmaFindingKind {
    NonEssentialFastener,
    NonEssentialPart,
    ThreadedTimeSink,
    TanglingPart,
    LowEfficiencyAssembly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DfmaFinding {
    pub kind: DfmaFindingKind,
    pub item_name: String,
    pub time_saving_s: f64,
    pub recommendation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DfmaItemScore {
    pub name: String,
    pub repeat_count: u32,
    pub unit_handling_s: f64,
    pub unit_insertion_s: f64,
    pub total_time_s: f64,
    pub essential_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DfmaReport {
    pub total_parts: u32,
    pub min_part_count: u32,
    pub total_handling_s: f64,
    pub total_insertion_s: f64,
    pub total_time_s: f64,
    pub efficiency: f64,
    pub labor_cost: f64,
    pub items: Vec<DfmaItemScore>,
    pub findings: Vec<DfmaFinding>,
}

#[inline]
fn lut(table: &[f64], index: usize) -> f64 {
    table.get(index).copied().unwrap_or(0.0)
}

#[inline]
fn score_item_metrics(item: &DfmaItem) -> (f64, f64, u32) {
    let unit_h = lut(&HANDLING_S, item.handling.code()) + lut(&SYMMETRY_S, item.symmetry.code());
    let unit_i =
        lut(&INSERTION_S, item.insertion.code()) + lut(&FASTENING_S, item.fastening.code());
    let essential_flag = u32::from(item.essential != EssentialReason::NonEssentialConsolidatable);
    (
        unit_h,
        unit_i,
        item.repeat_count.saturating_mul(essential_flag),
    )
}

fn push_finding(
    out: &mut Vec<DfmaFinding>,
    kind: DfmaFindingKind,
    item_name: &str,
    time_saving_s: f64,
    recommendation: &str,
) {
    out.push(DfmaFinding {
        kind,
        item_name: item_name.to_owned(),
        time_saving_s,
        recommendation: recommendation.to_owned(),
    });
}

fn collect_item_findings(
    item: &DfmaItem,
    unit_i: f64,
    item_total_s: f64,
    findings: &mut Vec<DfmaFinding>,
) {
    if item.repeat_count == 0 {
        return;
    }
    let count_f = f64::from(item.repeat_count);
    if item.essential == EssentialReason::NonEssentialConsolidatable {
        if item.fastening == FasteningMethod::Threaded {
            push_finding(
                findings,
                DfmaFindingKind::NonEssentialFastener,
                &item.name,
                item_total_s,
                "eliminate threaded fastener via integral snap-fit",
            );
        } else {
            push_finding(
                findings,
                DfmaFindingKind::NonEssentialPart,
                &item.name,
                item_total_s,
                "consolidate non-essential item into adjacent enclosure",
            );
        }
    } else if item.fastening == FasteningMethod::Threaded {
        let saving = (unit_i - lut(&INSERTION_S, 0)).max(0.0) * count_f;
        push_finding(
            findings,
            DfmaFindingKind::ThreadedTimeSink,
            &item.name,
            saving,
            "replace threaded retention with snap or press pin",
        );
    }
    if item.handling == HandlingClass::TangleNest {
        let saving = (lut(&HANDLING_S, 1) - lut(&HANDLING_S, 0)) * count_f;
        push_finding(
            findings,
            DfmaFindingKind::TanglingPart,
            &item.name,
            saving,
            "redesign geometry or tape-feed to prevent nesting",
        );
    }
}

#[must_use]
pub fn score_assembly(items: &[DfmaItem], labor_rate_per_hr: f64) -> DfmaReport {
    let mut scores = Vec::with_capacity(items.len());
    let mut findings = Vec::new();
    let mut total_parts = 0_u32;
    let mut min_part_count = 0_u32;
    let mut total_handling_s = 0.0;
    let mut total_insertion_s = 0.0;

    for item in items {
        let (unit_h, unit_i, essential_count) = score_item_metrics(item);
        let count_f = f64::from(item.repeat_count);
        let item_h = unit_h * count_f;
        let item_i = unit_i * count_f;
        let item_total_s = item_h + item_i;
        total_parts = total_parts.saturating_add(item.repeat_count);
        min_part_count = min_part_count.saturating_add(essential_count);
        total_handling_s += item_h;
        total_insertion_s += item_i;
        collect_item_findings(item, unit_i, item_total_s, &mut findings);
        scores.push(DfmaItemScore {
            name: item.name.clone(),
            repeat_count: item.repeat_count,
            unit_handling_s: unit_h,
            unit_insertion_s: unit_i,
            total_time_s: item_total_s,
            essential_count,
        });
    }

    let total_time_s = total_handling_s + total_insertion_s;
    let efficiency = if total_time_s > 0.0 && total_parts > 0 {
        (IDEAL_UNIT_TIME_S * f64::from(min_part_count)) / total_time_s
    } else {
        0.0
    };
    let labor_cost = total_time_s * INV_3600 * labor_rate_per_hr.max(0.0);

    if total_parts > 0 && efficiency < LOW_EFFICIENCY_THRESHOLD {
        let saving = (IDEAL_UNIT_TIME_S * f64::from(min_part_count) - total_time_s).abs();
        push_finding(
            &mut findings,
            DfmaFindingKind::LowEfficiencyAssembly,
            "assembly",
            saving,
            "efficiency below 0.30; consolidate fasteners and sub-parts",
        );
    }

    findings.sort_by(|left, right| right.time_saving_s.total_cmp(&left.time_saving_s));
    DfmaReport {
        total_parts,
        min_part_count,
        total_handling_s,
        total_insertion_s,
        total_time_s,
        efficiency,
        labor_cost,
        items: scores,
        findings,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FdmMaterialProps {
    pub density_g_cm3: f64,
    pub cost_per_kg: f64,
    pub max_flow_mm3_s: f64,
}

const FDM_MAT_PROPS: [FdmMaterialProps; 6] = [
    FdmMaterialProps {
        density_g_cm3: 1.24,
        cost_per_kg: 22.0,
        max_flow_mm3_s: 21.0,
    },
    FdmMaterialProps {
        density_g_cm3: 1.27,
        cost_per_kg: 25.0,
        max_flow_mm3_s: 15.0,
    },
    FdmMaterialProps {
        density_g_cm3: 1.04,
        cost_per_kg: 28.0,
        max_flow_mm3_s: 18.0,
    },
    FdmMaterialProps {
        density_g_cm3: 1.07,
        cost_per_kg: 32.0,
        max_flow_mm3_s: 16.0,
    },
    FdmMaterialProps {
        density_g_cm3: 1.15,
        cost_per_kg: 95.0,
        max_flow_mm3_s: 12.0,
    },
    FdmMaterialProps {
        density_g_cm3: 1.21,
        cost_per_kg: 38.0,
        max_flow_mm3_s: 6.0,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FdmMaterial {
    Pla,
    Petg,
    Abs,
    Asa,
    Pa12Cf,
    Tpu95A,
}

impl FdmMaterial {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::Pla => 0,
            Self::Petg => 1,
            Self::Abs => 2,
            Self::Asa => 3,
            Self::Pa12Cf => 4,
            Self::Tpu95A => 5,
        }
    }

    #[must_use]
    pub const fn props(self) -> FdmMaterialProps {
        match self {
            Self::Pla => FDM_MAT_PROPS[0],
            Self::Petg => FDM_MAT_PROPS[1],
            Self::Abs => FDM_MAT_PROPS[2],
            Self::Asa => FDM_MAT_PROPS[3],
            Self::Pa12Cf => FDM_MAT_PROPS[4],
            Self::Tpu95A => FDM_MAT_PROPS[5],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FdmGeometry {
    pub part_volume_mm3: f64,
    pub surface_area_mm2: f64,
    pub z_height_mm: f64,
    pub overhang_area_mm2: f64,
    pub bbox_xy_mm: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FdmSettings {
    pub layer_height_mm: f64,
    pub nozzle_mm: f64,
    pub wall_loops: u32,
    pub top_bottom_layers: u32,
    pub infill_ratio: f64,
    pub print_speed_mm_s: f64,
    pub support_density: f64,
    pub machine_rate_per_hr: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FdmEstimate {
    pub layer_count: u32,
    pub shell_volume_mm3: f64,
    pub infill_volume_mm3: f64,
    pub support_volume_mm3: f64,
    pub total_volume_mm3: f64,
    pub filament_mass_g: f64,
    pub filament_length_m: f64,
    pub effective_flow_mm3_s: f64,
    pub print_time_min: f64,
    pub material_cost: f64,
    pub machine_cost: f64,
    pub total_cost: f64,
}

fn ceil_to_u32(value: f64) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    if value >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    let mut out = 0_u32;
    let mut bit = 1_u32 << 31;
    while bit > 0 {
        let candidate = out | bit;
        if f64::from(candidate) < value {
            out = candidate;
        }
        bit >>= 1;
    }
    out.saturating_add(1)
}

#[must_use]
pub fn estimate_fdm(
    material: FdmMaterial,
    geometry: &FdmGeometry,
    settings: &FdmSettings,
) -> FdmEstimate {
    let mat = FDM_MAT_PROPS
        .get(material.code())
        .copied()
        .unwrap_or(FDM_MAT_PROPS[0]);
    let part_vol = geometry.part_volume_mm3.max(0.0);
    let surf_area = geometry.surface_area_mm2.max(0.0);
    let z_height = geometry.z_height_mm.max(0.0);
    let overhang = geometry.overhang_area_mm2.max(0.0);
    let layer_h = settings.layer_height_mm.max(0.01);
    let nozzle = settings.nozzle_mm.max(0.1);
    let infill = settings.infill_ratio.clamp(0.0, 1.0);
    let speed = settings.print_speed_mm_s.max(1.0);
    let support_den = settings.support_density.clamp(0.0, 1.0);
    let rate_hr = settings.machine_rate_per_hr.max(0.0);

    let layer_count = ceil_to_u32(z_height / layer_h);
    let xy_area =
        (geometry.bbox_xy_mm[0].max(0.0) * geometry.bbox_xy_mm[1].max(0.0)).min(surf_area * 0.5);
    let side_area = (surf_area - 2.0 * xy_area).max(0.0);
    let wall_t = nozzle * f64::from(settings.wall_loops);
    let tb_t = layer_h * f64::from(settings.top_bottom_layers);
    let shell_volume_mm3 = side_area
        .mul_add(wall_t, 2.0 * xy_area * tb_t)
        .min(part_vol);
    let infill_volume_mm3 = (part_vol - shell_volume_mm3).max(0.0) * infill;
    let part_printed_vol = if infill >= 1.0 {
        part_vol
    } else {
        shell_volume_mm3 + infill_volume_mm3
    };
    let support_volume_mm3 = overhang * (z_height * 0.5) * support_den;
    let total_volume_mm3 = part_printed_vol + support_volume_mm3;
    let filament_mass_g = total_volume_mm3 * INV_1000 * mat.density_g_cm3;
    let filament_length_m = total_volume_mm3 * INV_FILAMENT_AREA_M;

    let effective_flow_mm3_s = (speed * layer_h * nozzle * 1.05)
        .min(mat.max_flow_mm3_s)
        .max(0.1);
    let print_time_min = if total_volume_mm3 > 0.0 {
        let extrusion_s = total_volume_mm3 / effective_flow_mm3_s;
        let overhead_s = f64::from(layer_count).mul_add(2.5, 120.0);
        (extrusion_s + overhead_s) * INV_60
    } else {
        0.0
    };
    let material_cost = filament_mass_g * INV_1000 * mat.cost_per_kg;
    let machine_cost = print_time_min * INV_60 * rate_hr;

    FdmEstimate {
        layer_count,
        shell_volume_mm3,
        infill_volume_mm3,
        support_volume_mm3,
        total_volume_mm3,
        filament_mass_g,
        filament_length_m,
        effective_flow_mm3_s,
        print_time_min,
        material_cost,
        machine_cost,
        total_cost: material_cost + machine_cost,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StationKind {
    Saw,
    CncMill,
    CncTurn,
    LaserCut,
    PressBrake,
    FdmPrint,
    Weld,
    InspectCmm,
    Assemble,
    Pack,
}

const STATION_LABELS: [&str; STATION_COUNT] = [
    "Saw",
    "CNC Mill",
    "CNC Turn",
    "Laser Cut",
    "Press Brake",
    "FDM Print",
    "Weld",
    "Inspect CMM",
    "Assemble",
    "Pack",
];
const STATION_RATES: [f64; STATION_COUNT] = [
    55.0, 110.0, 95.0, 120.0, 80.0, 18.0, 85.0, 100.0, 60.0, 40.0,
];

impl StationKind {
    pub const ALL: [Self; STATION_COUNT] = [
        Self::Saw,
        Self::CncMill,
        Self::CncTurn,
        Self::LaserCut,
        Self::PressBrake,
        Self::FdmPrint,
        Self::Weld,
        Self::InspectCmm,
        Self::Assemble,
        Self::Pack,
    ];

    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Self::Saw => 0,
            Self::CncMill => 1,
            Self::CncTurn => 2,
            Self::LaserCut => 3,
            Self::PressBrake => 4,
            Self::FdmPrint => 5,
            Self::Weld => 6,
            Self::InspectCmm => 7,
            Self::Assemble => 8,
            Self::Pack => 9,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        STATION_LABELS.get(self.code()).copied().unwrap_or("")
    }

    #[must_use]
    pub fn default_rate_per_hr(self) -> f64 {
        lut(&STATION_RATES, self.code())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InspectionGate {
    None,
    FirstArticle,
    InProcess,
    FinalQms,
}

impl InspectionGate {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::FirstArticle => "FAI",
            Self::InProcess => "In-Process",
            Self::FinalQms => "Final QMS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessStep {
    pub op_code: String,
    pub name: String,
    pub station: StationKind,
    pub setup_min: f64,
    pub cycle_min: f64,
    pub scrap_rate: f64,
    pub inspection_gate: InspectionGate,
    pub rate_per_hr: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutedStep {
    pub op_code: String,
    pub name: String,
    pub station: StationKind,
    pub start_qty: u32,
    pub good_qty: u32,
    pub setup_min: f64,
    pub run_min: f64,
    pub total_min: f64,
    pub cost: f64,
    pub inspection_gate: InspectionGate,
    pub is_bottleneck: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StationLoad {
    pub station: StationKind,
    pub total_min: f64,
    pub cost: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingPlan {
    pub target_qty: u32,
    pub start_qty: u32,
    pub total_setup_min: f64,
    pub total_run_min: f64,
    pub total_lead_min: f64,
    pub total_cost: f64,
    pub bottleneck_op: String,
    pub bottleneck_min: f64,
    pub steps: Vec<RoutedStep>,
    pub station_loads: Vec<StationLoad>,
}

fn cascade_quantities(steps: &[ProcessStep], target_qty: u32) -> Vec<(u32, u32)> {
    let mut pairs = vec![(0_u32, 0_u32); steps.len()];
    let mut needed = target_qty;
    for (step, slot) in steps.iter().rev().zip(pairs.iter_mut().rev()) {
        let scrap = step.scrap_rate.clamp(0.0, 0.95);
        let start = if needed == 0 {
            0
        } else if scrap <= 0.0 {
            needed
        } else {
            ceil_to_u32(f64::from(needed) / (1.0 - scrap))
        };
        *slot = (start, needed);
        needed = start;
    }
    pairs
}

#[must_use]
pub fn plan_routing(steps: &[ProcessStep], target_qty: u32) -> RoutingPlan {
    let qty_pairs = cascade_quantities(steps, target_qty);
    let mut routed = Vec::with_capacity(steps.len());
    let mut station_min = [0.0; STATION_COUNT];
    let mut station_cost = [0.0; STATION_COUNT];
    let mut total_setup_min = 0.0;
    let mut total_run_min = 0.0;
    let mut total_cost = 0.0;
    let mut bottleneck_idx = None;
    let mut bottleneck_min = -1.0;

    for (idx, (step, &(step_start, step_good))) in steps.iter().zip(qty_pairs.iter()).enumerate() {
        let setup_min = step.setup_min.max(0.0);
        let run_min = step.cycle_min.max(0.0) * f64::from(step_start);
        let total_min = setup_min + run_min;
        let rate_hr = if step.rate_per_hr > 0.0 {
            step.rate_per_hr
        } else {
            step.station.default_rate_per_hr()
        };
        let cost = total_min * INV_60 * rate_hr;
        total_setup_min += setup_min;
        total_run_min += run_min;
        total_cost += cost;
        let sc = step.station.code();
        if let Some(slot) = station_min.get_mut(sc) {
            *slot += total_min;
        }
        if let Some(slot) = station_cost.get_mut(sc) {
            *slot += cost;
        }
        if total_min > bottleneck_min {
            bottleneck_min = total_min;
            bottleneck_idx = Some(idx);
        }
        routed.push(RoutedStep {
            op_code: step.op_code.clone(),
            name: step.name.clone(),
            station: step.station,
            start_qty: step_start,
            good_qty: step_good,
            setup_min,
            run_min,
            total_min,
            cost,
            inspection_gate: step.inspection_gate,
            is_bottleneck: false,
        });
    }

    let mut bottleneck_op = String::new();
    let mut reported_bn_min = 0.0;
    if let Some(idx) = bottleneck_idx
        && let Some(step) = routed.get_mut(idx)
    {
        step.is_bottleneck = true;
        bottleneck_op.clone_from(&step.op_code);
        reported_bn_min = step.total_min;
    }

    let mut station_loads = Vec::new();
    for ((station, &mins), &cost) in StationKind::ALL
        .iter()
        .zip(station_min.iter())
        .zip(station_cost.iter())
    {
        if mins > 0.0 || cost > 0.0 {
            station_loads.push(StationLoad {
                station: *station,
                total_min: mins,
                cost,
            });
        }
    }
    let start_qty = routed.first().map_or(target_qty, |step| step.start_qty);
    RoutingPlan {
        target_qty,
        start_qty,
        total_setup_min,
        total_run_min,
        total_lead_min: total_setup_min + total_run_min,
        total_cost,
        bottleneck_op,
        bottleneck_min: reported_bn_min,
        steps: routed,
        station_loads,
    }
}

fn push_fmt(out: &mut String, args: fmt::Arguments<'_>) -> bool {
    out.write_fmt(args).is_ok()
}

#[must_use]
pub fn format_routing_markdown(plan: &RoutingPlan) -> String {
    let mut out = String::new();
    out.push_str("| Op | Operation | Station | Start Qty | Good Qty | Setup (min) | Run (min) | Total (min) | Gate | Cost ($) | Bottleneck |\n");
    out.push_str("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | --- |\n");
    for step in &plan.steps {
        let mark = if step.is_bottleneck { "YES" } else { "-" };
        if !push_fmt(
            &mut out,
            format_args!(
                "| {} | {} | {} | {} | {} | {:.1} | {:.1} | {:.1} | {} | {:.2} | {} |\n",
                step.op_code,
                step.name,
                step.station.label(),
                step.start_qty,
                step.good_qty,
                step.setup_min,
                step.run_min,
                step.total_min,
                step.inspection_gate.label(),
                step.cost,
                mark,
            ),
        ) {
            return out;
        }
    }
    let _done = push_fmt(
        &mut out,
        format_args!(
            "\nTarget Qty: {} | Start Qty: {} | Lead Time: {:.1} min | Bottleneck: {} ({:.1} min) | Total Cost: ${:.2}\n",
            plan.target_qty,
            plan.start_qty,
            plan.total_lead_min,
            plan.bottleneck_op,
            plan.bottleneck_min,
            plan.total_cost,
        ),
    );
    out
}

#[cfg(test)]
#[path = "dfma.test.rs"]
mod tests;
