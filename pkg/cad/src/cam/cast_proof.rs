use arc_kernel::geom::Vec3;
use arc_kernel::mesh::{Lbvh, MeshError, TriMesh, triangle_area, triangle_centroid, triangle_unit_normal};

use crate::mcad::cast_proof::{
    CastProcess, DraftAuditReport, DraftSpec, WallThicknessSpec, audit_draft_angles,
};

const M_TO_MM: f64 = 1e3;
const MIN_OPPOSED_DOT: f64 = 0.35;
const NOISE_FLOOR_MM: f64 = 0.05;
const MAX_REPORTED_POINTS: usize = 16;
const FEEDER_FACTOR: f64 = 1.2;

#[derive(Debug, Clone, PartialEq)]
pub struct ChvorinovReport {
    pub volume_m3: f64,
    pub area_m2: f64,
    pub modulus_mm: f64,
    pub hotspot_modulus_mm: f64,
    pub min_feeder_modulus_mm: f64,
    pub solidification_ratio: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RobustWallReport {
    pub min_raw_mm: f64,
    pub p05_mm: f64,
    pub p50_mm: f64,
    pub p95_mm: f64,
    pub max_measured_mm: f64,
    pub hotspot_ratio: f64,
    pub sample_count: usize,
    pub filtered_noise_count: usize,
    pub thin_locations: Vec<[f64; 3]>,
    pub pass: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartingReport {
    pub pull_dir: [f64; 3],
    pub parting_plane_d_m: f64,
    pub candidates_checked: usize,
    pub draft: DraftAuditReport,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CastProofReport {
    pub chvorinov: ChvorinovReport,
    pub wall: RobustWallReport,
    pub wall_spec: WallThicknessSpec,
    pub optimal_parting: PartingReport,
    pub draft_spec: DraftSpec,
    pub pass: bool,
}

fn shares_vertex(a: [Vec3; 3], b: [Vec3; 3], tol: f64) -> bool {
    let t2 = tol * tol;
    for va in a {
        for vb in b {
            let d = va - vb;
            if d.dot(d) <= t2 {
                return true;
            }
        }
    }
    false
}

fn percentile(sorted: &[f64], frac: f64) -> f64 {
    let Some(&first) = sorted.first() else {
        return 0.0;
    };
    let Some(&last) = sorted.last() else {
        return 0.0;
    };
    if sorted.len() == 1 {
        return first;
    }
    let last_idx = sorted.len() - 1;
    let clamped = frac.clamp(0.0, 1.0);
    let max_idx_u32 = u32::try_from(last_idx).unwrap_or(u32::MAX);
    let pos = clamped * f64::from(max_idx_u32);
    let lo_f = pos.floor();
    let hi_f = pos.ceil();
    let frac_part = pos - lo_f;
    let mut lo = 0_usize;
    let mut hi = 0_usize;
    for i in 0..=last_idx {
        let idx_f = f64::from(u32::try_from(i).unwrap_or(u32::MAX));
        if idx_f <= lo_f {
            lo = i;
        }
        if idx_f <= hi_f {
            hi = i;
        }
    }
    let a = sorted.get(lo).copied().unwrap_or(first);
    let b = sorted.get(hi).copied().unwrap_or(last);
    a + (b - a) * frac_part
}

pub fn audit_robust_wall_thickness(
    mesh: &TriMesh,
    spec: &WallThicknessSpec,
) -> Result<RobustWallReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(MeshError::EmptyMesh);
    }
    let bounds = mesh.aabb()?;
    let diag = bounds.extents().norm().max(1e-6);
    let eps = (diag * 1e-6).max(1e-7);
    let vert_tol = (diag * 1e-5).max(1e-7);
    let min_area = diag * diag * 1e-13;
    let max_t = diag * 2.0;
    let bvh = Lbvh::from_mesh(mesh)?;

    let mut samples = Vec::new();
    let mut filtered_noise_count = 0_usize;
    let mut thin_locations = Vec::new();
    let mut min_raw_mm = f64::INFINITY;
    let mut max_mm = 0.0_f64;

    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        if triangle_area(tri) <= min_area {
            filtered_noise_count = filtered_noise_count.saturating_add(1);
            continue;
        }
        let Some(normal) = triangle_unit_normal(tri) else {
            continue;
        };
        let centroid = triangle_centroid(tri);
        let inward = -normal;
        let origin = centroid + inward.scale(eps);
        let Some(hit) = bvh.raycast(mesh, origin, inward, max_t)? else {
            continue;
        };
        if hit.triangle_index == ti {
            filtered_noise_count = filtered_noise_count.saturating_add(1);
            continue;
        }
        let (hit_tri, _hit_tag) = mesh.triangle(hit.triangle_index)?;
        if shares_vertex(tri, hit_tri, vert_tol) {
            filtered_noise_count = filtered_noise_count.saturating_add(1);
            continue;
        }
        let Some(hit_normal) = triangle_unit_normal(hit_tri) else {
            continue;
        };
        if hit_normal.dot(inward) <= MIN_OPPOSED_DOT {
            filtered_noise_count = filtered_noise_count.saturating_add(1);
            continue;
        }
        let thickness_mm = (hit.distance + eps) * M_TO_MM;
        if !thickness_mm.is_finite() || thickness_mm < NOISE_FLOOR_MM {
            filtered_noise_count = filtered_noise_count.saturating_add(1);
            continue;
        }
        min_raw_mm = min_raw_mm.min(thickness_mm);
        max_mm = max_mm.max(thickness_mm);
        samples.push(thickness_mm);
        if thickness_mm < spec.min_wall_mm && thin_locations.len() < MAX_REPORTED_POINTS {
            thin_locations.push([centroid.x, centroid.y, centroid.z]);
        }
    }

