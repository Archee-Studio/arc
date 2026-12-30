use std::f64::consts::TAU;

use arc_kernel::geom::{TopoId, Vec3};

use arc_kernel::mesh::{
    is_point_inside_mesh, ray_triangle, triangle_centroid, Lbvh, MeshError, TriMesh,
};

const CYLINDER_SEGMENTS: usize = 32;
const AXIAL_START_OFFSET_M: f64 = 2e-4;
const MM_TO_M: f64 = 1e-3;
const M_TO_MM: f64 = 1e3;
const CLEARANCE_EPS_M: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    OpenSpanner,
    DeepSocket,
    HexKey,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FastenerSize {
    pub size_mm: f64,
    pub s_mm: f64,
    pub socket_od_mm: f64,
    pub spanner_swing_mm: f64,
    pub axial_clearance_mm: f64,
}

pub const ISO_FASTENER_CATALOG: [FastenerSize; 17] = [
    FastenerSize { size_mm: 3.0, s_mm: 5.5, socket_od_mm: 6.9, spanner_swing_mm: 12.0, axial_clearance_mm: 18.0 },
    FastenerSize { size_mm: 4.0, s_mm: 7.0, socket_od_mm: 10.5, spanner_swing_mm: 15.0, axial_clearance_mm: 22.0 },
    FastenerSize { size_mm: 5.0, s_mm: 8.0, socket_od_mm: 12.0, spanner_swing_mm: 18.0, axial_clearance_mm: 25.0 },
    FastenerSize { size_mm: 6.0, s_mm: 10.0, socket_od_mm: 14.5, spanner_swing_mm: 22.0, axial_clearance_mm: 30.0 },
    FastenerSize { size_mm: 8.0, s_mm: 13.0, socket_od_mm: 18.5, spanner_swing_mm: 28.0, axial_clearance_mm: 36.0 },
    FastenerSize { size_mm: 10.0, s_mm: 16.0, socket_od_mm: 22.5, spanner_swing_mm: 34.0, axial_clearance_mm: 42.0 },
    FastenerSize { size_mm: 12.0, s_mm: 18.0, socket_od_mm: 25.5, spanner_swing_mm: 39.0, axial_clearance_mm: 48.0 },
    FastenerSize { size_mm: 14.0, s_mm: 21.0, socket_od_mm: 29.5, spanner_swing_mm: 45.0, axial_clearance_mm: 54.0 },
    FastenerSize { size_mm: 16.0, s_mm: 24.0, socket_od_mm: 32.5, spanner_swing_mm: 51.0, axial_clearance_mm: 60.0 },
    FastenerSize { size_mm: 18.0, s_mm: 27.0, socket_od_mm: 36.5, spanner_swing_mm: 57.0, axial_clearance_mm: 65.0 },
    FastenerSize { size_mm: 20.0, s_mm: 30.0, socket_od_mm: 40.5, spanner_swing_mm: 64.0, axial_clearance_mm: 72.0 },
    FastenerSize { size_mm: 22.0, s_mm: 34.0, socket_od_mm: 45.5, spanner_swing_mm: 72.0, axial_clearance_mm: 78.0 },
    FastenerSize { size_mm: 24.0, s_mm: 36.0, socket_od_mm: 49.0, spanner_swing_mm: 77.0, axial_clearance_mm: 84.0 },
    FastenerSize { size_mm: 27.0, s_mm: 41.0, socket_od_mm: 55.5, spanner_swing_mm: 88.0, axial_clearance_mm: 92.0 },
    FastenerSize { size_mm: 30.0, s_mm: 46.0, socket_od_mm: 62.0, spanner_swing_mm: 98.0, axial_clearance_mm: 100.0 },
    FastenerSize { size_mm: 33.0, s_mm: 50.0, socket_od_mm: 68.0, spanner_swing_mm: 106.0, axial_clearance_mm: 110.0 },
    FastenerSize { size_mm: 36.0, s_mm: 55.0, socket_od_mm: 74.0, spanner_swing_mm: 116.0, axial_clearance_mm: 120.0 },
];

