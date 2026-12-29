use std::cell::RefCell;

use arc_kernel::geom::brdf_sdf::{ParamBound, SdfNode, estimate_volume_and_centroid, optimize_shape_params};

use crate::calculix::c3d10::{Tet10Mesh, Tet10StaticCase, tet4_to_tet10, solve_tet10_static};
use crate::calculix::{ElasticMaterial, FixedConstraint, NodalLoad, TetMesh3D};
use crate::error::SimError;
use crate::modal_frf::{CampbellCrossing, check_campbell_margins};

const FACE_MIDS: [(usize, usize, usize, usize, usize, usize); 4] = [
    (0, 1, 2, 4, 5, 6),
    (0, 1, 3, 4, 8, 7),
    (0, 2, 3, 6, 9, 7),
    (1, 2, 3, 5, 9, 8),
];

const SDF_PAD: f64 = 0.08;
const CONSTRAINT_HEADROOM: f64 = 0.998;
const RAYLEIGH_CANTILEVER_MASS_FACTOR: f64 = 33.0 / 140.0;
const COORD_TOL: f64 = 1e-12;
const WALL_EPS: f64 = 1e-6;
const PENALTY_VIOLATION: f64 = 1e6;

#[derive(Debug, Clone, PartialEq)]
pub struct FeaOptDesign {
    pub name: String,
    pub length_m: f64,
    pub params: Vec<ParamBound>,
    pub rho_kg_m3: f64,
    pub e_pa: f64,
    pub nu: f64,
    pub load_n: f64,
    pub max_vm_pa: f64,
    pub max_disp_m: f64,
    pub mesh_nx: usize,
    pub mesh_ny: usize,
    pub mesh_nz: usize,
    pub sdf_grid_n: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeaShapeOptResult {
    pub initial_mass_kg: f64,
    pub final_mass_kg: f64,
    pub mass_reduction_pct: f64,
    pub final_params: Vec<f64>,
    pub final_peak_vm_pa: f64,
    pub final_max_disp_m: f64,
    pub safety_factor: f64,
    pub constraints_satisfied: bool,
    pub iterations: usize,
}

#[derive(Debug, Clone, Copy)]
struct ParamLayout {
    width_idx: usize,
    height_idx: usize,
    wall_idx: Option<usize>,
    width_max: f64,
    height_max: f64,
}

#[derive(Debug, Clone, Copy)]
struct EvalMetrics {
    peak_vm_pa: f64,
    max_disp_m: f64,
}

fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn check_positive(field: &'static str, value: f64) -> Result<(), SimError> {
    if !value.is_finite() {
        return Err(SimError::NonFinite { field, value });
    }
    if value <= 0.0 {
        return Err(invalid(field, "must be > 0".to_owned()));
    }
    Ok(())
}

fn usize_to_f64(value: usize, field: &'static str) -> Result<f64, SimError> {
    u32::try_from(value)
        .map(f64::from)
        .map_err(|_e| invalid(field, format!("count {value} exceeds u32 range")))
}

fn validate_design(design: &FeaOptDesign) -> Result<ParamLayout, SimError> {
    if design.name.trim().is_empty() || design.name.contains(['\n', '\r', '\0']) {
        return Err(invalid("design.name", "must be non-empty without newlines or NUL".to_owned()));
    }
    for (field, val) in [
        ("design.length_m", design.length_m),
        ("design.rho_kg_m3", design.rho_kg_m3),
        ("design.e_pa", design.e_pa),
        ("design.load_n", design.load_n),
        ("design.max_vm_pa", design.max_vm_pa),
        ("design.max_disp_m", design.max_disp_m),
    ] {
        check_positive(field, val)?;
    }
    if !design.nu.is_finite() {
        return Err(SimError::NonFinite { field: "design.nu", value: design.nu });
    }
    if design.nu <= 0.0 || design.nu >= 0.5 {
        return Err(invalid("design.nu", "must be strictly between 0 and 0.5".to_owned()));
    }
    if design.mesh_nx == 0 || design.mesh_ny == 0 || design.mesh_nz == 0 {
        return Err(invalid("design.mesh", "mesh_nx, mesh_ny, mesh_nz must all be >= 1".to_owned()));
    }
    if design.sdf_grid_n == 0 {
        return Err(invalid("design.sdf_grid_n", "must be >= 1".to_owned()));
    }
    let (mut width_idx, mut height_idx, mut wall_idx) = (None, None, None);
    let (mut width_max, mut height_max) = (0.0_f64, 0.0_f64);
    for (idx, p) in design.params.iter().enumerate() {
        if !p.value.is_finite() || !p.min.is_finite() || !p.max.is_finite() {
            return Err(SimError::NonFinite { field: "design.params", value: p.value });
        }
        if p.min <= 0.0 || p.min > p.max {
            return Err(invalid(
                "design.params",
                format!("parameter '{}' must satisfy 0 < min <= max", p.name),
            ));
        }
        match p.name.as_str() {
            "width_m" => {
                width_idx = Some(idx);
                width_max = p.max;
            }
            "height_m" => {
                height_idx = Some(idx);
                height_max = p.max;
            }
            "wall_t_m" => wall_idx = Some(idx),
            _ => {}
        }
    }
    let width_idx =
        width_idx.ok_or_else(|| invalid("design.params", "missing 'width_m'".to_owned()))?;
    let height_idx =
        height_idx.ok_or_else(|| invalid("design.params", "missing 'height_m'".to_owned()))?;
    Ok(ParamLayout { width_idx, height_idx, wall_idx, width_max, height_max })
}

fn get_param(values: &[f64], idx: usize, name: &'static str) -> Result<f64, SimError> {
    values.get(idx).copied().ok_or_else(|| invalid("design.params", format!("{name} out of bounds")))
}

fn extract_dims(values: &[f64], layout: ParamLayout) -> Result<(f64, f64, Option<f64>), SimError> {
    let w = get_param(values, layout.width_idx, "width_m")?;
    let h = get_param(values, layout.height_idx, "height_m")?;
    let t = match layout.wall_idx {
        Some(idx) => Some(get_param(values, idx, "wall_t_m")?),
        None => None,
    };
    Ok((w, h, t))
}

fn build_norm_beam_sdf(h: f64, w: f64, wall_t: Option<f64>, layout: ParamLayout) -> SdfNode {
    let (hy, hz) = (0.5 * (h / layout.height_max), 0.5 * (w / layout.width_max));
    let outer = SdfNode::Box { center: [0.5, hy, hz], half_extents: [0.5, hy, hz], face_base: 0 };
    let Some(t) = wall_t else { return outer };
    let (ih, iw) = (h - 2.0 * t, w - 2.0 * t);
    if ih <= WALL_EPS || iw <= WALL_EPS {
        return outer;
    }
    let cut = SdfNode::Box {
        center: [0.5, hy, hz],
        half_extents: [0.6, 0.5 * (ih / layout.height_max), 0.5 * (iw / layout.width_max)],
        face_base: 6,
    };
    SdfNode::Subtract { base: Box::new(outer), cut: Box::new(cut), smooth_k: 0.0 }
}

fn estimate_sdf_mass_kg(
    design: &FeaOptDesign,
    values: &[f64],
    layout: ParamLayout,
) -> Result<f64, SimError> {
    let (w, h, t) = extract_dims(values, layout)?;
    let sdf = build_norm_beam_sdf(h, w, t, layout);
    let bounds = ([-SDF_PAD; 3], [1.0 + SDF_PAD; 3]);
    let (vol_norm, _c) = estimate_volume_and_centroid(&sdf, bounds, design.sdf_grid_n);
    Ok(vol_norm * design.length_m * layout.height_max * layout.width_max * design.rho_kg_m3)
}

fn make_hollow_box_tet_mesh(
    lx: f64,
    ly: f64,
    lz: f64,
    wall_t: f64,
    nx: usize,
) -> Result<TetMesh3D, SimError> {
    let (ys, zs) = ([0.0, wall_t, ly - wall_t, ly], [0.0, wall_t, lz - wall_t, lz]);
    let nxf = usize_to_f64(nx, "mesh_nx")?;
    let sy = nx.checked_add(1).ok_or_else(|| invalid("mesh_nx", "overflow".to_owned()))?;
    let sz = sy.checked_mul(4).ok_or_else(|| invalid("mesh_nx", "overflow".to_owned()))?;
    let n_nodes = sz.checked_mul(4).ok_or_else(|| invalid("mesh_nx", "overflow".to_owned()))?;
    let mut nodes = Vec::with_capacity(n_nodes);
    for &z in &zs {
        for &y in &ys {
            for ix in 0..=nx {
                nodes.push([lx * usize_to_f64(ix, "ix")? / nxf, y, z]);
            }
        }
    }
    let n_tets = nx.checked_mul(40).ok_or_else(|| invalid("mesh_nx", "overflow".to_owned()))?;
    let mut tets = Vec::with_capacity(n_tets);
    let idx = |ix: usize, iy: usize, iz: usize| ix + iy * sy + iz * sz;
    for iz in 0..3_usize {
        for iy in 0..3_usize {
            if iy == 1 && iz == 1 {
                continue;
            }
            for ix in 0..nx {
                let (v000, v100) = (idx(ix, iy, iz), idx(ix + 1, iy, iz));
                let (v110, v010) = (idx(ix + 1, iy + 1, iz), idx(ix, iy + 1, iz));
                let (v001, v101) = (idx(ix, iy, iz + 1), idx(ix + 1, iy, iz + 1));
                let (v111, v011) = (idx(ix + 1, iy + 1, iz + 1), idx(ix, iy + 1, iz + 1));
                let cell = if (ix + iy + iz) % 2 == 0 {
                    [
                        [v000, v100, v010, v001],
                        [v100, v110, v010, v111],
                        [v100, v111, v001, v101],
                        [v010, v011, v001, v111],
                        [v100, v111, v010, v001],
                    ]
                } else {
                    [
                        [v100, v110, v000, v101],
                        [v010, v000, v110, v011],
                        [v001, v011, v101, v000],
                        [v111, v101, v011, v110],
                        [v000, v110, v011, v101],
                    ]
                };
                tets.extend(cell);
            }
        }
    }
    let mesh = TetMesh3D { nodes, tets };
    mesh.validate()?;
    Ok(mesh)
}

fn tri_area_yz([_, ay, az]: [f64; 3], [_, by, bz]: [f64; 3], [_, cy, cz]: [f64; 3]) -> f64 {
    0.5 * ((by - ay) * (cz - az) - (bz - az) * (cy - ay)).abs()
}

fn consistent_x_face_loads(mesh: &Tet10Mesh, lx: f64, fy: f64) -> Result<Vec<NodalLoad>, SimError> {
    let mut weights = vec![0.0_f64; mesh.nodes.len()];
    let mut total_area = 0.0_f64;
    for tet in &mesh.tets {
        for &(c0, c1, c2, m0, m1, m2) in &FACE_MIDS {
            let (Some(&i0), Some(&i1), Some(&i2)) = (tet.get(c0), tet.get(c1), tet.get(c2)) else {
                continue;
            };
            let (Some(&j0), Some(&j1), Some(&j2)) = (tet.get(m0), tet.get(m1), tet.get(m2)) else {
                continue;
            };
            let (Some(&p0), Some(&p1), Some(&p2)) =
                (mesh.nodes.get(i0), mesh.nodes.get(i1), mesh.nodes.get(i2))
            else {
                continue;
            };
            let ([x0, _, _], [x1, _, _], [x2, _, _]) = (p0, p1, p2);
            if (x0 - lx).abs() < COORD_TOL
                && (x1 - lx).abs() < COORD_TOL
                && (x2 - lx).abs() < COORD_TOL
            {
                let area = tri_area_yz(p0, p1, p2);
                total_area += area;
                for mid in [j0, j1, j2] {
                    if let Some(w) = weights.get_mut(mid) {
                        *w += area / 3.0;
                    }
                }
            }
        }
    }
    if total_area <= 0.0 {
        return Err(invalid("loads", "no tip face triangles found at x = length_m".to_owned()));
    }
    Ok(weights
        .iter()
        .enumerate()
        .filter(|(_, w)| **w > 0.0)
        .map(|(node_index, &w)| NodalLoad { node_index, force_n: [0.0, fy * (w / total_area), 0.0] })
        .collect())
}

fn evaluate_c3d10_metrics(
    design: &FeaOptDesign,
    values: &[f64],
    layout: ParamLayout,
) -> Result<EvalMetrics, SimError> {
    let (w, h, wall_t) = extract_dims(values, layout)?;
    let lin = match wall_t {
        Some(t) if h - 2.0 * t > WALL_EPS && w - 2.0 * t > WALL_EPS => {
            make_hollow_box_tet_mesh(design.length_m, h, w, t, design.mesh_nx)?
        }
        _ => TetMesh3D::make_box_tet_mesh(
            design.length_m, h, w, design.mesh_nx, design.mesh_ny, design.mesh_nz,
        )?,
    };
    let mesh = tet4_to_tet10(&lin.nodes, &lin.tets)?;
    let fixed = mesh
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, [x, _, _])| x.abs() < COORD_TOL)
        .map(|(node_index, _)| FixedConstraint {
            node_index, fix_x: true, fix_y: true, fix_z: true,
        })
        .collect();
    let loads = consistent_x_face_loads(&mesh, design.length_m, -design.load_n)?;
    let material = ElasticMaterial {
        name: design.name.clone(),
        youngs_modulus_pa: design.e_pa,
        poisson_ratio: design.nu,
        yield_strength_pa: design.max_vm_pa,
        density_kg_m3: design.rho_kg_m3,
    };
    let case = Tet10StaticCase { name: design.name.clone(), mesh, material, fixed, loads };
    let report = solve_tet10_static(&case)?;
    Ok(EvalMetrics { peak_vm_pa: report.peak_von_mises_pa, max_disp_m: report.max_deflection_m })
}

