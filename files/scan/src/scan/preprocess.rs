use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::Triangle;
use super::health::{check_mesh_health, split_shells};

const WELD_SCALE: f64 = 10_000.0;
const DEGENERATE_AREA_MM2: f64 = 1e-10;
const TAUBIN_LAMBDA: f64 = 0.5;
const TAUBIN_MU: f64 = -0.53;
const QUANT_CLAMP: f64 = 9.0e15;

type VKey = [i64; 3];
type EdgeKey = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreprocessOptions {
    pub voxel_mm: f64,
    pub smooth_iters: usize,
    pub fill_holes: bool,
    pub min_component_tris: usize,
}

impl Default for PreprocessOptions {
    fn default() -> Self {
        Self {
            voxel_mm: 0.0,
            smooth_iters: 0,
            fill_holes: true,
            min_component_tris: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshPreprocessReport {
    pub input_tris: usize,
    pub output_tris: usize,
    pub removed_degenerate: usize,
    pub removed_noise_components: usize,
    pub holes_filled: usize,
    pub watertight_after: bool,
}

fn quantize_scaled(v: f64, scale: f64) -> i64 {
    let scaled = (v * scale).round().clamp(-QUANT_CLAMP, QUANT_CLAMP);
    format!("{scaled:.0}").parse::<i64>().unwrap_or(0)
}

fn quantize_floor(v: f64, inv_step: f64) -> i64 {
    let scaled = (v * inv_step).floor().clamp(-QUANT_CLAMP, QUANT_CLAMP);
    format!("{scaled:.0}").parse::<i64>().unwrap_or(0)
}

fn v_key(p: [f64; 3]) -> VKey {
    [
        quantize_scaled(p[0], WELD_SCALE),
        quantize_scaled(p[1], WELD_SCALE),
        quantize_scaled(p[2], WELD_SCALE),
    ]
}

fn voxel_key(p: [f64; 3], inv_voxel: f64) -> VKey {
    [
        quantize_floor(p[0], inv_voxel),
        quantize_floor(p[1], inv_voxel),
        quantize_floor(p[2], inv_voxel),
    ]
}

fn is_finite_point(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

fn tri_normal_and_area(v: [[f64; 3]; 3]) -> ([f64; 3], f64) {
    let e1 = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let e2 = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let cx = e1[1] * e2[2] - e1[2] * e2[1];
    let cy = e1[2] * e2[0] - e1[0] * e2[2];
    let cz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (cx * cx + cy * cy + cz * cz).sqrt();
    if len <= 1e-18 {
        ([0.0, 0.0, 1.0], 0.0)
    } else {
        ([cx / len, cy / len, cz / len], 0.5 * len)
    }
}

fn make_triangle(v: [[f64; 3]; 3]) -> Option<Triangle> {
    if !(is_finite_point(v[0]) && is_finite_point(v[1]) && is_finite_point(v[2])) {
        return None;
    }
    let k0 = v_key(v[0]);
    let k1 = v_key(v[1]);
    let k2 = v_key(v[2]);
    if k0 == k1 || k1 == k2 || k2 == k0 {
        return None;
    }
    let (normal, area) = tri_normal_and_area(v);
    if area < DEGENERATE_AREA_MM2 {
        return None;
    }
    Some(Triangle { normal, v })
}

fn edge_key(a: usize, b: usize) -> EdgeKey {
    if a <= b { (a, b) } else { (b, a) }
}

fn usize_to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn filter_degenerate(tris: &[Triangle]) -> (Vec<Triangle>, usize) {
    let mut kept = Vec::with_capacity(tris.len());
    let mut removed = 0_usize;
    for tri in tris {
        if let Some(clean) = make_triangle(tri.v) {
            kept.push(clean);
        } else {
            removed += 1;
        }
    }
    (kept, removed)
}

fn voxel_cluster(tris: &[Triangle], voxel_mm: f64) -> (Vec<Triangle>, usize) {
    if !(voxel_mm.is_finite() && voxel_mm > 0.0) || tris.is_empty() {
        return (tris.to_vec(), 0);
    }
    let inv = 1.0 / voxel_mm;
    let mut accum: HashMap<VKey, ([f64; 3], usize)> = HashMap::new();
    for tri in tris {
        for p in tri.v {
            let key = voxel_key(p, inv);
            let entry = accum.entry(key).or_insert(([0.0, 0.0, 0.0], 0));
            entry.0[0] += p[0];
            entry.0[1] += p[1];
            entry.0[2] += p[2];
            entry.1 += 1;
        }
    }
    let mut centers: HashMap<VKey, [f64; 3]> = HashMap::with_capacity(accum.len());
    for (k, (sum, count)) in accum {
        let denom = usize_to_f64(count.max(1));
        centers.insert(k, [sum[0] / denom, sum[1] / denom, sum[2] / denom]);
    }
    let mut out = Vec::with_capacity(tris.len());
    let mut removed = 0_usize;
    for tri in tris {
        let k0 = voxel_key(tri.v[0], inv);
        let k1 = voxel_key(tri.v[1], inv);
        let k2 = voxel_key(tri.v[2], inv);
        if k0 == k1 || k1 == k2 || k2 == k0 {
            removed += 1;
            continue;
        }
        let (Some(&p0), Some(&p1), Some(&p2)) =
            (centers.get(&k0), centers.get(&k1), centers.get(&k2))
        else {
            removed += 1;
            continue;
        };
        if let Some(clean) = make_triangle([p0, p1, p2]) {
            out.push(clean);
        } else {
            removed += 1;
        }
    }
    (out, removed)
}

fn prune_noise_components(tris: Vec<Triangle>, min_tris: usize) -> (Vec<Triangle>, usize) {
    if min_tris == 0 || tris.is_empty() {
        return (tris, 0);
    }
    let shells = split_shells(&tris);
    let mut kept = Vec::with_capacity(tris.len());
    let mut removed_components = 0_usize;
    for shell in shells {
        if shell.len() < min_tris {
            removed_components += 1;
        } else {
            kept.extend(shell);
        }
    }
    (kept, removed_components)
}

struct IndexedMesh {
    verts: Vec<[f64; 3]>,
    faces: Vec<[usize; 3]>,
}

fn build_indexed(tris: &[Triangle]) -> IndexedMesh {
    let mut map: HashMap<VKey, usize> = HashMap::new();
    let mut verts = Vec::new();
    let mut faces = Vec::with_capacity(tris.len());
    for tri in tris {
        let mut idx = [0_usize; 3];
        for (slot, &p) in idx.iter_mut().zip(tri.v.iter()) {
            let key = v_key(p);
            let id = *map.entry(key).or_insert_with(|| {
                let next = verts.len();
                verts.push(p);
                next
            });
            *slot = id;
        }
        if idx[0] != idx[1] && idx[1] != idx[2] && idx[2] != idx[0] {
            faces.push(idx);
        }
    }
    IndexedMesh { verts, faces }
}

fn build_adjacency_and_boundary(mesh: &IndexedMesh) -> (Vec<Vec<usize>>, Vec<bool>) {
    let v_count = mesh.verts.len();
    let mut edge_counts: HashMap<EdgeKey, usize> = HashMap::new();
    for face in &mesh.faces {
        for (a, b) in [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])] {
            *edge_counts.entry(edge_key(a, b)).or_insert(0) += 1;
        }
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); v_count];
    let mut boundary = vec![false; v_count];
    for (&(a, b), &count) in &edge_counts {
        if let Some(list) = adj.get_mut(a) {
            list.push(b);
        }
        if let Some(list) = adj.get_mut(b) {
            list.push(a);
        }
        if count == 1 {
            if let Some(flag) = boundary.get_mut(a) {
                *flag = true;
            }
            if let Some(flag) = boundary.get_mut(b) {
                *flag = true;
            }
        }
    }
    (adj, boundary)
}

fn laplacian_step(verts: &mut [[f64; 3]], adj: &[Vec<usize>], pinned: &[bool], factor: f64) {
    let snapshot = verts.to_vec();
    for (idx, v) in verts.iter_mut().enumerate() {
        if pinned.get(idx).copied().unwrap_or(false) {
            continue;
        }
        let Some(neighbors) = adj.get(idx) else {
            continue;
        };
        if neighbors.is_empty() {
            continue;
        }
        let mut avg = [0.0_f64; 3];
        let mut seen = 0_usize;
        for &nb in neighbors {
            if let Some(p) = snapshot.get(nb) {
                avg[0] += p[0];
                avg[1] += p[1];
                avg[2] += p[2];
                seen += 1;
            }
        }
        if seen == 0 {
            continue;
        }
        let denom = usize_to_f64(seen);
        let base = snapshot.get(idx).copied().unwrap_or(*v);
        v[0] = base[0] + factor * (avg[0] / denom - base[0]);
        v[1] = base[1] + factor * (avg[1] / denom - base[1]);
        v[2] = base[2] + factor * (avg[2] / denom - base[2]);
    }
}

fn taubin_smooth(mesh: &mut IndexedMesh, iters: usize) {
    if iters == 0 || mesh.faces.is_empty() {
        return;
    }
    let (adj, pinned) = build_adjacency_and_boundary(mesh);
    for _ in 0..iters {
        laplacian_step(&mut mesh.verts, &adj, &pinned, TAUBIN_LAMBDA);
        laplacian_step(&mut mesh.verts, &adj, &pinned, TAUBIN_MU);
    }
}

fn collect_boundary_loops(faces: &[[usize; 3]]) -> Vec<Vec<usize>> {
    let mut edge_counts: HashMap<EdgeKey, usize> = HashMap::new();
    let mut directed: Vec<(usize, usize)> = Vec::new();
    for face in faces {
        for (a, b) in [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])] {
            *edge_counts.entry(edge_key(a, b)).or_insert(0) += 1;
            directed.push((a, b));
        }
    }
    let mut out_edges: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut boundary_edges: Vec<(usize, usize)> = Vec::new();
    for (a, b) in directed {
        if edge_counts.get(&edge_key(a, b)).copied().unwrap_or(0) == 1 {
            out_edges.entry(b).or_default().push(a);
            boundary_edges.push((b, a));
        }
    }
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut loops = Vec::new();
    for (start, second) in boundary_edges {
        if used.contains(&(start, second)) {
            continue;
        }
        let mut cycle = vec![start];
        used.insert((start, second));
        let mut cur = second;
        let mut closed = false;
        while cur != start {
            cycle.push(cur);
            let next_opt = out_edges
                .get(&cur)
                .and_then(|cands| cands.iter().copied().find(|&n| !used.contains(&(cur, n))));
            let Some(next) = next_opt else {
                break;
            };
            used.insert((cur, next));
            cur = next;
            if cur == start {
                closed = true;
            }
        }
        if cur == start {
            closed = true;
        }
        if closed && cycle.len() >= 3 {
            loops.push(cycle);
        }
    }
    loops
}

