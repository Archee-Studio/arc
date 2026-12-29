use std::collections::BTreeMap;

use arc_kernel::geom::Vec3;
use arc_kernel::mesh::TriMesh;

const QUANT_INV_EPS: f64 = 1e6;
const DEG_AREA_EPS: f64 = 1e-16;
const VOL_SIGN_EPS: f64 = 1e-18;

#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceMeshReport {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub watertight: bool,
    pub degenerate_triangles: usize,
    pub inverted_triangles: usize,
    pub min_aspect_ratio: f64,
    pub max_aspect_ratio: f64,
    pub mean_aspect_ratio: f64,
    pub volume_m3: f64,
    pub surface_area_m2: f64,
    pub per_vertex_quality: Vec<f32>,
}

#[derive(Debug, Clone, Copy, Default)]
struct EdgeCounts {
    forward: usize,
    backward: usize,
}

#[derive(Debug, Clone, Copy)]
struct TriEdgeInfo {
    verts: [usize; 3],
    edges: [(usize, usize); 3],
}

fn quantize_coord(v: f64, inv_eps: f64) -> i64 {
    let scaled = (v * inv_eps).round();
    if !scaled.is_finite() {
        return 0;
    }
    let clamped = scaled.clamp(-9.0e15, 9.0e15);
    let mag = clamped.abs();
    if mag < 1.0 {
        return 0;
    }
    let bits = mag.to_bits();
    let exp_bits = (bits >> 52) & 0x7ff;
    if !(1023..=1075).contains(&exp_bits) {
        return 0;
    }
    let mant = (1_u64 << 52) | (bits & 0x000f_ffff_ffff_ffff);
    let shift = 1075 - exp_bits;
    let Ok(signed) = i64::try_from(mant >> shift) else {
        return 0;
    };
    if clamped < 0.0 { -signed } else { signed }
}

fn f64_to_unit_f32(v: f64) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return 0.0;
    }
    if v >= 1.0 {
        return 1.0;
    }
    let bits = v.to_bits();
    let exp = (bits >> 52) & 0x7ff;
    if exp < 897 {
        return 0.0;
    }
    let Ok(f32_exp) = u32::try_from(exp - 896) else {
        return 0.0;
    };
    let Ok(mant) = u32::try_from((bits >> 29) & 0x007f_ffff) else {
        return 0.0;
    };
    f32::from_bits((f32_exp << 23) | mant)
}

fn usize_to_f64(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::from(u32::MAX), f64::from)
}

fn mesh_vertex_at(mesh: &TriMesh, vi: usize) -> Option<Vec3> {
    let (&x, &y, &z) = (mesh.xs.get(vi)?, mesh.ys.get(vi)?, mesh.zs.get(vi)?);
    let p = Vec3::new(x, y, z);
    p.is_finite().then_some(p)
}

fn aspect_ratio_to_quality(ar: f64) -> f64 {
    let excess = (ar - 1.0).max(0.0);
    0.75 * (excess / (excess + 3.5))
}

fn edge_key(a: usize, b: usize) -> ((usize, usize), bool) {
    if a < b { ((a, b), true) } else { ((b, a), false) }
}