pub fn optimize_shape_tet10(
    design: &FeaOptDesign,
    max_iters: usize,
) -> Result<FeaShapeOptResult, SimError> {
    let layout = validate_design(design)?;
    let init_vals: Vec<f64> = design.params.iter().map(|p| p.value.clamp(p.min, p.max)).collect();
    let initial_mass_kg = estimate_sdf_mass_kg(design, &init_vals, layout)?;
    let mass_scale = initial_mass_kg.max(1e-12);
    let cache: RefCell<Option<(Vec<f64>, EvalMetrics)>> = RefCell::new(None);
    let (target_vm, target_disp) =
        (design.max_vm_pa * CONSTRAINT_HEADROOM, design.max_disp_m * CONSTRAINT_HEADROOM);
    let opt = optimize_shape_params(
        &design.params,
        |x| {
            estimate_sdf_mass_kg(design, x, layout)
                .map(|m| m / mass_scale)
                .unwrap_or(PENALTY_VIOLATION)
        },
        |x| {
            let cached = cache
                .borrow()
                .as_ref()
                .filter(|(prev, _)| prev.as_slice() == x)
                .map(|(_, m)| *m);
            let metrics = match cached {
                Some(m) => Ok(m),
                None => evaluate_c3d10_metrics(design, x, layout).inspect(|m| {
                    *cache.borrow_mut() = Some((x.to_vec(), *m));
                }),
            };
            match metrics {
                Ok(m) => vec![m.peak_vm_pa / target_vm - 1.0, m.max_disp_m / target_disp - 1.0],
                Err(_) => vec![PENALTY_VIOLATION, PENALTY_VIOLATION],
            }
        },
        0.2,
        max_iters,
    )
    .map_err(|e| invalid("brdf_sdf", e.to_string()))?;
    let final_params = opt.final_params;
    let final_mass_kg = estimate_sdf_mass_kg(design, &final_params, layout)?;
    let final_metrics = evaluate_c3d10_metrics(design, &final_params, layout)?;
    let mass_reduction_pct = if initial_mass_kg > 0.0 {
        ((initial_mass_kg - final_mass_kg) / initial_mass_kg) * 100.0
    } else {
        0.0
    };
    let safety_factor = if final_metrics.peak_vm_pa > 0.0 {
        design.max_vm_pa / final_metrics.peak_vm_pa
    } else {
        f64::INFINITY
    };
    let constraints_satisfied = final_metrics.peak_vm_pa <= design.max_vm_pa
        && final_metrics.max_disp_m <= design.max_disp_m;
    Ok(FeaShapeOptResult {
        initial_mass_kg,
        final_mass_kg,
        mass_reduction_pct,
        final_params,
        final_peak_vm_pa: final_metrics.peak_vm_pa,
        final_max_disp_m: final_metrics.max_disp_m,
        safety_factor,
        constraints_satisfied,
        iterations: opt.iterations,
    })
}

pub fn check_opt_result_campbell(
    design: &FeaOptDesign,
    result: &FeaShapeOptResult,
    operating_rpm: f64,
    orders: &[u32],
    min_margin_pct: f64,
) -> Result<Vec<CampbellCrossing>, SimError> {
    let _layout = validate_design(design)?;
    check_positive("result.final_mass_kg", result.final_mass_kg)?;
    check_positive("result.final_max_disp_m", result.final_max_disp_m)?;
    let k_eff = design.load_n / result.final_max_disp_m;
    let m_eff = RAYLEIGH_CANTILEVER_MASS_FACTOR * result.final_mass_kg;
    let fn_hz = (k_eff / m_eff).sqrt() / std::f64::consts::TAU;
    check_campbell_margins(&[fn_hz], operating_rpm, orders, min_margin_pct)
}
