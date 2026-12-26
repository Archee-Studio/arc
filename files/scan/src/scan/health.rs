use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{ScanBounds, Triangle};

const WELD_SCALE: f64 = 10_000.0;
const DEGENERATE_AREA_MM2: f64 = 1e-10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshHealth {
    pub triangle_count: usize,
    pub watertight: bool,
    pub open_boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate_triangles: usize,
    pub connected_shells: usize,
    pub shell_bounds: Vec<ScanBounds>,
}

type VKey = [i64; 3];
type EdgeKey = (VKey, VKey);

fn quantize_coord(v: f64) -> i64 {
    let scaled = (v * WELD_SCALE).round();
    format!("{scaled:.0}").parse::<i64>().unwrap_or(0)
}

fn v_key(p: [f64; 3]) -> VKey {
    [
        quantize_coord(p[0]),
        quantize_coord(p[1]),
        quantize_coord(p[2]),
    ]
}

fn edge_key(a: VKey, b: VKey) -> EdgeKey {
    if a <= b { (a, b) } else { (b, a) }
}

fn tri_area(tri: &Triangle) -> f64 {
    let e1 = [
        tri.v[1][0] - tri.v[0][0],
        tri.v[1][1] - tri.v[0][1],
        tri.v[1][2] - tri.v[0][2],
    ];
    let e2 = [
        tri.v[2][0] - tri.v[0][0],
        tri.v[2][1] - tri.v[0][1],
        tri.v[2][2] - tri.v[0][2],
    ];
    let cx = e1[1] * e2[2] - e1[2] * e2[1];
    let cy = e1[2] * e2[0] - e1[0] * e2[2];
    let cz = e1[0] * e2[1] - e1[1] * e2[0];
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}

fn dsu_find(parent: &mut [usize], mut x: usize) -> usize {
    while let Some(p) = parent.get(x).copied().filter(|&p| p != x) {
        let gp = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(x) {
            *slot = gp;
        }
        x = gp;
    }
    x
}

fn dsu_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = dsu_find(parent, a);
    let rb = dsu_find(parent, b);
    if ra != rb
        && let Some(slot) = parent.get_mut(rb)
    {
        *slot = ra;
    }
}

fn bounds_of(tris: &[&Triangle]) -> ScanBounds {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for tri in tris {
        for p in tri.v {
            min[0] = min[0].min(p[0]);
            min[1] = min[1].min(p[1]);
            min[2] = min[2].min(p[2]);
            max[0] = max[0].max(p[0]);
            max[1] = max[1].max(p[1]);
            max[2] = max[2].max(p[2]);
        }
    }
    ScanBounds { min, max }
}

fn shell_groups(tris: &[Triangle]) -> (HashMap<EdgeKey, Vec<usize>>, Vec<Vec<usize>>, usize) {
    let mut edges: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    let mut vert_owner: HashMap<VKey, usize> = HashMap::new();
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    let mut degenerate = 0_usize;
    for (idx, tri) in tris.iter().enumerate() {
        let k0 = v_key(tri.v[0]);
        let k1 = v_key(tri.v[1]);
        let k2 = v_key(tri.v[2]);
        if k0 == k1 || k1 == k2 || k2 == k0 || tri_area(tri) < DEGENERATE_AREA_MM2 {
            degenerate += 1;
        }
        for (a, b) in [(k0, k1), (k1, k2), (k2, k0)] {
            if a != b {
                let list = edges.entry(edge_key(a, b)).or_default();
                if let Some(&first) = list.first() {
                    dsu_union(&mut parent, first, idx);
                }
                list.push(idx);
            }
        }
        for k in [k0, k1, k2] {
            if let Some(&first) = vert_owner.get(&k) {
                dsu_union(&mut parent, first, idx);
            } else {
                vert_owner.insert(k, idx);
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for idx in 0..tris.len() {
        let root = dsu_find(&mut parent, idx);
        by_root.entry(root).or_default().push(idx);
    }
    let mut shells: Vec<Vec<usize>> = by_root.into_values().collect();
    shells.sort_by_key(|a| std::cmp::Reverse(a.len()));
    (edges, shells, degenerate)
}

#[must_use]
pub fn check_mesh_health(tris: &[Triangle]) -> MeshHealth {
    if tris.is_empty() {
        return MeshHealth {
            triangle_count: 0,
            watertight: false,
            open_boundary_edges: 0,
            non_manifold_edges: 0,
            degenerate_triangles: 0,
            connected_shells: 0,
            shell_bounds: Vec::new(),
        };
    }
    let (edges, shells, degenerate_triangles) = shell_groups(tris);
    let mut open_boundary_edges = 0_usize;
    let mut non_manifold_edges = 0_usize;
    for list in edges.values() {
        if list.len() == 1 {
            open_boundary_edges += 1;
        } else if list.len() > 2 {
            non_manifold_edges += 1;
        }
    }
    let watertight =
        open_boundary_edges == 0 && non_manifold_edges == 0 && degenerate_triangles == 0;
    let shell_bounds: Vec<ScanBounds> = shells
        .iter()
        .map(|idxs| {
            let group: Vec<&Triangle> = idxs.iter().filter_map(|&i| tris.get(i)).collect();
            bounds_of(&group)
        })
        .collect();
    MeshHealth {
        triangle_count: tris.len(),
        watertight,
        open_boundary_edges,
        non_manifold_edges,
        degenerate_triangles,
        connected_shells: shells.len(),
        shell_bounds,
    }
}

#[must_use]
pub fn split_shells(tris: &[Triangle]) -> Vec<Vec<Triangle>> {
    if tris.is_empty() {
        return Vec::new();
    }
    let (_edges, shells, _deg) = shell_groups(tris);
    shells
        .into_iter()
        .map(|idxs| {
            idxs.into_iter()
                .filter_map(|i| tris.get(i).copied())
                .collect()
        })
        .collect()
}