pub fn analyze_surface_mesh(mesh: &TriMesh) -> SurfaceMeshReport {
    let vertex_count = mesh.vertex_count();
    let triangle_count = mesh.triangle_count();
    if vertex_count == 0 || triangle_count == 0 {
        return SurfaceMeshReport {
            vertex_count,
            triangle_count,
            boundary_edges: 0,
            non_manifold_edges: 0,
            watertight: false,
            degenerate_triangles: 0,
            inverted_triangles: 0,
            min_aspect_ratio: 0.0,
            max_aspect_ratio: 0.0,
            mean_aspect_ratio: 0.0,
            volume_m3: 0.0,
            surface_area_m2: 0.0,
            per_vertex_quality: vec![0.0_f32; vertex_count],
        };
    }

    let mut pos_to_canon: BTreeMap<(i64, i64, i64), usize> = BTreeMap::new();
    let mut vertex_to_canon = Vec::with_capacity(vertex_count);
    for vi in 0..vertex_count {
        if let Some(p) = mesh_vertex_at(mesh, vi) {
            let key = (
                quantize_coord(p.x, QUANT_INV_EPS),
                quantize_coord(p.y, QUANT_INV_EPS),
                quantize_coord(p.z, QUANT_INV_EPS),
            );
            let next_id = pos_to_canon.len();
            let cid = *pos_to_canon.entry(key).or_insert(next_id);
            vertex_to_canon.push(cid);
        } else {
            vertex_to_canon.push(usize::MAX);
        }
    }

    let mut edges: BTreeMap<(usize, usize), EdgeCounts> = BTreeMap::new();
    let mut vertex_scores = vec![0.0_f64; vertex_count];
    let mut degenerate_triangles = 0_usize;
    let mut valid_triangles = 0_usize;
    let mut min_ar = f64::INFINITY;
    let mut max_ar = 0.0_f64;
    let mut sum_ar = 0.0_f64;
    let mut volume_m3 = 0.0_f64;
    let mut surface_area_m2 = 0.0_f64;
    let sqrt3 = 3.0_f64.sqrt();

    let mut tri_canon_edges: Vec<Option<TriEdgeInfo>> = Vec::with_capacity(triangle_count);

    for tri in &mesh.indices {
        let [u0, u1, u2] = *tri;
        let (Ok(i0), Ok(i1), Ok(i2)) =
            (usize::try_from(u0), usize::try_from(u1), usize::try_from(u2))
        else {
            degenerate_triangles += 1;
            tri_canon_edges.push(None);
            continue;
        };
        let (Some(v0), Some(v1), Some(v2)) = (
            mesh_vertex_at(mesh, i0),
            mesh_vertex_at(mesh, i1),
            mesh_vertex_at(mesh, i2),
        ) else {
            degenerate_triangles += 1;
            tri_canon_edges.push(None);
            continue;
        };
        let (Some(&c0), Some(&c1), Some(&c2)) = (
            vertex_to_canon.get(i0),
            vertex_to_canon.get(i1),
            vertex_to_canon.get(i2),
        ) else {
            degenerate_triangles += 1;
            tri_canon_edges.push(None);
            continue;
        };

        let area = 0.5 * (v1 - v0).cross(v2 - v0).norm();
        surface_area_m2 += area;
        volume_m3 += v0.dot(v1.cross(v2)) / 6.0;

        let pair_list = [(c0, c1), (c1, c2), (c2, c0)];
        let mut keys = [(0_usize, 0_usize); 3];
        for (slot, &(a, b)) in keys.iter_mut().zip(pair_list.iter()) {
            if a != b {
                let (key, fwd) = edge_key(a, b);
                let entry = edges.entry(key).or_default();
                if fwd {
                    entry.forward += 1;
                } else {
                    entry.backward += 1;
                }
                *slot = key;
            }
        }

        if !area.is_finite() || area <= DEG_AREA_EPS {
            degenerate_triangles += 1;
            for vi in [i0, i1, i2] {
                if let Some(sc) = vertex_scores.get_mut(vi) {
                    *sc = 1.0;
                }
            }
            tri_canon_edges.push(None);
            continue;
        }

        let l0 = (v1 - v0).norm();
        let l1 = (v2 - v1).norm();
        let l2 = (v0 - v2).norm();
        let longest = l0.max(l1).max(l2);
        let semi = 0.5 * (l0 + l1 + l2);
        let inradius = if semi > 0.0 { area / semi } else { 0.0 };
        if inradius <= 1e-9 || area <= 1e-12 {
            degenerate_triangles += 1;
            for vi in [i0, i1, i2] {
                if let Some(sc) = vertex_scores.get_mut(vi) {
                    *sc = 1.0;
                }
            }
            tri_canon_edges.push(None);
            continue;
        }

        let ar = ((longest / (2.0 * inradius)) / sqrt3).clamp(1.0, 999.0);
        valid_triangles += 1;
        if ar < min_ar {
            min_ar = ar;
        }
        if ar > max_ar {
            max_ar = ar;
        }
        sum_ar += ar;
        let q = aspect_ratio_to_quality(ar);
        for vi in [i0, i1, i2] {
            if let Some(sc) = vertex_scores.get_mut(vi) {
                *sc = sc.max(q);
            }
        }
        tri_canon_edges.push(Some(TriEdgeInfo { verts: [i0, i1, i2], edges: keys }));
    }

    let mut boundary_edges = 0_usize;
    let mut non_manifold_edges = 0_usize;
    for counts in edges.values() {
        let total = counts.forward + counts.backward;
        if total == 1 {
            boundary_edges += 1;
        } else if total > 2 {
            non_manifold_edges += 1;
        }
    }

    let watertight = triangle_count > 0 && boundary_edges == 0 && non_manifold_edges == 0;
    let mut inverted_triangles = 0_usize;

    for entry in &tri_canon_edges {
        let Some(TriEdgeInfo { verts: [i0, i1, i2], edges: keys }) = entry else {
            continue;
        };
        let mut consistent = 0_usize;
        let mut inconsistent = 0_usize;
        let mut has_boundary = false;
        let mut has_non_manifold = false;
        for &key in keys {
            if key.0 == key.1 {
                continue;
            }
            if let Some(counts) = edges.get(&key) {
                let total = counts.forward + counts.backward;
                if total == 1 {
                    has_boundary = true;
                } else if total > 2 {
                    has_non_manifold = true;
                } else if counts.forward == 1 && counts.backward == 1 {
                    consistent += 1;
                } else {
                    inconsistent += 1;
                }
            }
        }
        let is_inverted = inconsistent > consistent;
        if is_inverted {
            inverted_triangles += 1;
        }
        for vi in [*i0, *i1, *i2] {
            if let Some(sc) = vertex_scores.get_mut(vi) {
                if has_non_manifold {
                    *sc = sc.max(0.96);
                } else if is_inverted {
                    *sc = sc.max(0.92);
                } else if has_boundary {
                    *sc = sc.max(0.88);
                }
            }
        }
    }

    if watertight && volume_m3 < -VOL_SIGN_EPS && inverted_triangles == 0 {
        inverted_triangles = valid_triangles;
    }

    let (min_aspect_ratio, max_aspect_ratio, mean_aspect_ratio) = if valid_triangles > 0 {
        (min_ar, max_ar, sum_ar / usize_to_f64(valid_triangles))
    } else {
        (0.0, 0.0, 0.0)
    };

    let per_vertex_quality: Vec<f32> = vertex_scores
        .into_iter()
        .map(|s| f64_to_unit_f32(s.clamp(0.0, 1.0)))
        .collect();

    SurfaceMeshReport {
        vertex_count,
        triangle_count,
        boundary_edges,
        non_manifold_edges,
        watertight,
        degenerate_triangles,
        inverted_triangles,
        min_aspect_ratio,
        max_aspect_ratio,
        mean_aspect_ratio,
        volume_m3,
        surface_area_m2,
        per_vertex_quality,
    }
}

