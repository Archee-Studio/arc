use std::mem::size_of;

use super::{
    Aabb3, LbvhNode, ManifoldSoa, MortonLbvh, NO_TWIN, Orientation, halfedge_next, halfedge_prev,
    morton3d_u30, orient3d_sos,
};

fn unit_cube() -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let pts = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let tris = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    (pts, tris)
}

fn octahedron() -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let pts = vec![
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let tris = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    (pts, tris)
}

fn subdivide_sphere(pts: &[[f64; 3]], tris: &[[u32; 3]]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    use std::collections::BTreeMap;
    let mut out_pts = pts.to_vec();
    let mut mid_cache: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut out_tris = Vec::with_capacity(tris.len() * 4);
    let mut midpoint = |a: u32, b: u32, verts: &mut Vec<[f64; 3]>| -> u32 {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(&idx) = mid_cache.get(&key) {
            return idx;
        }
        let pa = verts
            .get(usize::try_from(a).unwrap_or(0))
            .copied()
            .unwrap_or([0.0; 3]);
        let pb = verts
            .get(usize::try_from(b).unwrap_or(0))
            .copied()
            .unwrap_or([0.0; 3]);
        let mx = 0.5 * (pa[0] + pb[0]);
        let my = 0.5 * (pa[1] + pb[1]);
        let mz = 0.5 * (pa[2] + pb[2]);
        let inv = 1.0 / (mx * mx + my * my + mz * mz).sqrt();
        let idx = u32::try_from(verts.len()).unwrap_or(0);
        verts.push([mx * inv, my * inv, mz * inv]);
        mid_cache.insert(key, idx);
        idx
    };
    for &t in tris {
        let ab = midpoint(t[0], t[1], &mut out_pts);
        let bc = midpoint(t[1], t[2], &mut out_pts);
        let ca = midpoint(t[2], t[0], &mut out_pts);
        out_tris.push([t[0], ab, ca]);
        out_tris.push([t[1], bc, ab]);
        out_tris.push([t[2], ca, bc]);
        out_tris.push([ab, bc, ca]);
    }
    (out_pts, out_tris)
}

#[test]
fn closed_cube_audit_and_twins() {
    let (pts, tris) = unit_cube();
    let mesh = ManifoldSoa::from_points_and_tris(&pts, tris);
    let audit = mesh.audit();
    assert!(audit.is_closed_manifold);
    assert_eq!(audit.vertex_count, 8);
    assert_eq!(audit.face_count, 12);
    assert_eq!(audit.edge_count, 18);
    assert_eq!(audit.boundary_halfedges, 0);
    assert_eq!(audit.non_manifold_edges, 0);
    assert_eq!(audit.inconsistent_winding_edges, 0);
    assert_eq!(audit.euler_characteristic, 2);
    assert_eq!(audit.genus, 0);
    assert!((audit.signed_volume - 1.0).abs() < 1e-12);
    for he in 0..u32::try_from(mesh.halfedge_twin.len()).unwrap_or(0) {
        let twin = mesh.twin(he);
        assert!(twin.is_some());
        if let Some(t) = twin {
            assert_ne!(t, NO_TWIN);
            assert_eq!(mesh.twin(t), Some(he));
            assert_eq!(mesh.origin(he), mesh.dest(t));
            assert_eq!(mesh.dest(he), mesh.origin(t));
            assert_eq!(halfedge_prev(halfedge_next(he)), he);
        }
    }
}

#[test]
fn subdivided_octahedron_is_closed_manifold() {
    let (p0, t0) = octahedron();
    let (p1, t1) = subdivide_sphere(&p0, &t0);
    let (p2, t2) = subdivide_sphere(&p1, &t1);
    let mesh = ManifoldSoa::from_points_and_tris(&p2, t2);
    let audit = mesh.audit();
    assert!(audit.is_closed_manifold);
    assert_eq!(audit.euler_characteristic, 2);
    assert_eq!(audit.genus, 0);
    assert_eq!(audit.boundary_halfedges, 0);
    assert_eq!(audit.non_manifold_edges, 0);
    let expected_vol = (4.0 / 3.0) * std::f64::consts::PI;
    assert!(audit.signed_volume > 0.9 * expected_vol && audit.signed_volume < expected_vol);
    let oct = ManifoldSoa::from_points_and_tris(&p0, t0);
    let oct_audit = oct.audit();
    assert!(oct_audit.is_closed_manifold);
    assert_eq!(oct_audit.euler_characteristic, 2);
    assert!((oct_audit.signed_volume - (4.0 / 3.0)).abs() < 1e-12);
}