    if samples.is_empty() {
        return Ok(RobustWallReport {
            min_raw_mm: 0.0,
            p05_mm: 0.0,
            p50_mm: 0.0,
            p95_mm: 0.0,
            max_measured_mm: 0.0,
            hotspot_ratio: f64::INFINITY,
            sample_count: 0,
            filtered_noise_count,
            thin_locations,
            pass: false,
        });
    }

    samples.sort_by(f64::total_cmp);
    let p05_mm = percentile(&samples, 0.05);
    let p50_mm = percentile(&samples, 0.50);
    let p95_mm = percentile(&samples, 0.95);
    let hotspot_ratio = if p05_mm > NOISE_FLOOR_MM { p95_mm / p05_mm } else { f64::INFINITY };
    let pass = p05_mm >= spec.min_wall_mm && hotspot_ratio <= spec.max_hotspot_ratio;

    Ok(RobustWallReport {
        min_raw_mm: if min_raw_mm.is_finite() { min_raw_mm } else { 0.0 },
        p05_mm,
        p50_mm,
        p95_mm,
        max_measured_mm: max_mm,
        hotspot_ratio,
        sample_count: samples.len(),
        filtered_noise_count,
        thin_locations,
        pass,
    })
}

pub fn audit_chvorinov(mesh: &TriMesh, wall_p95_mm: f64) -> Result<ChvorinovReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(MeshError::EmptyMesh);
    }
    let bounds = mesh.aabb()?;
    let ref_pt = bounds.center();
    let mut six_vol = 0.0_f64;
    let mut area_m2 = 0.0_f64;
    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        area_m2 += triangle_area(tri);
        let q0 = tri[0] - ref_pt;
        let q1 = tri[1] - ref_pt;
        let q2 = tri[2] - ref_pt;
        six_vol += q0.dot(q1.cross(q2));
    }
    let volume_m3 = (six_vol / 6.0).abs();
    let modulus_mm = if area_m2 > 1e-12 { (volume_m3 / area_m2) * M_TO_MM } else { 0.0 };
    let local_m = if wall_p95_mm.is_finite() && wall_p95_mm > 0.0 {
        0.5 * wall_p95_mm
    } else {
        modulus_mm
    };
    let hotspot_modulus_mm = modulus_mm.max(local_m);
    let min_feeder_modulus_mm = FEEDER_FACTOR * hotspot_modulus_mm;
    let solidification_ratio = if modulus_mm > 1e-9 {
        (hotspot_modulus_mm / modulus_mm).powi(2)
    } else {
        1.0
    };
    let pass = volume_m3 > 0.0 && area_m2 > 0.0 && min_feeder_modulus_mm >= FEEDER_FACTOR * modulus_mm;
    Ok(ChvorinovReport {
        volume_m3,
        area_m2,
        modulus_mm,
        hotspot_modulus_mm,
        min_feeder_modulus_mm,
        solidification_ratio,
        pass,
    })
}

fn parting_cost(draft: &DraftAuditReport) -> (f64, f64, f64) {
    (
        draft.undercut_area_m2,
        draft.zero_draft_area_m2,
        f64::from(u32::try_from(draft.insufficient_draft_faces).unwrap_or(u32::MAX)),
    )
}

fn is_better_cost(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
    if (a.0 - b.0).abs() > 1e-12 {
        return a.0 < b.0;
    }
    if (a.1 - b.1).abs() > 1e-12 {
        return a.1 < b.1;
    }
    a.2 < b.2
}

pub fn search_optimal_parting(
    mesh: &TriMesh,
    process: CastProcess,
) -> Result<(PartingReport, DraftSpec), MeshError> {
    let bounds = mesh.aabb()?;
    let axes = [
        ([1.0, 0.0, 0.0], bounds.min.x, bounds.max.x),
        ([0.0, 1.0, 0.0], bounds.min.y, bounds.max.y),
        ([0.0, 0.0, 1.0], bounds.min.z, bounds.max.z),
    ];
    let fracs = [0.25, 0.50, 0.75];
    let mut best: Option<(PartingReport, DraftSpec, (f64, f64, f64))> = None;
    let mut candidates_checked = 0_usize;

    for (pull_dir, lo, hi) in axes {
        let span = hi - lo;
        for frac in fracs {
            let plane_d = lo + span * frac;
            let spec = DraftSpec { pull_dir, ..DraftSpec::for_process(process, plane_d) };
            let draft = audit_draft_angles(mesh, &spec)?;
            let cost = parting_cost(&draft);
            candidates_checked = candidates_checked.saturating_add(1);
            let take = match &best {
                None => true,
                Some((_, _, best_cost)) => is_better_cost(cost, *best_cost),
            };
            if take {
                best = Some((
                    PartingReport {
                        pull_dir,
                        parting_plane_d_m: plane_d,
                        candidates_checked,
                        draft,
                    },
                    spec,
                    cost,
                ));
            }
        }
    }

    if let Some((mut report, spec, _)) = best {
        report.candidates_checked = candidates_checked;
        Ok((report, spec))
    } else {
        Err(MeshError::EmptyMesh)
    }
}

pub fn audit_cast_part(mesh: &TriMesh, process: CastProcess) -> Result<CastProofReport, MeshError> {
    let wall_spec = WallThicknessSpec::for_process(process);
    let wall = audit_robust_wall_thickness(mesh, &wall_spec)?;
    let chvorinov = audit_chvorinov(mesh, wall.p95_mm)?;
    let (optimal_parting, draft_spec) = search_optimal_parting(mesh, process)?;
    let pass = wall.pass && optimal_parting.draft.pass && chvorinov.pass;
    Ok(CastProofReport {
        chvorinov,
        wall,
        wall_spec,
        optimal_parting,
        draft_spec,
        pass,
    })
}