#[cfg(test)]
mod tests {
    use arc_kernel::geom::{TopoId, Vec3};
    use arc_kernel::mesh::TriMesh;

    use super::analyze_surface_mesh;

    fn make_box_mesh(lx: f64, ly: f64, lz: f64, omit_top: bool) -> TriMesh {
        let mut mesh = TriMesh::default();
        let tag = TopoId::from_bytes([0_u8; 32]);
        let verts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(lx, 0.0, 0.0),
            Vec3::new(lx, ly, 0.0),
            Vec3::new(0.0, ly, 0.0),
            Vec3::new(0.0, 0.0, lz),
            Vec3::new(lx, 0.0, lz),
            Vec3::new(lx, ly, lz),
            Vec3::new(0.0, ly, lz),
        ];
        for v in verts {
            let _ok = mesh.push_vertex(v);
        }
        let mut tris = vec![
            [0, 3, 2],
            [0, 2, 1],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        if !omit_top {
            tris.push([4, 5, 6]);
            tris.push([4, 6, 7]);
        }
        for tri in tris {
            let _ok = mesh.push_triangle(tri, tag);
        }
        mesh
    }

    #[test]
    fn watertight_box_passes_surface_quality() {
        let mesh = make_box_mesh(0.2, 0.1, 0.05, false);
        let rep = analyze_surface_mesh(&mesh);
        assert_eq!(rep.vertex_count, 8);
        assert_eq!(rep.triangle_count, 12);
        assert_eq!(rep.boundary_edges, 0);
        assert_eq!(rep.non_manifold_edges, 0);
        assert!(rep.watertight);
        assert_eq!(rep.degenerate_triangles, 0);
        assert_eq!(rep.inverted_triangles, 0);
        assert!((rep.volume_m3 - 0.001).abs() < 1e-9);
        assert!((rep.surface_area_m2 - 0.07).abs() < 1e-9);
        assert!(rep.min_aspect_ratio >= 1.0);
        assert!(rep.max_aspect_ratio >= rep.mean_aspect_ratio);
        assert_eq!(rep.per_vertex_quality.len(), 8);
        assert!(rep.per_vertex_quality.iter().all(|&q| q.is_finite() && (0.0..=0.8).contains(&q)));
    }

    #[test]
    fn open_box_reports_boundary_edges() {
        let mesh = make_box_mesh(0.1, 0.1, 0.1, true);
        let rep = analyze_surface_mesh(&mesh);
        assert!(!rep.watertight);
        assert_eq!(rep.boundary_edges, 4);
        assert_eq!(rep.non_manifold_edges, 0);
        assert_eq!(rep.per_vertex_quality.len(), 8);
        for vi in 4..8 {
            let q = rep.per_vertex_quality.get(vi).copied().unwrap_or(0.0);
            assert!(q >= 0.85, "expected boundary vertex quality >= 0.85, got {q}");
        }
    }
}
