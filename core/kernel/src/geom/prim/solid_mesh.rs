use std::collections::BTreeMap;

use crate::geom::error::GeomError;
use crate::geom::mass::MassProperties;
use crate::geom::math::{Aabb3, Vec3};
use crate::geom::profile::{cross2, u32_to_usize};
use crate::geom::topo::TopoId;

const EPS: f64 = 1e-12;
const AREA_EPS: f64 = 1e-18;

#[derive(Debug, Clone, PartialEq)]
pub struct SolidTriSurface {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub face_topos: Vec<TopoId>,
    pub mass_props: MassProperties,
    pub aabb: Aabb3,
    pub watertight: bool,
}

impl SolidTriSurface {
    pub fn build(
        positions: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
        face_topos: Vec<TopoId>,
    ) -> Result<Self, GeomError> {
        let normals = compute_vertex_normals(&positions, &triangles)?;
        Self::build_with_normals(positions, normals, triangles, face_topos)
    }

    pub fn build_with_normals(
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
        face_topos: Vec<TopoId>,
    ) -> Result<Self, GeomError> {
        if triangles.len() != face_topos.len() {
            return Err(GeomError::InvalidGeometry { detail: "triangle and topo count mismatch" });
        }
        if normals.len() != positions.len() {
            return Err(GeomError::InvalidGeometry { detail: "normal and position count mismatch" });
        }
        let aabb = Aabb3::from_points(&positions)?;
        for n in &normals {
            if !n.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
        }
        for tri in &triangles {
            for &idx in tri {
                let ui = u32_to_usize(idx)?;
                if ui >= positions.len() {
                    return Err(GeomError::IndexOverflow);
                }
            }
        }
        let watertight = check_watertight(&triangles);
        let (mass_props, _) = compute_mass_and_inertia(&positions, &triangles, watertight)?;
        Ok(Self { positions, normals, triangles, face_topos, mass_props, aabb, watertight })
    }

    #[must_use]
    pub fn inertia_tensor(&self) -> [[f64; 3]; 3] {
        match compute_mass_and_inertia(&self.positions, &self.triangles, self.watertight) {
            Ok((_, tensor)) => tensor,
            Err(_) => [[0.0; 3]; 3],
        }
    }
}

fn compute_vertex_normals(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
) -> Result<Vec<Vec3>, GeomError> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in triangles {
        let i0 = u32_to_usize(tri[0])?;
        let i1 = u32_to_usize(tri[1])?;
        let i2 = u32_to_usize(tri[2])?;
        let p0 = positions.get(i0).copied().ok_or(GeomError::IndexOverflow)?;
        let p1 = positions.get(i1).copied().ok_or(GeomError::IndexOverflow)?;
        let p2 = positions.get(i2).copied().ok_or(GeomError::IndexOverflow)?;
        let fn_vec = (p1 - p0).cross(p2 - p0);
        if let Some(n) = acc.get_mut(i0) {
            *n = *n + fn_vec;
        }
        if let Some(n) = acc.get_mut(i1) {
            *n = *n + fn_vec;
        }
        if let Some(n) = acc.get_mut(i2) {
            *n = *n + fn_vec;
        }
    }
    for n in &mut acc {
        let len = n.norm();
        *n = if len > EPS && len.is_finite() { n.scale(1.0 / len) } else { Vec3::UNIT_Z };
    }
    Ok(acc)
}