fn fill_holes_fan(mesh: &mut IndexedMesh) -> usize {
    let loops = collect_boundary_loops(&mesh.faces);
    let mut filled = 0_usize;
    for cycle in loops {
        if cycle.len() == 3 {
            if let (Some(&a), Some(&b), Some(&c)) = (cycle.first(), cycle.get(1), cycle.get(2)) {
                mesh.faces.push([a, b, c]);
                filled += 1;
            }
            continue;
        }
        let mut sum = [0.0_f64; 3];
        let mut valid = 0_usize;
        for &vid in &cycle {
            if let Some(p) = mesh.verts.get(vid) {
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                valid += 1;
            }
        }
        if valid < 3 {
            continue;
        }
        let denom = usize_to_f64(valid);
        let center_idx = mesh.verts.len();
        mesh.verts
            .push([sum[0] / denom, sum[1] / denom, sum[2] / denom]);
        let len = cycle.len();
        for i in 0..len {
            let Some(&a) = cycle.get(i) else { continue };
            let Some(&b) = cycle.get((i + 1) % len) else {
                continue;
            };
            if a != b {
                mesh.faces.push([a, b, center_idx]);
            }
        }
        filled += 1;
    }
    filled
}

fn indexed_to_triangles(mesh: &IndexedMesh) -> (Vec<Triangle>, usize) {
    let mut out = Vec::with_capacity(mesh.faces.len());
    let mut removed = 0_usize;
    for face in &mesh.faces {
        let (Some(&p0), Some(&p1), Some(&p2)) = (
            mesh.verts.get(face[0]),
            mesh.verts.get(face[1]),
            mesh.verts.get(face[2]),
        ) else {
            removed += 1;
            continue;
        };
        if let Some(tri) = make_triangle([p0, p1, p2]) {
            out.push(tri);
        } else {
            removed += 1;
        }
    }
    (out, removed)
}

