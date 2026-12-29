use arc_kernel::geom::Aabb3;
use arc_kernel::mesh::{Lbvh, TessOptions, tessellate_solid};
use arc_compiler::provenance::{NormRef, parse_norm_ref};
use arc_kernel::units::{Dims, Quantity, Unit};

use crate::bim::error::BimError;
use crate::bim::model::{BuildingModel, ElementKind, StructuralElement};

pub const NORM_TCVN_SLENDERNESS: &str = "TCVN 5575:2012#7.4.1";
pub const NORM_EC3_AXIAL: &str = "EN 1993-1-1:2005#6.2.4";
pub const DEFAULT_GAMMA_M: f64 = 1.05;
pub const DEFAULT_CLASH_TOL_M: f64 = 1e-3;

const EPS: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq)]
pub struct SlendernessCheck {
    pub element_id: u64,
    pub name: String,
    pub lambda: f64,
    pub lambda_max: f64,
    pub passed: bool,
    pub norm_ref: NormRef,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AxialCheck {
    pub element_id: u64,
    pub name: String,
    pub axial_force_n: f64,
    pub capacity_n: f64,
    pub utilization: f64,
    pub passed: bool,
    pub norm_ref: NormRef,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashFinding {
    pub id_a: u64,
    pub name_a: String,
    pub id_b: u64,
    pub name_b: String,
    pub overlap_depth_m: f64,
    pub mesh_contacts: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuantityTakeoff {
    pub total_steel_mass_kg: f64,
    pub total_concrete_volume_m3: f64,
    pub total_painted_surface_m2: f64,
    pub steel_member_count: usize,
    pub concrete_member_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructuralReport {
    pub slenderness: Vec<SlendernessCheck>,
    pub axial: Vec<AxialCheck>,
    pub clashes: Vec<ClashFinding>,
    pub takeoff: QuantityTakeoff,
    pub all_checks_passed: bool,
}

fn aabb_overlap_depth(a: Aabb3, b: Aabb3) -> f64 {
    let ox = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
    let oy = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
    let oz = a.max.z.min(b.max.z) - a.min.z.max(b.min.z);
    if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 {
        return 0.0;
    }
    ox.min(oy.min(oz))
}

fn is_axis_aligned(elem: &StructuralElement) -> bool {
    let ax = elem.axis_z.x.abs();
    let ay = elem.axis_z.y.abs();
    let az = elem.axis_z.z.abs();
    ax > 1.0 - 1e-6 || ay > 1.0 - 1e-6 || az > 1.0 - 1e-6
}

fn validate_gamma_m(gamma_m: f64) -> Result<f64, BimError> {
    if !gamma_m.is_finite() || gamma_m < 1.0 {
        return Err(BimError::InvalidMaterialFactor { value: gamma_m });
    }
    Ok(gamma_m)
}

pub fn verify_slenderness(model: &BuildingModel) -> Result<Vec<SlendernessCheck>, BimError> {
    if model.elements.is_empty() {
        return Err(BimError::EmptyModel);
    }
    let norm = parse_norm_ref(NORM_TCVN_SLENDERNESS)?;
    let mut results = Vec::new();
    for elem in &model.elements {
        if !matches!(elem.kind, ElementKind::Column | ElementKind::Brace | ElementKind::Beam) {
            continue;
        }
        let r_min = elem.section.radius_of_gyration_m()?;
        let eff_len_q = Quantity::new(elem.k_eff * elem.length_m, Dims::LENGTH, false)?;
        let r_q = Quantity::new(r_min, Dims::LENGTH, false)?;
        let lambda = eff_len_q.checked_div(r_q)?.base;
        let lambda_max = elem.kind.default_slenderness_limit();
        results.push(SlendernessCheck {
            element_id: elem.id,
            name: elem.name.clone(),
            lambda,
            lambda_max,
            passed: lambda <= lambda_max,
            norm_ref: norm.clone(),
        });
    }
    Ok(results)
}

pub fn verify_axial(model: &BuildingModel, gamma_m: f64) -> Result<Vec<AxialCheck>, BimError> {
    if model.elements.is_empty() {
        return Err(BimError::EmptyModel);
    }
    let gm = validate_gamma_m(gamma_m)?;
    let norm = parse_norm_ref(NORM_EC3_AXIAL)?;
    let mpa_unit = Unit::new("MPa", Dims::PRESSURE, 1e6, 0.0)?;
    let mut results = Vec::new();
    for elem in &model.elements {
        if !matches!(elem.kind, ElementKind::Column | ElementKind::Brace | ElementKind::Beam) {
            continue;
        }
        let area_m2 = elem.section.area_m2()?;
        let yield_q = Quantity::from_unit(elem.material.yield_mpa(), &mpa_unit)?;
        let design_stress = yield_q.scale(1.0 / gm)?;
        let area_q = Quantity::new(area_m2, Dims::AREA, false)?;
        let capacity_q = area_q.checked_mul(design_stress)?;
        let demand_q = Quantity::new(elem.axial_force_n.abs(), Dims::FORCE, false)?;
        let util_q = demand_q.checked_div(capacity_q)?;
        let utilization = util_q.base;
        results.push(AxialCheck {
            element_id: elem.id,
            name: elem.name.clone(),
            axial_force_n: elem.axial_force_n,
            capacity_n: capacity_q.base,
            utilization,
            passed: utilization <= 1.0,
            norm_ref: norm.clone(),
        });
    }
    Ok(results)
}

pub fn min_clearance_to_other(
    model: &BuildingModel,
    element_id: u64,
) -> Result<Option<(u64, f64)>, BimError> {
    let target = model.element_by_id(element_id)?;
    let mut other_ids = Vec::new();
    let mut other_boxes = Vec::new();
    for elem in &model.elements {
        if elem.id == element_id || model.are_connected(elem.id, element_id) {
            continue;
        }
        other_ids.push(elem.id);
        other_boxes.push(elem.aabb);
    }
    if other_boxes.is_empty() {
        return Ok(None);
    }
    let bvh = Lbvh::from_aabbs(&other_boxes)?;
    let Some((idx, dist)) = bvh.min_distance_to_aabb(target.aabb) else {
        return Ok(None);
    };
    let hit_id = other_ids
        .get(idx)
        .copied()
        .ok_or(BimError::IntegerOverflow { context: "lbvh.clearance_index" })?;
    Ok(Some((hit_id, dist)))
}

pub fn detect_clashes(model: &BuildingModel, tol_m: f64) -> Result<Vec<ClashFinding>, BimError> {
    if model.elements.is_empty() {
        return Err(BimError::EmptyModel);
    }
    if !tol_m.is_finite() || tol_m < 0.0 {
        return Err(BimError::InvalidDimension { field: "tol_m", value: tol_m });
    }
    let boxes: Vec<Aabb3> = model.elements.iter().map(|e| e.aabb).collect();
    let bvh = Lbvh::from_aabbs(&boxes)?;
    let pairs = bvh.find_clashes();
    let tess_opts = TessOptions::default();
    let mut findings = Vec::new();

    for (ia, ib) in pairs {
        let Some(ea) = model.elements.get(ia) else {
            return Err(BimError::IntegerOverflow { context: "lbvh.pair_a" });
        };
        let Some(eb) = model.elements.get(ib) else {
            return Err(BimError::IntegerOverflow { context: "lbvh.pair_b" });
        };
        if model.are_connected(ea.id, eb.id) {
            continue;
        }
        let depth = aabb_overlap_depth(ea.aabb, eb.aabb);
        if depth <= tol_m + EPS {
            continue;
        }
        let mesh_contacts = if is_axis_aligned(ea) && is_axis_aligned(eb) {
            let mesh_a = tessellate_solid(&model.arena, ea.solid_id, tess_opts)?;
            let mesh_b = tessellate_solid(&model.arena, eb.solid_id, tess_opts)?;
            let bvh_a = Lbvh::from_mesh(&mesh_a)?;
            let bvh_b = Lbvh::from_mesh(&mesh_b)?;
            let raw_hits = bvh_a.find_mesh_clashes(&mesh_a, &bvh_b, &mesh_b)?;
            if raw_hits.is_empty() { 1 } else { raw_hits.len() }
        } else {
            let mesh_a = tessellate_solid(&model.arena, ea.solid_id, tess_opts)?;
            let mesh_b = tessellate_solid(&model.arena, eb.solid_id, tess_opts)?;
            let bvh_a = Lbvh::from_mesh(&mesh_a)?;
            let bvh_b = Lbvh::from_mesh(&mesh_b)?;
            let hits = bvh_a.find_mesh_clashes(&mesh_a, &bvh_b, &mesh_b)?;
            if hits.is_empty() {
                continue;
            }
            hits.len()
        };
        let (first, second) = if ea.id <= eb.id { (ea, eb) } else { (eb, ea) };
        findings.push(ClashFinding {
            id_a: first.id,
            name_a: first.name.clone(),
            id_b: second.id,
            name_b: second.name.clone(),
            overlap_depth_m: depth,
            mesh_contacts,
        });
    }
    findings.sort_by_key(|f| (f.id_a, f.id_b));
    Ok(findings)
}

pub fn compute_quantities(model: &BuildingModel) -> Result<QuantityTakeoff, BimError> {
    if model.elements.is_empty() {
        return Err(BimError::EmptyModel);
    }
    let mut steel_mass_kg = 0.0_f64;
    let mut concrete_volume_m3 = 0.0_f64;
    let mut painted_surface_m2 = 0.0_f64;
    let mut steel_member_count = 0_usize;
    let mut concrete_member_count = 0_usize;

    for elem in &model.elements {
        let area_q = Quantity::new(elem.section.area_m2()?, Dims::AREA, false)?;
        let len_q = Quantity::new(elem.length_m, Dims::LENGTH, false)?;
        let vol_q = area_q.checked_mul(len_q)?;
        let perim_q = Quantity::new(elem.section.perimeter_m()?, Dims::LENGTH, false)?;
        let surf_q = perim_q.checked_mul(len_q)?;

        if elem.material.is_steel() {
            let rho_q = Quantity::new(elem.material.density_kg_m3(), Dims::DENSITY, false)?;
            let mass_q = vol_q.checked_mul(rho_q)?;
            steel_mass_kg += mass_q.base;
            painted_surface_m2 += surf_q.base;
            steel_member_count += 1;
        } else {
            concrete_volume_m3 += vol_q.base;
            concrete_member_count += 1;
        }
    }

    Ok(QuantityTakeoff {
        total_steel_mass_kg: steel_mass_kg,
        total_concrete_volume_m3: concrete_volume_m3,
        total_painted_surface_m2: painted_surface_m2,
        steel_member_count,
        concrete_member_count,
    })
}

pub fn verify_model(
    model: &BuildingModel,
    gamma_m: f64,
    clash_tol_m: f64,
) -> Result<StructuralReport, BimError> {
    let slenderness = verify_slenderness(model)?;
    let axial = verify_axial(model, gamma_m)?;
    let clashes = detect_clashes(model, clash_tol_m)?;
    let takeoff = compute_quantities(model)?;
    let all_checks_passed = slenderness.iter().all(|c| c.passed)
        && axial.iter().all(|c| c.passed)
        && clashes.is_empty();
    Ok(StructuralReport {
        slenderness,
        axial,
        clashes,
        takeoff,
        all_checks_passed,
    })
}