impl FastenerSize {
    #[must_use]
    pub fn catalog() -> &'static [Self] {
        &ISO_FASTENER_CATALOG
    }

    #[must_use]
    pub fn lookup(size_mm: f64) -> Option<Self> {
        if !size_mm.is_finite() || size_mm <= 0.0 {
            return None;
        }
        ISO_FASTENER_CATALOG
            .iter()
            .copied()
            .find(|entry| (entry.size_mm - size_mm).abs() <= 0.01 || entry.size_mm >= size_mm)
    }

    #[must_use]
    pub fn required_radius_mm(self, tool: ToolKind) -> f64 {
        match tool {
            ToolKind::OpenSpanner => self.spanner_swing_mm,
            ToolKind::DeepSocket => 0.5 * self.socket_od_mm,
            ToolKind::HexKey => 0.35 * self.s_mm,
        }
    }

    #[must_use]
    pub fn required_axial_mm(self, tool: ToolKind) -> f64 {
        match tool {
            ToolKind::OpenSpanner => self.s_mm.max(10.0),
            ToolKind::DeepSocket => self.axial_clearance_mm,
            ToolKind::HexKey => self.axial_clearance_mm,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolAccessQuery {
    pub fastener_id: String,
    pub size_mm: f64,
    pub head_origin: [f64; 3],
    pub axis_dir: [f64; 3],
    pub tool: ToolKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolAccessReport {
    pub fastener_id: String,
    pub accessible: bool,
    pub blocking_obstacles: Vec<String>,
    pub min_radial_clearance_mm: f64,
    pub required_radius_mm: f64,
    pub required_axial_mm: f64,
}

fn build_tool_cylinder(
    origin: Vec3,
    axis: Vec3,
    radius_m: f64,
    z_start_m: f64,
    z_end_m: f64,
) -> Result<TriMesh, MeshError> {
    let (u, v) = Vec3::orthonormal_basis(axis)?;
    let topo = TopoId::derive("tool_reach", "envelope", "clearance")?;
    let mut mesh = TriMesh::default();
    let mut bot_ring = Vec::with_capacity(CYLINDER_SEGMENTS);
    let mut top_ring = Vec::with_capacity(CYLINDER_SEGMENTS);
    let Ok(seg_u32) = u32::try_from(CYLINDER_SEGMENTS) else {
        return Err(MeshError::IndexOverflow);
    };
    let seg_f64 = f64::from(seg_u32);
    let p_bot_center = origin + axis.scale(z_start_m);
    let p_top_center = origin + axis.scale(z_end_m);
    for i in 0..CYLINDER_SEGMENTS {
        let Ok(i_u32) = u32::try_from(i) else {
            return Err(MeshError::IndexOverflow);
        };
        let angle = TAU * f64::from(i_u32) / seg_f64;
        let radial = u.scale(angle.cos() * radius_m) + v.scale(angle.sin() * radius_m);
        bot_ring.push(mesh.push_vertex(p_bot_center + radial)?);
        top_ring.push(mesh.push_vertex(p_top_center + radial)?);
    }
    let bot_center = mesh.push_vertex(p_bot_center)?;
    let top_center = mesh.push_vertex(p_top_center)?;
    for i in 0..CYLINDER_SEGMENTS {
        let next = (i + 1) % CYLINDER_SEGMENTS;
        let (Some(&b0), Some(&b1), Some(&t0), Some(&t1)) = (
            bot_ring.get(i),
            bot_ring.get(next),
            top_ring.get(i),
            top_ring.get(next),
        ) else {
            return Err(MeshError::IndexOverflow);
        };
        mesh.push_triangle([bot_center, b1, b0], topo)?;
        mesh.push_triangle([top_center, t0, t1], topo)?;
        mesh.push_triangle([b0, b1, t1], topo)?;
        mesh.push_triangle([b0, t1, t0], topo)?;
    }
    mesh.validate_buffers()?;
    Ok(mesh)
}

fn clip_poly_plane(poly: &[Vec3], origin: Vec3, axis: Vec3, bound: f64, keep_ge: bool) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    let Some(&(mut prev)) = poly.last() else {
        return out;
    };
    let mut prev_s = (prev - origin).dot(axis) - bound;
    let mut prev_in = if keep_ge { prev_s >= 0.0 } else { prev_s <= 0.0 };
    for &curr in poly {
        let curr_s = (curr - origin).dot(axis) - bound;
        let curr_in = if keep_ge { curr_s >= 0.0 } else { curr_s <= 0.0 };
        if curr_in {
            if !prev_in {
                let denom = curr_s - prev_s;
                if denom.abs() > CLEARANCE_EPS_M {
                    let t = -prev_s / denom;
                    out.push(prev + (curr - prev).scale(t));
                }
            }
            out.push(curr);
        } else if prev_in {
            let denom = curr_s - prev_s;
            if denom.abs() > CLEARANCE_EPS_M {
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

fn dist_origin_to_seg_2d(a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-24 {
        return (a.0 * a.0 + a.1 * a.1).sqrt();
    }
    let t = (-(a.0 * dx + a.1 * dy) / len_sq).clamp(0.0, 1.0);
    let px = a.0 + t * dx;
    let py = a.1 + t * dy;
    (px * px + py * py).sqrt()
}

fn orient_2d(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn point_in_convex_poly_2d(pts: &[(f64, f64)]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let Some(&(mut prev)) = pts.last() else {
        return false;
    };
    let mut has_pos = false;
    let mut has_neg = false;
    for &curr in pts {
        let o = orient_2d(prev, curr, (0.0, 0.0));
        if o > 1e-18 {
            has_pos = true;
        } else if o < -1e-18 {
            has_neg = true;
        }
        if has_pos && has_neg {
            return false;
        }
        prev = curr;
    }
    has_pos || has_neg
}

fn min_radial_dist_to_triangle(
    tri: [Vec3; 3],
    origin: Vec3,
    axis: Vec3,
    u: Vec3,
    v: Vec3,
    z_start_m: f64,
    z_end_m: f64,
) -> Option<f64> {
    let p_start = origin + axis.scale(z_start_m);
    if ray_triangle(p_start, axis, tri, z_end_m - z_start_m).is_some() {
        return Some(0.0);
    }
    let clipped_lo = clip_poly_plane(&tri, origin, axis, z_start_m, true);
    if clipped_lo.is_empty() {
        return None;
    }
    let clipped = clip_poly_plane(&clipped_lo, origin, axis, z_end_m, false);
    if clipped.is_empty() {
        return None;
    }
    let pts: Vec<(f64, f64)> = clipped
        .iter()
        .map(|&p| {
            let rel = p - origin;
            (rel.dot(u), rel.dot(v))
        })
        .collect();
    if point_in_convex_poly_2d(&pts) {
        return Some(0.0);
    }
    let mut best = f64::INFINITY;
    let &(mut prev) = pts.last()?;
    for &curr in &pts {
        let d = dist_origin_to_seg_2d(prev, curr);
        if d < best {
            best = d;
        }
        prev = curr;
    }
    Some(best)
}

fn min_radial_dist_to_mesh(
    mesh: &TriMesh,
    origin: Vec3,
    axis: Vec3,
    u: Vec3,
    v: Vec3,
    z_start_m: f64,
    z_end_m: f64,
) -> Result<f64, MeshError> {
    let mut best = f64::INFINITY;
    for ti in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(ti)?;
        if let Some(d) = min_radial_dist_to_triangle(tri, origin, axis, u, v, z_start_m, z_end_m)
            && d < best
        {
            best = d;
        }
    }
    Ok(best)
}

fn obstacle_blocks_tool(
    tool_mesh: &TriMesh,
    tool_bvh: &Lbvh,
    tool_mid: Vec3,
    obs_mesh: &TriMesh,
    obs_bvh: &Lbvh,
    radial_dist_m: f64,
    required_radius_m: f64,
) -> Result<bool, MeshError> {
    let tool_aabb = tool_mesh.aabb()?;
    let obs_aabb = obs_mesh.aabb()?;
    if tool_aabb.intersects(obs_aabb) {
        let clashes = tool_bvh.find_mesh_clashes(tool_mesh, obs_bvh, obs_mesh)?;
        if !clashes.is_empty() {
            return Ok(true);
        }
        if is_point_inside_mesh(tool_mid, obs_mesh, obs_bvh)? {
            return Ok(true);
        }
        let (first_tri, _tag) = obs_mesh.triangle(0)?;
        let obs_sample = triangle_centroid(first_tri);
        if is_point_inside_mesh(obs_sample, tool_mesh, tool_bvh)? {
            return Ok(true);
        }
    }
    Ok(radial_dist_m < required_radius_m - CLEARANCE_EPS_M)
}

pub fn check_tool_reach(
    query: &ToolAccessQuery,
    obstacles: &[(&str, &TriMesh)],
) -> Result<ToolAccessReport, MeshError> {
    let Some(spec) = FastenerSize::lookup(query.size_mm) else {
        return Err(MeshError::InvalidTolerance { name: "size_mm", value: query.size_mm });
    };
    let [ox, oy, oz] = query.head_origin;
    let origin = Vec3::new(ox, oy, oz);
    if !origin.is_finite() {
        return Err(MeshError::InvalidRayDirection);
    }
    let [ax, ay, az] = query.axis_dir;
    let axis = Vec3::new(ax, ay, az).try_normalize()?;
    let (u, v) = Vec3::orthonormal_basis(axis)?;
    let required_radius_mm = spec.required_radius_mm(query.tool);
    let required_axial_mm = spec.required_axial_mm(query.tool);
    let required_radius_m = required_radius_mm * MM_TO_M;
    let required_axial_m = required_axial_mm * MM_TO_M;
    let z_start_m = AXIAL_START_OFFSET_M.min(required_axial_m * 0.1);
    let z_end_m = required_axial_m;
    let tool_mesh = build_tool_cylinder(origin, axis, required_radius_m, z_start_m, z_end_m)?;
    let tool_bvh = Lbvh::from_mesh(&tool_mesh)?;
    let tool_mid = origin + axis.scale(0.5 * (z_start_m + z_end_m));

    let mut blocking_obstacles = Vec::new();
    let mut min_radial_dist_m = f64::INFINITY;

    for &(name, obs_mesh) in obstacles {
        obs_mesh.validate_buffers()?;
        if obs_mesh.triangle_count() == 0 {
            continue;
        }
        let obs_bvh = Lbvh::from_mesh(obs_mesh)?;
        let radial_dist_m =
            min_radial_dist_to_mesh(obs_mesh, origin, axis, u, v, z_start_m, z_end_m)?;
        if radial_dist_m < min_radial_dist_m {
            min_radial_dist_m = radial_dist_m;
        }
        if obstacle_blocks_tool(
            &tool_mesh,
            &tool_bvh,
            tool_mid,
            obs_mesh,
            &obs_bvh,
            radial_dist_m,
            required_radius_m,
        )? {
            blocking_obstacles.push(name.to_owned());
        }
    }

    let min_radial_clearance_mm = if min_radial_dist_m.is_finite() {
        (min_radial_dist_m - required_radius_m) * M_TO_MM
    } else {
        f64::INFINITY
    };

    Ok(ToolAccessReport {
        fastener_id: query.fastener_id.clone(),
        accessible: blocking_obstacles.is_empty(),
        blocking_obstacles,
        min_radial_clearance_mm,
        required_radius_mm,
        required_axial_mm,
    })
}