pub(crate) fn check_watertight(triangles: &[[u32; 3]]) -> bool {
    if triangles.is_empty() {
        return false;
    }
    let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for tri in triangles {
        let [a, b, c] = *tri;
        if a == b || b == c || c == a {
            continue;
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let entry = edges.entry((u, v)).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }
    if edges.is_empty() {
        return false;
    }
    for (&(u, v), &count) in &edges {
        if count != 1 {
            return false;
        }
        if edges.get(&(v, u)).copied() != Some(1) {
            return false;
        }
    }
    true
}

pub(crate) fn compute_signed_volume(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
) -> Result<f64, GeomError> {
    let Some(&origin) = positions.first() else {
        return Ok(0.0);
    };
    let mut vol6 = 0.0_f64;
    for tri in triangles {
        let p0 = positions.get(u32_to_usize(tri[0])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        let p1 = positions.get(u32_to_usize(tri[1])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        let p2 = positions.get(u32_to_usize(tri[2])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        vol6 += p0.dot(p1.cross(p2));
    }
    Ok(vol6 / 6.0)
}

fn compute_mass_and_inertia(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    watertight: bool,
) -> Result<(MassProperties, [[f64; 3]; 3]), GeomError> {
    let Some(&origin) = positions.first() else {
        return Err(GeomError::EmptyPointSet);
    };
    let mut area = 0.0_f64;
    let mut area_com = Vec3::ZERO;
    let mut vol6 = 0.0_f64;
    let mut com_sum = Vec3::ZERO;
    let mut cxx = 0.0_f64;
    let mut cyy = 0.0_f64;
    let mut czz = 0.0_f64;
    let mut cxy = 0.0_f64;
    let mut cxz = 0.0_f64;
    let mut cyz = 0.0_f64;

    for tri in triangles {
        let p0 = positions.get(u32_to_usize(tri[0])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        let p1 = positions.get(u32_to_usize(tri[1])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        let p2 = positions.get(u32_to_usize(tri[2])?).copied().ok_or(GeomError::IndexOverflow)? - origin;
        let tri_area = 0.5 * (p1 - p0).cross(p2 - p0).norm();
        area += tri_area;
        area_com = area_com + (p0 + p1 + p2).scale(tri_area / 3.0);

        if watertight {
            let v6 = p0.dot(p1.cross(p2));
            vol6 += v6;
            com_sum = com_sum + (p0 + p1 + p2).scale(v6);
            cxx += v6 * (p0.x * p0.x + p1.x * p1.x + p2.x * p2.x + p0.x * p1.x + p0.x * p2.x + p1.x * p2.x);
            cyy += v6 * (p0.y * p0.y + p1.y * p1.y + p2.y * p2.y + p0.y * p1.y + p0.y * p2.y + p1.y * p2.y);
            czz += v6 * (p0.z * p0.z + p1.z * p1.z + p2.z * p2.z + p0.z * p1.z + p0.z * p2.z + p1.z * p2.z);
            cxy += v6
                * (2.0 * (p0.x * p0.y + p1.x * p1.y + p2.x * p2.y)
                    + p0.x * (p1.y + p2.y)
                    + p1.x * (p0.y + p2.y)
                    + p2.x * (p0.y + p1.y));
            cxz += v6
                * (2.0 * (p0.x * p0.z + p1.x * p1.z + p2.x * p2.z)
                    + p0.x * (p1.z + p2.z)
                    + p1.x * (p0.z + p2.z)
                    + p2.x * (p0.z + p1.z));
            cyz += v6
                * (2.0 * (p0.y * p0.z + p1.y * p1.z + p2.y * p2.z)
                    + p0.y * (p1.z + p2.z)
                    + p1.y * (p0.z + p2.z)
                    + p2.y * (p0.z + p1.z));
        }
    }

    if !watertight || vol6.abs() <= AREA_EPS {
        let centroid = if area > AREA_EPS { origin + area_com.scale(1.0 / area) } else { origin };
        let mp = MassProperties {
            volume: 0.0,
            surface_area: area,
            centroid,
            inertia_diag: Vec3::ZERO,
        };
        return Ok((mp, [[0.0; 3]; 3]));
    }

    let sign = if vol6 < 0.0 { -1.0 } else { 1.0 };
    let vol = (vol6 / 6.0) * sign;
    let c = com_sum.scale(1.0 / (4.0 * vol6));
    let sxx = (cxx / 60.0) * sign;
    let syy = (cyy / 60.0) * sign;
    let szz = (czz / 60.0) * sign;
    let sxy = (cxy / 120.0) * sign;
    let sxz = (cxz / 120.0) * sign;
    let syz = (cyz / 120.0) * sign;

    let ixx = (syy + szz) - vol * (c.y * c.y + c.z * c.z);
    let iyy = (sxx + szz) - vol * (c.x * c.x + c.z * c.z);
    let izz = (sxx + syy) - vol * (c.x * c.x + c.y * c.y);
    let ixy = -sxy + vol * c.x * c.y;
    let ixz = -sxz + vol * c.x * c.z;
    let iyz = -syz + vol * c.y * c.z;

    let tensor = [[ixx, ixy, ixz], [ixy, iyy, iyz], [ixz, iyz, izz]];
    let mp = MassProperties {
        volume: vol,
        surface_area: area,
        centroid: origin + c,
        inertia_diag: Vec3::new(ixx, iyy, izz),
    };
    Ok((mp, tensor))
}

#[derive(Clone, Copy)]
struct RingNode {
    orig: usize,
    pt: (f64, f64),
}

pub fn triangulate_polygon_with_holes(
    outer: &[(f64, f64)],
    holes: &[&[(f64, f64)]],
) -> Result<Vec<[usize; 3]>, GeomError> {
    if outer.len() < 3 {
        return Err(GeomError::DegenerateProfile);
    }
    let mut ring: Vec<RingNode> = outer
        .iter()
        .copied()
        .enumerate()
        .map(|(orig, pt)| RingNode { orig, pt })
        .collect();

    let mut offset = outer.len();
    let mut hole_rings: Vec<(f64, usize, Vec<RingNode>)> = Vec::with_capacity(holes.len());
    for hole in holes {
        if hole.len() < 3 {
            return Err(GeomError::DegenerateProfile);
        }
        let mut max_x = f64::NEG_INFINITY;
        let mut max_idx = 0_usize;
        let mut nodes = Vec::with_capacity(hole.len());
        for (k, &pt) in hole.iter().enumerate() {
            if pt.0 > max_x {
                max_x = pt.0;
                max_idx = k;
            }
            nodes.push(RingNode { orig: offset + k, pt });
        }
        offset += hole.len();
        hole_rings.push((max_x, max_idx, nodes));
    }

    hole_rings.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, max_idx, h_nodes) in hole_rings {
        ring = splice_hole(ring, &h_nodes, max_idx)?;
    }

    ear_clip(&mut ring)
}

fn splice_hole(
    outer: Vec<RingNode>,
    hole: &[RingNode],
    hole_right_idx: usize,
) -> Result<Vec<RingNode>, GeomError> {
    let m = hole.get(hole_right_idx).copied().ok_or(GeomError::IndexOverflow)?;
    let mut best_t = f64::INFINITY;
    let mut best_edge = 0_usize;
    let mut found_edge = false;
    let mut hit_pt = (0.0_f64, 0.0_f64);
    let n = outer.len();

    for i in 0..n {
        let j = (i + 1) % n;
        let a = outer.get(i).copied().ok_or(GeomError::IndexOverflow)?.pt;
        let b = outer.get(j).copied().ok_or(GeomError::IndexOverflow)?.pt;
        let dy = b.1 - a.1;
        let crosses = (a.1 <= m.pt.1 && b.1 >= m.pt.1) || (b.1 <= m.pt.1 && a.1 >= m.pt.1);
        if !crosses {
            continue;
        }
        let x_hit = if dy.abs() <= EPS {
            let min_x = a.0.min(b.0);
            if min_x >= m.pt.0 - EPS { min_x } else { continue }
        } else {
            let t = (m.pt.1 - a.1) / dy;
            a.0 + t * (b.0 - a.0)
        };
        if x_hit >= m.pt.0 - EPS && x_hit - m.pt.0 < best_t {
            best_t = x_hit - m.pt.0;
            best_edge = i;
            hit_pt = (x_hit, m.pt.1);
            found_edge = true;
        }
    }
    if !found_edge {
        return Err(GeomError::InvalidGeometry { detail: "hole lies outside outer profile" });
    }

    let ea = outer.get(best_edge).copied().ok_or(GeomError::IndexOverflow)?;
    let eb = outer.get((best_edge + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
    let mut bridge_idx = if ea.pt.0 >= eb.pt.0 { best_edge } else { (best_edge + 1) % n };
    let mut bridge_pt = outer.get(bridge_idx).copied().ok_or(GeomError::IndexOverflow)?.pt;

    let mut min_angle = f64::INFINITY;
    for (idx, node) in outer.iter().enumerate() {
        if node.orig == ea.orig || node.orig == eb.orig {
            continue;
        }
        if node.pt.0 < m.pt.0 - EPS {
            continue;
        }
        if point_in_triangle_incl(node.pt, m.pt, hit_pt, bridge_pt) {
            let prev = outer.get((idx + n - 1) % n).copied().ok_or(GeomError::IndexOverflow)?.pt;
            let next = outer.get((idx + 1) % n).copied().ok_or(GeomError::IndexOverflow)?.pt;
            if cross2(prev, node.pt, next) < 0.0 {
                let ang = (node.pt.1 - m.pt.1).abs().atan2((node.pt.0 - m.pt.0).max(0.0));
                if ang < min_angle {
                    min_angle = ang;
                    bridge_idx = idx;
                    bridge_pt = node.pt;
                }
            }
        }
    }
    let _ = bridge_pt;

    let mut merged = Vec::with_capacity(n + hole.len() + 2);
    for (k, &node) in outer.iter().enumerate() {
        merged.push(node);
        if k == bridge_idx {
            for h_off in 0..=hole.len() {
                let h_node = hole
                    .get((hole_right_idx + h_off) % hole.len())
                    .copied()
                    .ok_or(GeomError::IndexOverflow)?;
                merged.push(h_node);
            }
            merged.push(node);
        }
    }
    Ok(merged)
}

fn ear_clip(ring: &mut Vec<RingNode>) -> Result<Vec<[usize; 3]>, GeomError> {
    let mut tris = Vec::with_capacity(ring.len());
    let max_iters = ring.len().saturating_mul(ring.len()).saturating_add(16);
    let mut iters = 0_usize;

    while ring.len() > 2 {
        iters += 1;
        if iters > max_iters {
            return Err(GeomError::DegenerateProfile);
        }
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let prev_i = (i + n - 1) % n;
            let next_i = (i + 1) % n;
            let a = ring.get(prev_i).copied().ok_or(GeomError::IndexOverflow)?;
            let b = ring.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let c = ring.get(next_i).copied().ok_or(GeomError::IndexOverflow)?;
            if a.orig == b.orig || b.orig == c.orig || c.orig == a.orig {
                continue;
            }
            let area2 = cross2(a.pt, b.pt, c.pt);
            if area2 <= AREA_EPS {
                continue;
            }
            let mut blocked = false;
            for (k, q) in ring.iter().enumerate() {
                if k == prev_i || k == i || k == next_i {
                    continue;
                }
                if q.orig == a.orig || q.orig == b.orig || q.orig == c.orig {
                    continue;
                }
                if same_pt(q.pt, a.pt) || same_pt(q.pt, b.pt) || same_pt(q.pt, c.pt) {
                    continue;
                }
                if point_in_triangle_incl(q.pt, a.pt, b.pt, c.pt) {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                tris.push([a.orig, b.orig, c.orig]);
                let _ = ring.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            if n == 3 {
                break;
            }
            return Err(GeomError::DegenerateProfile);
        }
    }
    Ok(tris)
}

fn same_pt(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= EPS && (a.1 - b.1).abs() <= EPS
}

fn point_in_triangle_incl(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let d1 = cross2(a, b, p);
    let d2 = cross2(b, c, p);
    let d3 = cross2(c, a, p);
    let has_neg = d1 < -EPS || d2 < -EPS || d3 < -EPS;
    let has_pos = d1 > EPS || d2 > EPS || d3 > EPS;
    !(has_neg && has_pos)
}
