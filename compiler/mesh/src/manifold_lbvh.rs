#![forbid(unsafe_code)]

pub const NO_TWIN: u32 = u32::MAX;
const LEAF_FLAG: u32 = 0x8000_0000;
const NO_NODE: u32 = u32::MAX;
const RBITS: u32 = 10;
const RBUCKETS: usize = 1 << RBITS;
const RMASK: u32 = (1u32 << RBITS) - 1;
const MAGIC_INT: f64 = 6_755_399_441_055_744.0;
const STACK_CAP: usize = 64;

#[inline]
fn u2z(v: u32) -> usize {
    usize::try_from(v).unwrap_or(0)
}
#[inline]
fn z2u(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(0)
}
#[inline]
fn u2i(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
    Positive,
    Negative,
}
impl Orientation {
    #[inline]
    pub const fn flip(self) -> Self {
        match self {
            Self::Positive => Self::Negative,
            Self::Negative => Self::Positive,
        }
    }
    #[inline]
    pub const fn sign(self) -> i32 {
        match self {
            Self::Positive => 1,
            Self::Negative => -1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ManifoldAudit {
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub boundary_halfedges: usize,
    pub non_manifold_edges: usize,
    pub inconsistent_winding_edges: usize,
    pub euler_characteristic: i64,
    pub genus: i64,
    pub is_closed_manifold: bool,
    pub signed_volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ManifoldSoa {
    pub vx: Vec<f64>,
    pub vy: Vec<f64>,
    pub vz: Vec<f64>,
    pub tri_verts: Vec<[u32; 3]>,
    pub halfedge_twin: Vec<u32>,
}

#[derive(Clone, Copy)]
struct EdgeRef {
    key: u64,
    he: u32,
    dir: u8,
}
#[derive(Default)]
struct EdgeStats {
    edges: usize,
    boundary: usize,
    non_manifold: usize,
    bad_wind: usize,
}

#[inline]
fn pack_edge(a: u32, b: u32) -> (u64, u8) {
    if a <= b {
        ((u64::from(a) << 32) | u64::from(b), 0)
    } else {
        ((u64::from(b) << 32) | u64::from(a), 1)
    }
}
#[inline]
pub const fn halfedge_tri(he: u32) -> u32 {
    he / 3
}
#[inline]
pub const fn halfedge_local(he: u32) -> u32 {
    he % 3
}
#[inline]
pub const fn halfedge_next(he: u32) -> u32 {
    let l = he % 3;
    (he / 3) * 3 + if l == 2 { 0 } else { l + 1 }
}
#[inline]
pub const fn halfedge_prev(he: u32) -> u32 {
    let l = he % 3;
    (he / 3) * 3 + if l == 0 { 2 } else { l - 1 }
}

fn collect_sorted_edges(tris: &[[u32; 3]]) -> Vec<EdgeRef> {
    let mut edges = Vec::with_capacity(tris.len().saturating_mul(3));
    for (ti, t) in tris.iter().enumerate() {
        let base = z2u(ti).saturating_mul(3);
        for (a, b, loc) in [(t[0], t[1], 0u32), (t[1], t[2], 1u32), (t[2], t[0], 2u32)] {
            let (key, dir) = pack_edge(a, b);
            edges.push(EdgeRef {
                key,
                he: base + loc,
                dir,
            });
        }
    }
    edges.sort_unstable_by_key(|e| (e.key, e.dir, e.he));
    edges
}

fn for_each_edge_run(edges: &[EdgeRef], mut f: impl FnMut(EdgeRef, Option<EdgeRef>, usize)) {
    let mut i = 0usize;
    while let Some(&first) = edges.get(i) {
        let mut end = i + 1;
        while let Some(cur) = edges.get(end) {
            if cur.key != first.key {
                break;
            }
            end += 1;
        }
        let len = end - i;
        f(
            first,
            if len == 2 {
                edges.get(i + 1).copied()
            } else {
                None
            },
            len,
        );
        i = end;
    }
}

fn set_twin(twins: &mut [u32], he: u32, twin: u32) {
    if let Some(slot) = twins.get_mut(u2z(he)) {
        *slot = twin;
    }
}

impl ManifoldSoa {
    pub fn from_soa(vx: Vec<f64>, vy: Vec<f64>, vz: Vec<f64>, tri_verts: Vec<[u32; 3]>) -> Self {
        let mut halfedge_twin = vec![NO_TWIN; tri_verts.len().saturating_mul(3)];
        let edges = collect_sorted_edges(&tri_verts);
        for_each_edge_run(&edges, |a, b, len| {
            if len == 2
                && let Some(sec) = b
                && a.dir != sec.dir
            {
                set_twin(&mut halfedge_twin, a.he, sec.he);
                set_twin(&mut halfedge_twin, sec.he, a.he);
            }
        });
        Self {
            vx,
            vy,
            vz,
            tri_verts,
            halfedge_twin,
        }
    }

    pub fn from_points_and_tris(points: &[[f64; 3]], tri_verts: Vec<[u32; 3]>) -> Self {
        let n = points.len();
        let (mut vx, mut vy, mut vz) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for p in points {
            vx.push(p[0]);
            vy.push(p[1]);
            vz.push(p[2]);
        }
        Self::from_soa(vx, vy, vz, tri_verts)
    }

    #[inline]
    pub fn twin(&self, he: u32) -> Option<u32> {
        let t = *self.halfedge_twin.get(usize::try_from(he).ok()?)?;
        if t == NO_TWIN { None } else { Some(t) }
    }
    #[inline]
    pub fn origin(&self, he: u32) -> Option<u32> {
        let t = self
            .tri_verts
            .get(usize::try_from(halfedge_tri(he)).ok()?)?;
        Some(match halfedge_local(he) {
            0 => t[0],
            1 => t[1],
            _ => t[2],
        })
    }
    #[inline]
    pub fn dest(&self, he: u32) -> Option<u32> {
        self.origin(halfedge_next(he))
    }
    #[inline]
    pub fn vertex(&self, idx: u32) -> Option<[f64; 3]> {
        let i = usize::try_from(idx).ok()?;
        Some([*self.vx.get(i)?, *self.vy.get(i)?, *self.vz.get(i)?])
    }
    #[inline]
    pub fn orient3d_sos(&self, ia: u32, ib: u32, ic: u32, id: u32) -> Orientation {
        orient3d_sos(&self.vx, &self.vy, &self.vz, ia, ib, ic, id)
    }

    pub fn signed_volume(&self) -> f64 {
        let mut acc = 0.0;
        for t in &self.tri_verts {
            let (Some(a), Some(b), Some(c)) =
                (self.vertex(t[0]), self.vertex(t[1]), self.vertex(t[2]))
            else {
                continue;
            };
            acc += a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        acc / 6.0
    }

    pub fn audit(&self) -> ManifoldAudit {
        let vc = self.vx.len().min(self.vy.len()).min(self.vz.len());
        let fc = self.tri_verts.len();
        let edges = collect_sorted_edges(&self.tri_verts);
        let mut st = EdgeStats::default();
        for_each_edge_run(&edges, |a, b, len| {
            st.edges += 1;
            if len == 1 {
                st.boundary += 1;
            } else if len == 2 {
                if let Some(sec) = b
                    && a.dir == sec.dir
                {
                    st.bad_wind += 1;
                }
            } else {
                st.non_manifold += 1;
            }
        });
        let eu = i64::try_from(vc).unwrap_or(0) - i64::try_from(st.edges).unwrap_or(0)
            + i64::try_from(fc).unwrap_or(0);
        let ok = fc > 0 && st.boundary == 0 && st.non_manifold == 0 && st.bad_wind == 0;
        ManifoldAudit {
            vertex_count: vc,
            edge_count: st.edges,
            face_count: fc,
            boundary_halfedges: st.boundary,
            non_manifold_edges: st.non_manifold,
            inconsistent_winding_edges: st.bad_wind,
            euler_characteristic: eu,
            genus: if ok && eu <= 2 { (2 - eu) / 2 } else { 0 },
            is_closed_manifold: ok,
            signed_volume: self.signed_volume(),
        }
    }
}

#[inline]
fn sign_of(v: f64) -> Option<Orientation> {
    if v > 0.0 {
        Some(Orientation::Positive)
    } else if v < 0.0 {
        Some(Orientation::Negative)
    } else {
        None
    }
}
#[inline]
fn det2(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (ax - cx) * (by - cy) - (ay - cy) * (bx - cx)
}
#[inline]
fn sort4_parity(ia: u32, ib: u32, ic: u32, id: u32) -> ([u32; 4], u32) {
    let (mut s, mut w) = ([ia, ib, ic, id], 0u32);
    if s[0] > s[1] {
        s.swap(0, 1);
        w += 1;
    }
    if s[2] > s[3] {
        s.swap(2, 3);
        w += 1;
    }
    if s[0] > s[2] {
        s.swap(0, 2);
        w += 1;
    }
    if s[1] > s[3] {
        s.swap(1, 3);
        w += 1;
    }
    if s[1] > s[2] {
        s.swap(1, 2);
        w += 1;
    }
    (s, w & 1)
}
#[inline]
fn pt_soa(vx: &[f64], vy: &[f64], vz: &[f64], idx: u32) -> [f64; 3] {
    let i = u2z(idx);
    [
        vx.get(i).copied().unwrap_or(0.0),
        vy.get(i).copied().unwrap_or(0.0),
        vz.get(i).copied().unwrap_or(0.0),
    ]
}

fn orient3d_sos_sorted(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]) -> Orientation {
    let ([x0, y0, z0], [x1, y1, z1], [x2, y2, z2], [x3, y3, z3]) = (p0, p1, p2, p3);
    let (ax, ay, az) = (x0 - x3, y0 - y3, z0 - z3);
    let (bx, by, bz) = (x1 - x3, y1 - y3, z1 - z3);
    let (cx, cy, cz) = (x2 - x3, y2 - y3, z2 - z3);
    let d4 = ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx);
    sign_of(d4)
        .or_else(|| sign_of(det2(y1, z1, y2, z2, y3, z3)))
        .or_else(|| sign_of(-det2(x1, z1, x2, z2, x3, z3)))
        .or_else(|| sign_of(det2(x1, y1, x2, y2, x3, y3)))
        .or_else(|| sign_of(-det2(y0, z0, y2, z2, y3, z3)))
        .or_else(|| sign_of(-cz))
        .or_else(|| sign_of(cy))
        .or_else(|| sign_of(det2(x0, z0, x2, z2, x3, z3)))
        .or_else(|| sign_of(-cx))
        .or_else(|| sign_of(det2(y0, z0, y1, z1, y3, z3)))
        .or_else(|| sign_of(bz))
        .or_else(|| sign_of(-by))
        .or_else(|| sign_of(-az))
        .unwrap_or(Orientation::Negative)
}

pub fn orient3d_sos(
    vx: &[f64],
    vy: &[f64],
    vz: &[f64],
    ia: u32,
    ib: u32,
    ic: u32,
    id: u32,
) -> Orientation {
    let (s, odd) = sort4_parity(ia, ib, ic, id);
    let base = orient3d_sos_sorted(
        pt_soa(vx, vy, vz, s[0]),
        pt_soa(vx, vy, vz, s[1]),
        pt_soa(vx, vy, vz, s[2]),
        pt_soa(vx, vy, vz, s[3]),
    );
    if odd == 1 { base.flip() } else { base }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb3 {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
impl Aabb3 {
    #[inline]
    pub const fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { min, max }
    }
    #[inline]
    pub fn overlaps(self, o: Self) -> bool {
        self.min[0] <= o.max[0]
            && self.max[0] >= o.min[0]
            && self.min[1] <= o.max[1]
            && self.max[1] >= o.min[1]
            && self.min[2] <= o.max[2]
            && self.max[2] >= o.min[2]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct LbvhNode {
    pub min: [f32; 3],
    pub left: u32,
    pub max: [f32; 3],
    pub right: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MortonLbvh {
    nodes: Vec<LbvhNode>,
    node_max_leaf: Vec<u32>,
    sorted_aabbs: Vec<Aabb3>,
    sorted_ids: Vec<u32>,
}

#[inline]
fn f64_to_f32_trunc(x: f64) -> f32 {
    if !x.is_finite() {
        return if x.is_nan() {
            f32::NAN
        } else if x.is_sign_negative() {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        };
    }
    let b = x.to_bits();
    let sign = u32::try_from((b >> 63) << 31).unwrap_or(0);
    let exp = i32::try_from((b >> 52) & 0x7ff).unwrap_or(0) - 896;
    if exp >= 255 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    if exp <= 0 {
        return f32::from_bits(sign);
    }
    let mant = u32::try_from((b >> 29) & 0x007f_ffff).unwrap_or(0);
    f32::from_bits(sign | (u32::try_from(exp).unwrap_or(0) << 23) | mant)
}
#[inline]
fn f64_to_f32_floor(x: f64) -> f32 {
    let t = f64_to_f32_trunc(x);
    if f64::from(t) > x {
        f32::from_bits(t.to_bits().wrapping_add(1))
    } else {
        t
    }
}
#[inline]
fn f64_to_f32_ceil(x: f64) -> f32 {
    let t = f64_to_f32_trunc(x);
    if f64::from(t) < x {
        f32::from_bits(t.to_bits().wrapping_add(1))
    } else {
        t
    }
}
#[inline]
fn box_to_f32(b: Aabb3) -> ([f32; 3], [f32; 3]) {
    let [a, c, e] = b.min;
    let [g, h, i] = b.max;
    (
        [
            f64_to_f32_floor(a),
            f64_to_f32_floor(c),
            f64_to_f32_floor(e),
        ],
        [f64_to_f32_ceil(g), f64_to_f32_ceil(h), f64_to_f32_ceil(i)],
    )
}
#[inline]
fn overlaps_f32(n: LbvhNode, qmin: [f32; 3], qmax: [f32; 3]) -> bool {
    n.min[0] <= qmax[0]
        && n.max[0] >= qmin[0]
        && n.min[1] <= qmax[1]
        && n.max[1] >= qmin[1]
        && n.min[2] <= qmax[2]
        && n.max[2] >= qmin[2]
}

#[inline]
pub const fn expand_bits_10(v: u32) -> u32 {
    let mut x = v & 0x03ff;
    x = (x | (x << 16)) & 0x0300_00ff;
    x = (x | (x << 8)) & 0x0300_f00f;
    x = (x | (x << 4)) & 0x030c_30c3;
    (x | (x << 2)) & 0x0924_9249
}
#[inline]
fn quantize10(norm: f64) -> u32 {
    let c = if norm.is_nan() {
        0.0
    } else {
        norm.clamp(0.0, 1.0)
    };
    u32::try_from((c * 1023.0 + MAGIC_INT).to_bits() & 0x3ff).unwrap_or(0)
}
#[inline]
pub fn morton3d_u30(nx: f64, ny: f64, nz: f64) -> u32 {
    (expand_bits_10(quantize10(nx)) << 2)
        | (expand_bits_10(quantize10(ny)) << 1)
        | expand_bits_10(quantize10(nz))
}

fn radix_scatter(
    sc: &[u32],
    si: &[u32],
    dc: &mut [u32],
    di: &mut [u32],
    hist: &mut [u32; RBUCKETS],
    shift: u32,
) {
    let mut sum = 0u32;
    for c in hist.iter_mut() {
        let v = *c;
        *c = sum;
        sum += v;
    }
    for (&code, &id) in sc.iter().zip(si.iter()) {
        if let Some(slot) = hist.get_mut(u2z((code >> shift) & RMASK)) {
            let pos = u2z(*slot);
            if let Some(c) = dc.get_mut(pos) {
                *c = code;
            }
            if let Some(d) = di.get_mut(pos) {
                *d = id;
            }
            *slot += 1;
        }
    }
}

#[inline]
fn bump(h: &mut [u32; RBUCKETS], b: u32) {
    if let Some(c) = h.get_mut(u2z(b & RMASK)) {
        *c += 1;
    }
}
fn encode_and_sort(aabbs: &[Aabb3]) -> (Vec<u32>, Vec<u32>) {
    let n = aabbs.len();
    let (mut cmin, mut cmax) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for b in aabbs {
        let (x, y, z) = (
            b.min[0] + b.max[0],
            b.min[1] + b.max[1],
            b.min[2] + b.max[2],
        );
        cmin = [cmin[0].min(x), cmin[1].min(y), cmin[2].min(z)];
        cmax = [cmax[0].max(x), cmax[1].max(y), cmax[2].max(z)];
    }
    let inv = [
        if cmax[0] > cmin[0] {
            1.0 / (cmax[0] - cmin[0])
        } else {
            0.0
        },
        if cmax[1] > cmin[1] {
            1.0 / (cmax[1] - cmin[1])
        } else {
            0.0
        },
        if cmax[2] > cmin[2] {
            1.0 / (cmax[2] - cmin[2])
        } else {
            0.0
        },
    ];
    let (mut codes, mut ids) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut h0, mut h1, mut h2) = ([0u32; RBUCKETS], [0u32; RBUCKETS], [0u32; RBUCKETS]);
    for (i, b) in aabbs.iter().enumerate() {
        let c = morton3d_u30(
            (b.min[0] + b.max[0] - cmin[0]) * inv[0],
            (b.min[1] + b.max[1] - cmin[1]) * inv[1],
            (b.min[2] + b.max[2] - cmin[2]) * inv[2],
        );
        codes.push(c);
        ids.push(z2u(i));
        bump(&mut h0, c);
        bump(&mut h1, c >> RBITS);
        bump(&mut h2, c >> (RBITS * 2));
    }
    let (mut tc, mut ti) = (vec![0u32; n], vec![0u32; n]);
    radix_scatter(&codes, &ids, &mut tc, &mut ti, &mut h0, 0);
    radix_scatter(&tc, &ti, &mut codes, &mut ids, &mut h1, RBITS);
    radix_scatter(&codes, &ids, &mut tc, &mut ti, &mut h2, RBITS * 2);
    (tc, ti)
}

#[inline]
fn delta(codes: &[u32], i: usize, j: usize) -> i32 {
    let (Some(&ci), Some(&cj)) = (codes.get(i), codes.get(j)) else {
        return -1;
    };
    if ci == cj {
        32 + u2i((z2u(i) ^ z2u(j)).leading_zeros())
    } else {
        u2i((ci ^ cj).leading_zeros())
    }
}

fn find_split(codes: &[u32], first: usize, last: usize) -> usize {
    let common = delta(codes, first, last);
    let (mut split, mut step) = (first, last - first);
    loop {
        step = step.div_ceil(2);
        let cand = split + step;
        if cand < last && delta(codes, first, cand) > common {
            split = cand;
        }
        if step <= 1 {
            break;
        }
    }
    split
}

fn child_bounds(ch: u32, sorted: &[Aabb3], nodes: &[LbvhNode]) -> ([f32; 3], [f32; 3]) {
    if (ch & LEAF_FLAG) != 0 {
        sorted
            .get(u2z(ch & !LEAF_FLAG))
            .copied()
            .map_or(([0.0; 3], [0.0; 3]), box_to_f32)
    } else {
        nodes
            .get(u2z(ch))
            .copied()
            .map_or(([0.0; 3], [0.0; 3]), |nd| (nd.min, nd.max))
    }
}

impl MortonLbvh {
    pub fn build(aabbs: &[Aabb3]) -> Self {
        let n = aabbs.len();
        if n <= 1 {
            return Self {
                nodes: Vec::new(),
                node_max_leaf: Vec::new(),
                sorted_aabbs: aabbs.to_vec(),
                sorted_ids: if n == 1 { vec![0] } else { Vec::new() },
            };
        }
        let (codes, ids) = encode_and_sort(aabbs);
        let mut sorted_aabbs = Vec::with_capacity(n);
        for &id in &ids {
            if let Some(&b) = aabbs.get(u2z(id)) {
                sorted_aabbs.push(b);
            }
        }
        let ni_cnt = n - 1;
        let mut nodes = vec![
            LbvhNode {
                min: [0.0; 3],
                left: 0,
                max: [0.0; 3],
                right: 0
            };
            ni_cnt
        ];
        let mut node_max_leaf = vec![0u32; ni_cnt];
        let mut order = Vec::with_capacity(ni_cnt);
        let mut st = [(0usize, 0usize, 0u32); STACK_CAP];
        if let Some(root) = st.get_mut(0) {
            *root = (0, n - 1, 0);
        }
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let Some(&(first, last, ni)) = st.get(sp) else {
                break;
            };
            let s = find_split(&codes, first, last);
            let su = z2u(s);
            let left = if s == first {
                LEAF_FLAG | su
            } else {
                if let Some(slot) = st.get_mut(sp) {
                    *slot = (first, s, su);
                    sp += 1;
                }
                su
            };
            let (ri, ru) = (s + 1, su + 1);
            let right = if ri == last {
                LEAF_FLAG | ru
            } else {
                if let Some(slot) = st.get_mut(sp) {
                    *slot = (ri, last, ru);
                    sp += 1;
                }
                ru
            };
            let iz = u2z(ni);
            if let Some(nd) = nodes.get_mut(iz) {
                nd.left = left;
                nd.right = right;
            }
            if let Some(ml) = node_max_leaf.get_mut(iz) {
                *ml = z2u(last);
            }
            order.push(ni);
        }
        for &ni in order.iter().rev() {
            let idx = u2z(ni);
            let Some(&nd) = nodes.get(idx) else {
                continue;
            };
            let (l0, l1) = child_bounds(nd.left, &sorted_aabbs, &nodes);
            let (r0, r1) = child_bounds(nd.right, &sorted_aabbs, &nodes);
            if let Some(o) = nodes.get_mut(idx) {
                o.min = [l0[0].min(r0[0]), l0[1].min(r0[1]), l0[2].min(r0[2])];
                o.max = [l1[0].max(r1[0]), l1[1].max(r1[1]), l1[2].max(r1[2])];
            }
        }
        Self {
            nodes,
            node_max_leaf,
            sorted_aabbs,
            sorted_ids: ids,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.sorted_ids.len()
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.sorted_ids.is_empty()
    }
    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    fn test_leaf(&self, ch: u32, q: Aabb3) -> Option<u32> {
        let li = u2z(ch & !LEAF_FLAG);
        if self.sorted_aabbs.get(li)?.overlaps(q) {
            self.sorted_ids.get(li).copied()
        } else {
            None
        }
    }

    pub fn query_aabb(&self, min: [f64; 3], max: [f64; 3], out: &mut Vec<u32>) {
        let q = Aabb3::new(min, max);
        if self.nodes.is_empty() {
            if let Some(id) = self.test_leaf(0, q) {
                out.push(id);
            }
            return;
        }
        let (qmin, qmax) = box_to_f32(q);
        let (mut st, mut sp, mut cur) = ([0u32; STACK_CAP], 0usize, 0u32);
        while let Ok(ci) = usize::try_from(cur) {
            let Some(&nd) = self.nodes.get(ci) else {
                break;
            };
            let mut nxt = NO_NODE;
            if overlaps_f32(nd, qmin, qmax) {
                if (nd.left & LEAF_FLAG) != 0 {
                    if let Some(id) = self.test_leaf(nd.left, q) {
                        out.push(id);
                    }
                } else {
                    nxt = nd.left;
                }
                if (nd.right & LEAF_FLAG) != 0 {
                    if let Some(id) = self.test_leaf(nd.right, q) {
                        out.push(id);
                    }
                } else if nxt == NO_NODE {
                    nxt = nd.right;
                } else if let Some(slot) = st.get_mut(sp) {
                    *slot = nd.right;
                    sp += 1;
                }
            }
            if nxt != NO_NODE {
                cur = nxt;
            } else if sp == 0 {
                break;
            } else {
                sp -= 1;
                cur = st.get(sp).copied().unwrap_or(NO_NODE);
            }
        }
    }

    pub fn find_self_overlaps(&self, out: &mut Vec<(u32, u32)>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut st = [0u32; STACK_CAP];
        for (li, (&qa, &oa)) in self
            .sorted_aabbs
            .iter()
            .zip(self.sorted_ids.iter())
            .enumerate()
        {
            let (lu, (qmin, qmax)) = (z2u(li), box_to_f32(qa));
            let (mut sp, mut cur) = (0usize, 0u32);
            while let Ok(ci) = usize::try_from(cur) {
                let Some(&nd) = self.nodes.get(ci) else {
                    break;
                };
                let mut nxt = NO_NODE;
                if self.node_max_leaf.get(ci).copied().unwrap_or(0) > lu
                    && overlaps_f32(nd, qmin, qmax)
                {
                    for ch in [nd.left, nd.right] {
                        if (ch & LEAF_FLAG) != 0 {
                            if (ch & !LEAF_FLAG) > lu
                                && let Some(ob) = self.test_leaf(ch, qa)
                            {
                                out.push(if oa <= ob { (oa, ob) } else { (ob, oa) });
                            }
                        } else if self.node_max_leaf.get(u2z(ch)).copied().unwrap_or(0) > lu {
                            if nxt == NO_NODE {
                                nxt = ch;
                            } else if let Some(slot) = st.get_mut(sp) {
                                *slot = ch;
                                sp += 1;
                            }
                        }
                    }
                }
                if nxt != NO_NODE {
                    cur = nxt;
                } else if sp == 0 {
                    break;
                } else {
                    sp -= 1;
                    cur = st.get(sp).copied().unwrap_or(NO_NODE);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "manifold_lbvh.test.rs"]
mod tests;
