use crate::geom::{Aabb3, TopoId, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{
    aabb_pair_overlap, moller_tri_tri, triangle_aabb_of, triangle_area, triangle_unit_normal,
    TriTriHit,
};

const MAX_SUBS_PER_TRI: usize = 4096;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TaggedTri {
    pub verts: [Vec3; 3],
    pub topo: TopoId,
}

fn dedup_ring(mut ring: Vec<Vec3>, tol: f64) -> Vec<Vec3> {
    let tol_sq = tol * tol;
    let mut out: Vec<Vec3> = Vec::with_capacity(ring.len());
    for p in ring.drain(..) {
        if out.last().is_none_or(|prev| prev.distance_sq(p) > tol_sq) {
            out.push(p);
        }
    }
    while out.len() >= 2 {
        if let (Some(&first), Some(&last)) = (out.first(), out.last()) {
            if first.distance_sq(last) <= tol_sq {
                let _ = out.pop();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    out
}

fn fan_triangulate(ring: &[Vec3], min_area: f64, out: &mut Vec<[Vec3; 3]>) {
    if ring.len() < 3 {
        return;
    }
    let Some(&p0) = ring.first() else {
        return;
    };
    for i in 1..(ring.len() - 1) {
        if let (Some(&p1), Some(&p2)) = (ring.get(i), ring.get(i + 1)) {
            let tri = [p0, p1, p2];
            if triangle_area(tri) > min_area {
                out.push(tri);
            }
        }
    }
}

fn split_tri_by_plane(
    tri: [Vec3; 3],
    plane_origin: Vec3,
    plane_normal: Vec3,
    dist_tol: f64,
    min_area: f64,
) -> Option<Vec<[Vec3; 3]>> {
    let d0 = (tri[0] - plane_origin).dot(plane_normal);
    let d1 = (tri[1] - plane_origin).dot(plane_normal);
    let d2 = (tri[2] - plane_origin).dot(plane_normal);
    let has_pos = d0 > dist_tol || d1 > dist_tol || d2 > dist_tol;
    let has_neg = d0 < -dist_tol || d1 < -dist_tol || d2 < -dist_tol;
    if !(has_pos && has_neg) {
        return None;
    }
    let mut front: Vec<Vec3> = Vec::with_capacity(4);
    let mut back: Vec<Vec3> = Vec::with_capacity(4);
    for (curr, next, dc, dn) in [
        (tri[0], tri[1], d0, d1),
        (tri[1], tri[2], d1, d2),
        (tri[2], tri[0], d2, d0),
    ] {
        if dc >= -dist_tol {
            front.push(curr);
        }
        if dc <= dist_tol {
            back.push(curr);
        }
        if (dc > dist_tol && dn < -dist_tol) || (dc < -dist_tol && dn > dist_tol) {
            let denom = dc - dn;
            if denom.abs() > 1e-15 {
                let t = dc / denom;
                let inter = curr + (next - curr).scale(t);
                front.push(inter);
                back.push(inter);
            }
        }
    }
    let front_ring = dedup_ring(front, dist_tol);
    let back_ring = dedup_ring(back, dist_tol);
    let mut pieces = Vec::with_capacity(3);
    fan_triangulate(&front_ring, min_area, &mut pieces);
    fan_triangulate(&back_ring, min_area, &mut pieces);
    if pieces.len() >= 2 {
        Some(pieces)
    } else {
        None
    }
}

fn edge_strictly_crosses_tri(
    p0: Vec3,
    p1: Vec3,
    tri: [Vec3; 3],
    normal: Vec3,
    dist_tol: f64,
) -> Option<Vec3> {
    let edge = p1 - p0;
    let edge_len = edge.norm();
    if edge_len <= dist_tol {
        return None;
    }
    let edge_normal = normal.cross(edge).scale(1.0 / edge_len);
    let d0 = (tri[0] - p0).dot(edge_normal);
    let d1 = (tri[1] - p0).dot(edge_normal);
    let d2 = (tri[2] - p0).dot(edge_normal);
    let has_pos = d0 > dist_tol || d1 > dist_tol || d2 > dist_tol;
    let has_neg = d0 < -dist_tol || d1 < -dist_tol || d2 < -dist_tol;
    if !(has_pos && has_neg) {
        return None;
    }
    let edge_dir = edge.scale(1.0 / edge_len);
    let s0 = (tri[0] - p0).dot(edge_dir);
    let s1 = (tri[1] - p0).dot(edge_dir);
    let s2 = (tri[2] - p0).dot(edge_dir);
    let s_min = s0.min(s1).min(s2);
    let s_max = s0.max(s1).max(s2);
    if s_max < -dist_tol || s_min > edge_len + dist_tol {
        return None;
    }
    Some(edge_normal)
}

fn split_sub_by_cutter(
    sub: [Vec3; 3],
    cutter: [Vec3; 3],
    dist_tol: f64,
    min_area: f64,
) -> Option<Vec<[Vec3; 3]>> {
    let sub_box = triangle_aabb_of(sub);
    let cut_box = triangle_aabb_of(cutter);
    if !aabb_pair_overlap(sub_box, cut_box, dist_tol) {
        return None;
    }
    let hit = moller_tri_tri(sub, cutter, dist_tol)?;
    match hit {
        TriTriHit::Segment(_, _) => {
            let cut_n = triangle_unit_normal(cutter)?;
            split_tri_by_plane(sub, cutter[0], cut_n, dist_tol, min_area)
        }
        TriTriHit::Coplanar => {
            let sub_n = triangle_unit_normal(sub)?;
            let mut work = vec![sub];
            let mut did_split = false;
            for (p0, p1) in [
                (cutter[0], cutter[1]),
                (cutter[1], cutter[2]),
                (cutter[2], cutter[0]),
            ] {
                let mut next = Vec::with_capacity(work.len() + 2);
                for piece in work {
                    if next.len() >= MAX_SUBS_PER_TRI {
                        next.push(piece);
                        continue;
                    }
                    if let Some(edge_n) =
                        edge_strictly_crosses_tri(p0, p1, piece, sub_n, dist_tol)
                        && let Some(mut parts) =
                            split_tri_by_plane(piece, p0, edge_n, dist_tol, min_area)
                    {
                        did_split = true;
                        next.append(&mut parts);
                        continue;
                    }
                    next.push(piece);
                }
                work = next;
            }
            if did_split { Some(work) } else { None }
        }
    }
}

pub(crate) fn split_mesh_against(
    src: &TriMesh,
    other: &TriMesh,
    other_bvh: &Lbvh,
    dist_tol: f64,
    min_area: f64,
) -> Result<Vec<TaggedTri>, MeshError> {
    let mut out = Vec::with_capacity(src.triangle_count());
    for ti in 0..src.triangle_count() {
        let (tri, topo) = src.triangle(ti)?;
        if triangle_area(tri) <= min_area {
            continue;
        }
        let tri_box = src.triangle_aabb(ti)?;
        let padded = Aabb3::try_new(
            tri_box.min - Vec3::new(dist_tol, dist_tol, dist_tol),
            tri_box.max + Vec3::new(dist_tol, dist_tol, dist_tol),
        )?;
        let candidates = other_bvh.find_clashes_against(padded);
        if candidates.is_empty() {
            out.push(TaggedTri { verts: tri, topo });
            continue;
        }
        let mut subs = vec![tri];
        for ci in candidates {
            let (cutter, _) = other.triangle(ci)?;
            if triangle_area(cutter) <= min_area {
                continue;
            }
            let mut next = Vec::with_capacity(subs.len() + 2);
            for sub in subs {
                if next.len() >= MAX_SUBS_PER_TRI {
                    next.push(sub);
                    continue;
                }
                if let Some(mut pieces) = split_sub_by_cutter(sub, cutter, dist_tol, min_area) {
                    next.append(&mut pieces);
                } else {
                    next.push(sub);
                }
            }
            subs = next;
        }
        for verts in subs {
            if triangle_area(verts) > min_area {
                out.push(TaggedTri { verts, topo });
            }
        }
    }
    Ok(out)
}