#[test]
fn open_box_and_t_junction_and_bad_winding() {
    let (pts, mut tris) = unit_cube();
    tris.truncate(10);
    let open = ManifoldSoa::from_points_and_tris(&pts, tris);
    let open_audit = open.audit();
    assert!(!open_audit.is_closed_manifold);
    assert_eq!(open_audit.boundary_halfedges, 4);
    assert_eq!(open_audit.non_manifold_edges, 0);

    let tj_pts = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let tj_tris = vec![[0, 1, 2], [1, 0, 3], [0, 1, 4]];
    let tj = ManifoldSoa::from_points_and_tris(&tj_pts, tj_tris);
    let tj_audit = tj.audit();
    assert!(!tj_audit.is_closed_manifold);
    assert_eq!(tj_audit.non_manifold_edges, 1);

    let bw_tris = vec![[0, 1, 2], [0, 1, 3]];
    let bw = ManifoldSoa::from_points_and_tris(&tj_pts, bw_tris);
    let bw_audit = bw.audit();
    assert!(!bw_audit.is_closed_manifold);
    assert_eq!(bw_audit.inconsistent_winding_edges, 1);
}

#[test]
fn orient3d_sos_degenerate_and_antisymmetric() {
    let vx = [0.0, 1.0, 0.0, 1.0, 2.0, 3.0];
    let vy = [0.0, 0.0, 1.0, 1.0, 2.0, 3.0];
    let vz = [0.0, 0.0, 0.0, 0.0, 2.0, 3.0];
    let s0 = orient3d_sos(&vx, &vy, &vz, 0, 1, 2, 3);
    assert_eq!(orient3d_sos(&vx, &vy, &vz, 1, 0, 2, 3), s0.flip());
    assert_eq!(orient3d_sos(&vx, &vy, &vz, 0, 2, 1, 3), s0.flip());
    assert_eq!(orient3d_sos(&vx, &vy, &vz, 0, 1, 3, 2), s0.flip());
    assert_eq!(orient3d_sos(&vx, &vy, &vz, 1, 2, 0, 3), s0);
    assert_eq!(orient3d_sos(&vx, &vy, &vz, 3, 2, 1, 0), s0);
    assert_ne!(s0.sign(), 0);

    let cx = [0.0, 1.0, 2.0, 3.0];
    let cy = [0.0, 1.0, 2.0, 3.0];
    let cz = [0.0, 1.0, 2.0, 3.0];
    let col = orient3d_sos(&cx, &cy, &cz, 0, 1, 2, 3);
    assert_eq!(orient3d_sos(&cx, &cy, &cz, 1, 0, 2, 3), col.flip());
    assert_eq!(orient3d_sos(&cx, &cy, &cz, 2, 3, 0, 1), col);

    let ix = [5.0, 5.0, 5.0, 5.0];
    let iy = [5.0, 5.0, 5.0, 5.0];
    let iz = [5.0, 5.0, 5.0, 5.0];
    let id = orient3d_sos(&ix, &iy, &iz, 0, 1, 2, 3);
    assert_eq!(id, Orientation::Negative);
    assert_eq!(
        orient3d_sos(&ix, &iy, &iz, 0, 1, 3, 2),
        Orientation::Positive
    );

    let tx = [0.0, 1.0, 0.0, 0.0];
    let ty = [0.0, 0.0, 1.0, 0.0];
    let tz = [0.0, 0.0, 0.0, 1.0];
    assert_eq!(
        orient3d_sos(&tx, &ty, &tz, 1, 2, 3, 0),
        Orientation::Positive
    );
    assert_eq!(
        orient3d_sos(&tx, &ty, &tz, 2, 1, 3, 0),
        Orientation::Negative
    );
}

#[derive(Clone, Copy)]
struct Rng64(u64);

impl Rng64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f64(&mut self) -> f64 {
        let mant = self.next_u64() >> 11;
        f64::from(u32::try_from(mant & 0x00ff_ffff).unwrap_or(0)) / 16_777_216.0
    }
}

