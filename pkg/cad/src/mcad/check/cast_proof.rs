use arc_kernel::geom::Vec3;

use arc_kernel::mesh::{
    triangle_area, triangle_centroid, triangle_unit_normal, Lbvh, MeshError, TriMesh,
};

const M_TO_MM: f64 = 1e3;
const M3_TO_LITERS: f64 = 1e3;
const CLIP_EPS: f64 = 1e-12;
const DRAFT_TOL_DEG: f64 = 0.1;
const MAX_REPORTED_LOCATIONS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastProcess {
    SandCastIron,
    DieCastAluminum,
    InjectionMold,
    CncMachined,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallThicknessSpec {
    pub process: CastProcess,
    pub min_wall_mm: f64,
    pub max_hotspot_ratio: f64,
}

impl WallThicknessSpec {
    #[must_use]
    pub fn for_process(process: CastProcess) -> Self {
        match process {
            CastProcess::SandCastIron => {
                Self { process, min_wall_mm: 6.0, max_hotspot_ratio: 2.5 }
            }
            CastProcess::DieCastAluminum => {
                Self { process, min_wall_mm: 2.5, max_hotspot_ratio: 2.5 }
            }
            CastProcess::InjectionMold => {
                Self { process, min_wall_mm: 1.0, max_hotspot_ratio: 2.0 }
            }
            CastProcess::CncMachined => {
                Self { process, min_wall_mm: 1.0, max_hotspot_ratio: 10.0 }
            }
        }
    }
}

impl Default for WallThicknessSpec {
    fn default() -> Self {
        Self::for_process(CastProcess::SandCastIron)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallAuditReport {
    pub min_measured_mm: f64,
    pub max_measured_mm: f64,
    pub hotspot_ratio: f64,
    pub sample_count: usize,
    pub thin_locations: Vec<[f64; 3]>,
    pub pass: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillVolumeReport {
    pub z_floor_m: f64,
    pub z_level_m: f64,
    pub volume_m3: f64,
    pub volume_liters: f64,
    pub wetted_area_m2: f64,
}

pub fn audit_wall_thickness(
    mesh: &TriMesh,
    spec: &WallThicknessSpec,
) -> Result<WallAuditReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(MeshError::EmptyMesh);
    }
    if !spec.min_wall_mm.is_finite() || spec.min_wall_mm <= 0.0 {
        return Err(MeshError::InvalidTolerance {
            name: "min_wall_mm",
            value: spec.min_wall_mm,
        });
    }
    if !spec.max_hotspot_ratio.is_finite() || spec.max_hotspot_ratio < 1.0 {
        return Err(MeshError::InvalidTolerance {
            name: "max_hotspot_ratio",
            value: spec.max_hotspot_ratio,
        });
    }
    let bounds = mesh.aabb()?;
    let diag = bounds.extents().norm().max(1e-6);
    let eps = (diag * 1e-6).max(1e-7);
    let min_area = diag * diag * 1e-14;
    let max_t = diag * 2.0;
    let bvh = Lbvh::from_mesh(mesh)?;

    let mut min_mm = f64::INFINITY;
    let mut max_mm = 0.0_f64;
    let mut sample_count = 0_usize;
    let mut thin_locations = Vec::new();

    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        if triangle_area(tri) <= min_area {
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
            continue;
        }
        let (hit_tri, _hit_tag) = mesh.triangle(hit.triangle_index)?;
        let Some(hit_normal) = triangle_unit_normal(hit_tri) else {
            continue;
        };
        if hit_normal.dot(inward) <= 0.0 {
            continue;
        }
        let thickness_mm = (hit.distance + eps) * M_TO_MM;
        sample_count += 1;
        if thickness_mm < min_mm {
            min_mm = thickness_mm;
        }
        if thickness_mm > max_mm {
            max_mm = thickness_mm;
        }
        if thickness_mm < spec.min_wall_mm {
            thin_locations.push([centroid.x, centroid.y, centroid.z]);
        }
    }

    if sample_count == 0 {
        return Ok(WallAuditReport {
            min_measured_mm: 0.0,
            max_measured_mm: 0.0,
            hotspot_ratio: f64::INFINITY,
            sample_count: 0,
            thin_locations,
            pass: false,
        });
    }

    let hotspot_ratio = if min_mm > 0.0 { max_mm / min_mm } else { f64::INFINITY };
    let pass = min_mm >= spec.min_wall_mm && hotspot_ratio <= spec.max_hotspot_ratio;

    Ok(WallAuditReport {
        min_measured_mm: min_mm,
        max_measured_mm: max_mm,
        hotspot_ratio,
        sample_count,
        thin_locations,
        pass,
    })
}

fn lerp_to_z(a: Vec3, b: Vec3, z_plane: f64) -> Vec3 {
    let dz = b.z - a.z;
    if dz.abs() <= CLIP_EPS {
        return Vec3::new(a.x, a.y, z_plane);
    }
    let t = (z_plane - a.z) / dz;
    Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, z_plane)
}

