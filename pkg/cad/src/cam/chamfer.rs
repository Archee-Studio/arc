use std::collections::BTreeMap;

use arc_kernel::geom::Vec3;
use arc_kernel::mesh::{Lbvh, TriMesh};

use crate::cam::error::CamError;
use crate::cam::toolpath::{Move, Operation};

const WELD_GRID: f64 = 1e4;
const MIN_DIHEDRAL_DEG: f64 = 20.0;
const MIN_UP_NORMAL_Z: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharpEdge {
    pub a: Vec3,
    pub b: Vec3,
    pub normal: Vec3,
    pub dihedral_deg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChamferSpec {
    pub chamfer_width_mm: f64,
    pub tip_diameter_mm: f64,
    pub flute_length_mm: f64,
    pub tool_number: u16,
    pub spindle_rpm: f64,
    pub feed_mm_min: f64,
    pub safe_z: f64,
    pub trim_clearance_mm: f64,
}

impl Default for ChamferSpec {
    fn default() -> Self {
        Self {
            chamfer_width_mm: 0.1,
            tip_diameter_mm: 0.4,
            flute_length_mm: 4.0,
            tool_number: 6,
            spindle_rpm: 8000.0,
            feed_mm_min: 600.0,
            safe_z: 30.0,
            trim_clearance_mm: 0.25,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChamferPlan {
    pub sharp_edges: Vec<SharpEdge>,
    pub chain_count: usize,
    pub axial_engagement_mm: f64,
    pub z_offset_mm: f64,
    pub xy_offset_mm: f64,
    pub operation: Operation,
}

fn quantize(p: Vec3) -> [i64; 3] {
    let q = |v: f64| {
        let s = (v * WELD_GRID).round();
        if !s.is_finite() {
            0_i64
        } else {
            let text = format!("{s:.0}");
            text.parse::<i64>().unwrap_or(0)
        }
    };
    [q(p.x), q(p.y), q(p.z)]
}

pub fn extract_sharp_edges(mesh: &TriMesh) -> Result<Vec<SharpEdge>, CamError> {
    let mut welded: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    let mut verts: Vec<Vec3> = Vec::new();
    let mut edges: BTreeMap<(u32, u32), Vec<(Vec3, Vec3)>> = BTreeMap::new();
    let mut intern = |p: Vec3| -> u32 {
        let key = quantize(p);
        if let Some(&id) = welded.get(&key) {
            return id;
        }
        let id = u32::try_from(verts.len()).unwrap_or(u32::MAX);
        verts.push(p);
        let _old = welded.insert(key, id);
        id
    };
    for tri_idx in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(tri_idx)?;
        let e1 = tri[1] - tri[0];
        let e2 = tri[2] - tri[0];
        let cross = e1.cross(e2);
        let norm = cross.norm();
        if norm <= 1e-12 {
            continue;
        }
        let n = cross.scale(1.0 / norm);
        let c = (tri[0] + tri[1] + tri[2]).scale(1.0 / 3.0);
        let ids = [intern(tri[0]), intern(tri[1]), intern(tri[2])];
        for (i, j) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            if i == j {
                continue;
            }
            let key = if i < j { (i, j) } else { (j, i) };
            edges.entry(key).or_default().push((n, c));
        }
    }
    let mut out = Vec::new();
    for ((i, j), faces) in edges {
        if faces.len() != 2 {
            continue;
        }
        let (Some(&(n1, c1)), Some(&(n2, c2))) = (faces.first(), faces.get(1)) else {
            continue;
        };
        let dot = n1.dot(n2).clamp(-1.0, 1.0);
        let dihedral_deg = dot.acos().to_degrees();
        if dihedral_deg <= MIN_DIHEDRAL_DEG {
            continue;
        }
        let sum = n1 + n2;
        let sl = sum.norm();
        if sl <= 1e-9 {
            continue;
        }
        let bis = sum.scale(1.0 / sl);
        if bis.z <= MIN_UP_NORMAL_Z {
            continue;
        }
        let (Some(&a), Some(&b)) = (verts.get(usize::try_from(i).unwrap_or(0)), verts.get(usize::try_from(j).unwrap_or(0))) else {
            continue;
        };
        if (c2 - a).dot(n1) >= -1e-6 && (c1 - a).dot(n2) >= -1e-6 {
            continue;
        }
        out.push(SharpEdge { a, b, normal: bis, dihedral_deg });
    }
    Ok(out)
}

fn chain_edges(edges: &[SharpEdge]) -> Vec<Vec<SharpEdge>> {
    let mut used = vec![false; edges.len()];
    let mut chains = Vec::new();
    for start in 0..edges.len() {
        if used.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(u) = used.get_mut(start) {
            *u = true;
        }
        let Some(first) = edges.get(start).copied() else { continue };
        let mut chain = vec![first];
        let mut tip = first.b;
        loop {
            let mut next_match: Option<(usize, SharpEdge)> = None;
            for (idx, cand) in edges.iter().enumerate() {
                if used.get(idx).copied().unwrap_or(true) {
                    continue;
                }
                if cand.a.distance(tip) < 1e-3 {
                    next_match = Some((idx, *cand));
                    break;
                }
                if cand.b.distance(tip) < 1e-3 {
                    let flipped = SharpEdge { a: cand.b, b: cand.a, normal: cand.normal, dihedral_deg: cand.dihedral_deg };
                    next_match = Some((idx, flipped));
                    break;
                }
            }
            let Some((idx, edge)) = next_match else { break };
            if let Some(u) = used.get_mut(idx) {
                *u = true;
            }
            tip = edge.b;
            chain.push(edge);
        }
        chains.push(chain);
    }
    chains
}

pub fn plan_chamfer_deburr(
    name: impl Into<String>,
    mesh: &TriMesh,
    bvh: Option<&Lbvh>,
    spec: ChamferSpec,
) -> Result<ChamferPlan, CamError> {
    let op_name = name.into();
    let sharp_edges = extract_sharp_edges(mesh)?;
    let chains = chain_edges(&sharp_edges);
    let ze = (0.5 * spec.flute_length_mm).clamp(1.0, 2.0);
    let z_offset_mm = -spec.chamfer_width_mm - ze;
    let xy_offset_mm = 0.5 * spec.tip_diameter_mm + ze;
    let mut moves = Vec::new();
    for chain in &chains {
        let mut pts = Vec::new();
        for (i, edge) in chain.iter().enumerate() {
            let h_len = edge.normal.x.hypot(edge.normal.y);
            let off_xy = if h_len > 1e-6 {
                Vec3::new(edge.normal.x / h_len * xy_offset_mm, edge.normal.y / h_len * xy_offset_mm, 0.0)
            } else {
                Vec3::ZERO
            };
            let p_a = Vec3::new(edge.a.x + off_xy.x, edge.a.y + off_xy.y, edge.a.z + z_offset_mm);
            let p_b = Vec3::new(edge.b.x + off_xy.x, edge.b.y + off_xy.y, edge.b.z + z_offset_mm);
            let safe_pt = |p: Vec3| -> bool {
                bvh.is_none_or(|tree| {
                    tree.min_distance_to_point(mesh, Vec3::new(p.x, p.y, p.z + ze))
                        .is_ok_and(|hit| hit.distance >= spec.trim_clearance_mm)
                })
            };
            if i == 0 && safe_pt(p_a) {
                pts.push(p_a);
            }
            if safe_pt(p_b) {
                pts.push(p_b);
            }
        }
        let Some(&first) = pts.first() else { continue };
        let z_top = spec.safe_z.max(first.z + ze + 5.0);
        moves.push(Move::Rapid { to: Vec3::new(first.x, first.y, z_top) });
        moves.push(Move::Linear { to: first, feed_mm_min: spec.feed_mm_min * 0.5 });
        for p in pts.iter().skip(1).copied() {
            moves.push(Move::Linear { to: p, feed_mm_min: spec.feed_mm_min });
        }
        if let Some(&last) = pts.last() {
            moves.push(Move::Rapid { to: Vec3::new(last.x, last.y, z_top) });
        }
    }
    Ok(ChamferPlan {
        sharp_edges,
        chain_count: chains.len(),
        axial_engagement_mm: ze,
        z_offset_mm,
        xy_offset_mm,
        operation: Operation {
            name: op_name,
            tool_number: spec.tool_number,
            spindle_rpm: spec.spindle_rpm,
            safe_z: spec.safe_z,
            moves,
        },
    })
}