#[test]
fn morton_monotonicity_and_node_size() {
    assert_eq!(size_of::<LbvhNode>(), 32);
    assert_eq!(morton3d_u30(0.0, 0.0, 0.0), 0);
    assert_eq!(morton3d_u30(1.0, 1.0, 1.0), 0x3fff_ffff);
    let steps = 16usize;
    let inv = 1.0 / f64::from(u32::try_from(steps).unwrap_or(1));
    for x in 0..steps {
        let fx = f64::from(u32::try_from(x).unwrap_or(0)) * inv;
        let fx1 = f64::from(u32::try_from(x + 1).unwrap_or(0)) * inv;
        for y in 0..steps {
            let fy = f64::from(u32::try_from(y).unwrap_or(0)) * inv;
            let fy1 = f64::from(u32::try_from(y + 1).unwrap_or(0)) * inv;
            let m0 = morton3d_u30(fx, fy, 0.25);
            assert!(m0 <= morton3d_u30(fx1, fy, 0.25));
            assert!(m0 <= morton3d_u30(fx, fy1, 0.25));
            assert!(m0 <= morton3d_u30(fx, fy, 0.5));
        }
    }
}

#[test]
fn lbvh_exact_recall_precision_vs_oracle() {
    let mut rng = Rng64(0x9e37_79b9_7f4a_7c15);
    let n = 500usize;
    let mut aabbs = Vec::with_capacity(n);
    for _ in 0..n {
        let cx = rng.next_f64() * 100.0;
        let cy = rng.next_f64() * 100.0;
        let cz = rng.next_f64() * 100.0;
        let hx = 0.5 + rng.next_f64() * 3.5;
        let hy = 0.5 + rng.next_f64() * 3.5;
        let hz = 0.5 + rng.next_f64() * 3.5;
        aabbs.push(Aabb3::new(
            [cx - hx, cy - hy, cz - hz],
            [cx + hx, cy + hy, cz + hz],
        ));
    }
    let lbvh = MortonLbvh::build(&aabbs);
    assert_eq!(lbvh.len(), n);
    assert_eq!(lbvh.node_count(), n - 1);

    let mut got = Vec::new();
    let mut exp = Vec::new();
    for _ in 0..80 {
        let cx = rng.next_f64() * 100.0;
        let cy = rng.next_f64() * 100.0;
        let cz = rng.next_f64() * 100.0;
        let h = 2.0 + rng.next_f64() * 12.0;
        let q = Aabb3::new([cx - h, cy - h, cz - h], [cx + h, cy + h, cz + h]);
        got.clear();
        exp.clear();
        lbvh.query_aabb(q.min, q.max, &mut got);
        for (i, &b) in aabbs.iter().enumerate() {
            if b.overlaps(q) {
                exp.push(u32::try_from(i).unwrap_or(0));
            }
        }
        got.sort_unstable();
        exp.sort_unstable();
        assert_eq!(got, exp);
    }

    let mut got_pairs = Vec::new();
    let mut exp_pairs = Vec::new();
    lbvh.find_self_overlaps(&mut got_pairs);
    for (i, &a) in aabbs.iter().enumerate() {
        for (j, &b) in aabbs.iter().enumerate().skip(i + 1) {
            if a.overlaps(b) {
                exp_pairs.push((u32::try_from(i).unwrap_or(0), u32::try_from(j).unwrap_or(0)));
            }
        }
    }
    got_pairs.sort_unstable();
    exp_pairs.sort_unstable();
    assert_eq!(got_pairs, exp_pairs);
    assert!(!got_pairs.is_empty());
}

#[test]
fn lbvh_identical_centroids_and_edge_cases() {
    let empty = MortonLbvh::build(&[]);
    assert!(empty.is_empty());
    let mut out = Vec::new();
    empty.query_aabb([0.0; 3], [1.0; 3], &mut out);
    assert!(out.is_empty());

    let single = MortonLbvh::build(&[Aabb3::new([0.0; 3], [1.0; 3])]);
    single.query_aabb([0.5; 3], [2.0; 3], &mut out);
    assert_eq!(out, vec![0]);

    let same = vec![Aabb3::new([1.0, 2.0, 3.0], [2.0, 3.0, 4.0]); 64];
    let lbvh = MortonLbvh::build(&same);
    let mut pairs = Vec::new();
    lbvh.find_self_overlaps(&mut pairs);
    assert_eq!(pairs.len(), 64 * 63 / 2);
}