fn clip_triangle_below_z(tri: [Vec3; 3], z_level_m: f64) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(4);
    let [_, _, mut prev] = tri;
    for curr in tri {
        let prev_in = prev.z <= z_level_m;
        let curr_in = curr.z <= z_level_m;
        if curr_in {
            if !prev_in && curr.z < z_level_m {
                out.push(lerp_to_z(prev, curr, z_level_m));
            }
            out.push(curr);
        } else if prev_in && prev.z < z_level_m {
            out.push(lerp_to_z(prev, curr, z_level_m));
        }
        prev = curr;
    }
    out
}

pub fn compute_volume_below_plane(
    mesh: &TriMesh,
    z_level_m: f64,
) -> Result<FillVolumeReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(MeshError::EmptyMesh);
    }
    if !z_level_m.is_finite() {
        return Err(MeshError::InvalidTolerance { name: "z_level_m", value: z_level_m });
    }
    let bounds = mesh.aabb()?;
    let z_floor_m = bounds.min.z;
    if z_level_m <= z_floor_m {
        return Ok(FillVolumeReport {
            z_floor_m,
            z_level_m,
            volume_m3: 0.0,
            volume_liters: 0.0,
            wetted_area_m2: 0.0,
        });
    }

    let center = bounds.center();
    let origin = Vec3::new(center.x, center.y, z_level_m);
    let mut six_vol = 0.0_f64;
    let mut wetted_area_m2 = 0.0_f64;

    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        let poly = clip_triangle_below_z(tri, z_level_m);
        if poly.len() >= 3
            && let Some(&p0) = poly.first()
        {
            let q0 = p0 - origin;
            for k in 1..(poly.len() - 1) {
                if let (Some(&p1), Some(&p2)) = (poly.get(k), poly.get(k + 1)) {
                    let q1 = p1 - origin;
                    let q2 = p2 - origin;
                    six_vol += q0.dot(q1.cross(q2));
                    wetted_area_m2 += triangle_area([p0, p1, p2]);
                }
            }
        }
    }

    let volume_m3 = (six_vol / 6.0).abs();
    Ok(FillVolumeReport {
        z_floor_m,
        z_level_m,
        volume_m3,
        volume_liters: volume_m3 * M3_TO_LITERS,
        wetted_area_m2,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DraftSpec {
    pub process: CastProcess,
    pub min_draft_deg: f64,
    pub parting_plane_z_m: f64,
    pub pull_dir: [f64; 3],
}

impl DraftSpec {
    #[must_use]
    pub fn for_process(process: CastProcess, parting_plane_z_m: f64) -> Self {
        let min_draft_deg = match process {
            CastProcess::SandCastIron => 2.0,
            CastProcess::DieCastAluminum => 1.5,
            CastProcess::InjectionMold => 1.0,
            CastProcess::CncMachined => 0.0,
        };
        Self { process, min_draft_deg, parting_plane_z_m, pull_dir: [0.0, 0.0, 1.0] }
    }
}

impl Default for DraftSpec {
    fn default() -> Self {
        Self::for_process(CastProcess::SandCastIron, 0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftAuditReport {
    pub total_faces: usize,
    pub parting_plane_faces: usize,
    pub pass_faces: usize,
    pub zero_draft_faces: usize,
    pub insufficient_draft_faces: usize,
    pub undercut_faces: usize,
    pub min_draft_deg: f64,
    pub max_undercut_deg: f64,
    pub checked_area_m2: f64,
    pub undercut_area_m2: f64,
    pub zero_draft_area_m2: f64,
    pub worst_locations: Vec<[f64; 3]>,
    pub undercut_locations: Vec<[f64; 3]>,
    pub pass: bool,
}

fn clip_tri_half_space(tri: [Vec3; 3], pull: Vec3, plane_d: f64, keep_above: bool) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(4);
    let [_, _, mut prev] = tri;
    let mut prev_s = prev.dot(pull) - plane_d;
    let mut prev_in = if keep_above { prev_s >= 0.0 } else { prev_s <= 0.0 };
    for curr in tri {
        let curr_s = curr.dot(pull) - plane_d;
        let curr_in = if keep_above { curr_s >= 0.0 } else { curr_s <= 0.0 };
        if curr_in {
            if !prev_in {
                let denom = curr_s - prev_s;
                if denom.abs() > CLIP_EPS {
                    let t = -prev_s / denom;
                    out.push(prev + (curr - prev).scale(t));
                }
            }
            out.push(curr);
        } else if prev_in {
            let denom = curr_s - prev_s;
            if denom.abs() > CLIP_EPS {
                let t = -prev_s / denom;
                out.push(prev + (curr - prev).scale(t));
            }
        }
        prev = curr;
        prev_s = curr_s;
        prev_in = curr_in;
    }
    out
}

fn record_poly_draft(
    poly: &[Vec3],
    normal: Vec3,
    pull_half: Vec3,
    min_area: f64,
    min_draft_deg: f64,
    report: &mut DraftAuditReport,
) {
    if poly.len() < 3 {
        return;
    }
    let Some(&p0) = poly.first() else {
        return;
    };
    let mut area = 0.0_f64;
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    let mut cz = 0.0_f64;
    for k in 1..(poly.len() - 1) {
        if let (Some(&p1), Some(&p2)) = (poly.get(k), poly.get(k + 1)) {
            let a = triangle_area([p0, p1, p2]);
            let c = triangle_centroid([p0, p1, p2]);
            area += a;
            cx += c.x * a;
            cy += c.y * a;
            cz += c.z * a;
        }
    }
    if area <= min_area {
        return;
    }
    let centroid = [cx / area, cy / area, cz / area];
    let draft_deg = normal.dot(pull_half).clamp(-1.0, 1.0).asin().to_degrees();
    report.total_faces += 1;
    report.checked_area_m2 += area;
    if draft_deg < report.min_draft_deg {
        report.min_draft_deg = draft_deg;
    }
    if draft_deg < -DRAFT_TOL_DEG {
        report.undercut_faces += 1;
        report.undercut_area_m2 += area;
        let depth = -draft_deg;
        if depth > report.max_undercut_deg {
            report.max_undercut_deg = depth;
        }
        if report.undercut_locations.len() < MAX_REPORTED_LOCATIONS {
            report.undercut_locations.push(centroid);
        }
        if report.worst_locations.len() < MAX_REPORTED_LOCATIONS {
            report.worst_locations.push(centroid);
        }
    } else if draft_deg < min_draft_deg - 1e-6 {
        report.insufficient_draft_faces += 1;
        if draft_deg.abs() <= DRAFT_TOL_DEG {
            report.zero_draft_faces += 1;
            report.zero_draft_area_m2 += area;
        }
        if report.worst_locations.len() < MAX_REPORTED_LOCATIONS {
            report.worst_locations.push(centroid);
        }
    } else {
        report.pass_faces += 1;
    }
}

pub fn audit_draft_angles(
    mesh: &TriMesh,
    spec: &DraftSpec,
) -> Result<DraftAuditReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(MeshError::EmptyMesh);
    }
    if !spec.min_draft_deg.is_finite()
        || spec.min_draft_deg < 0.0
        || spec.min_draft_deg >= 90.0
    {
        return Err(MeshError::InvalidTolerance {
            name: "min_draft_deg",
            value: spec.min_draft_deg,
        });
    }
    if !spec.parting_plane_z_m.is_finite() {
        return Err(MeshError::InvalidTolerance {
            name: "parting_plane_z_m",
            value: spec.parting_plane_z_m,
        });
    }
    let [px, py, pz] = spec.pull_dir;
    let pull = Vec3::new(px, py, pz).try_normalize()?;
    let plane_d = spec.parting_plane_z_m;
    let bounds = mesh.aabb()?;
    let diag = bounds.extents().norm().max(1e-6);
    let parting_eps = (diag * 1e-5).max(1e-7);
    let min_area = diag * diag * 1e-14;

    let mut report = DraftAuditReport {
        total_faces: 0,
        parting_plane_faces: 0,
        pass_faces: 0,
        zero_draft_faces: 0,
        insufficient_draft_faces: 0,
        undercut_faces: 0,
        min_draft_deg: f64::INFINITY,
        max_undercut_deg: 0.0,
        checked_area_m2: 0.0,
        undercut_area_m2: 0.0,
        zero_draft_area_m2: 0.0,
        worst_locations: Vec::new(),
        undercut_locations: Vec::new(),
        pass: false,
    };

    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        if triangle_area(tri) <= min_area {
            continue;
        }
        let Some(normal) = triangle_unit_normal(tri) else {
            continue;
        };
        let [p0, p1, p2] = tri;
        let s0 = p0.dot(pull) - plane_d;
        let s1 = p1.dot(pull) - plane_d;
        let s2 = p2.dot(pull) - plane_d;
        let min_s = s0.min(s1).min(s2);
        let max_s = s0.max(s1).max(s2);
        if min_s.abs() <= parting_eps && max_s.abs() <= parting_eps {
            report.parting_plane_faces += 1;
            continue;
        }
        if max_s > parting_eps {
            let poly = clip_tri_half_space(tri, pull, plane_d, true);
            record_poly_draft(&poly, normal, pull, min_area, spec.min_draft_deg, &mut report);
        }
        if min_s < -parting_eps {
            let poly = clip_tri_half_space(tri, pull, plane_d, false);
            record_poly_draft(&poly, normal, -pull, min_area, spec.min_draft_deg, &mut report);
        }
    }

    if report.total_faces == 0 {
        report.min_draft_deg = 0.0;
        report.pass = false;
    } else {
        report.pass = report.undercut_faces == 0 && report.insufficient_draft_faces == 0;
    }
    Ok(report)
}