#[must_use]
pub fn preprocess_scan_mesh(
    tris: &[Triangle],
    opts: &PreprocessOptions,
) -> (Vec<Triangle>, MeshPreprocessReport) {
    let input_tris = tris.len();
    let (clean, rem_initial) = filter_degenerate(tris);
    let (clustered, rem_voxel) = voxel_cluster(&clean, opts.voxel_mm);
    let (pruned, removed_noise_components) =
        prune_noise_components(clustered, opts.min_component_tris);
    if pruned.is_empty() {
        return (
            Vec::new(),
            MeshPreprocessReport {
                input_tris,
                output_tris: 0,
                removed_degenerate: rem_initial + rem_voxel,
                removed_noise_components,
                holes_filled: 0,
                watertight_after: false,
            },
        );
    }
    let mut indexed = build_indexed(&pruned);
    taubin_smooth(&mut indexed, opts.smooth_iters);
    let holes_filled = if opts.fill_holes {
        fill_holes_fan(&mut indexed)
    } else {
        0
    };
    let (output, rem_final) = indexed_to_triangles(&indexed);
    let health = check_mesh_health(&output);
    let report = MeshPreprocessReport {
        input_tris,
        output_tris: output.len(),
        removed_degenerate: rem_initial + rem_voxel + rem_final,
        removed_noise_components,
        holes_filled,
        watertight_after: health.watertight,
    };
    (output, report)
}
