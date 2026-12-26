#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use thiserror::Error;

pub const SNAPSHOT_MAGIC: &[u8; 8] = b"ARCSNAP1";
const HDR: usize = 38;
const CRC: usize = 4;
const VB: usize = 24;
const TB: usize = 12;
const MEPS: f64 = 1e-12;
const S: [u64; 7] = [
    0x1029_3847_56af_becd,
    0x243f_6a88_85a3_08d3,
    0x1319_8a2e_0370_7344,
    0xa409_3822_299f_31d0,
    0x082e_fa98_ec4e_6c89,
    0x4528_21e6_38d0_1377,
    0xbe54_66cf_34e9_0c6c,
];
type CrcT = [[u32; 256]; 8];
type Mh = [u64; 2];
type Id = CsgId;
type Bb = Aabb3;
type Nd = CsgNode;
type Re<T> = Result<T, SnapshotError>;
type Se = SnapshotError;
fn uz(v: u32) -> Option<usize> {
    usize::try_from(v).ok()
}
fn u3(v: usize) -> Option<u32> {
    u32::try_from(v).ok()
}
fn m64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
fn cf(v: f64) -> u64 {
    if v.is_nan() {
        return 0x7ff8_0000_0000_0000;
    }
    if v.is_infinite() {
        return v.to_bits();
    }
    let b = (if v.abs() <= 1e12 {
        (v * 1e9).round()
    } else {
        v
    })
    .to_bits();
    if (b & 0x7fff_ffff_ffff_ffff) == 0 {
        0
    } else {
        b
    }
}
fn ctbl() -> &'static CrcT {
    static CT: OnceLock<CrcT> = OnceLock::new();
    CT.get_or_init(|| {
        let mut t = [[0u32; 256]; 8];
        if let Some(t0) = t.first_mut() {
            for (i, s) in t0.iter_mut().enumerate() {
                let mut c = u3(i).unwrap_or(0);
                for _ in 0..8 {
                    c = if (c & 1) != 0 {
                        0xedb8_8320 ^ (c >> 1)
                    } else {
                        c >> 1
                    };
                }
                *s = c;
            }
        }
        for s in 1..8 {
            let (l, r) = t.split_at_mut(s);
            let (Some(t0), Some(pr), Some(cr)) = (l.first(), l.last(), r.first_mut()) else {
                continue;
            };
            for (d, &p) in cr.iter_mut().zip(pr) {
                let [p0, ..] = p.to_le_bytes();
                *d = (p >> 8) ^ t0.get(usize::from(p0)).copied().unwrap_or(0);
            }
        }
        t
    })
}
#[must_use]
pub fn crc32_slice8(bytes: &[u8]) -> u32 {
    let [t0, t1, t2, t3, t4, t5, t6, t7] = ctbl();
    let (mut crc, (ch, tl)) = (u32::MAX, bytes.as_chunks::<8>());
    let g = |r: &[u32; 256], b: u8| r.get(usize::from(b)).copied().unwrap_or(0);
    for &[b0, b1, b2, b3, b4, b5, b6, b7] in ch {
        let [c0, c1, c2, c3] = (crc ^ u32::from_le_bytes([b0, b1, b2, b3])).to_le_bytes();
        crc = g(t7, c0)
            ^ g(t6, c1)
            ^ g(t5, c2)
            ^ g(t4, c3)
            ^ g(t3, b4)
            ^ g(t2, b5)
            ^ g(t1, b6)
            ^ g(t0, b7);
    }
    for &b in tl {
        let [ix, ..] = (crc ^ u32::from(b)).to_le_bytes();
        crc = (crc >> 8) ^ g(t0, ix);
    }
    !crc
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct CsgId(pub u32);
impl CsgId {
    pub const NONE: Self = Self(u32::MAX);
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.0 != u32::MAX
    }
}
fn z3([a, b, c]: [f64; 3], [d, e, f]: [f64; 3], g: fn(f64, f64) -> f64) -> [f64; 3] {
    [g(a, d), g(b, e), g(c, f)]
}
fn l3([a, b, c]: [f64; 3], [d, e, f]: [f64; 3]) -> bool {
    a <= d && b <= e && c <= f
}
fn av(
    [r0, r1, r2]: [f64; 3],
    t: f64,
    [x0, y0, z0]: [f64; 3],
    [x1, y1, z1]: [f64; 3],
) -> (f64, f64) {
    let (a, b, c, d, e, f) = (r0 * x0, r0 * x1, r1 * y0, r1 * y1, r2 * z0, r2 * z1);
    (
        t + a.min(b) + c.min(d) + e.min(f),
        t + a.max(b) + c.max(d) + e.max(f),
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aabb3 {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
impl Default for Aabb3 {
    fn default() -> Self {
        Self::EMPTY
    }
}
impl Aabb3 {
    pub const EMPTY: Self = Self {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };
    #[must_use]
    pub const fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { min, max }
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.min.iter().chain(&self.max).any(|v| v.is_nan()) || !l3(self.min, self.max)
    }
    #[must_use]
    pub fn overlaps(&self, o: &Self) -> bool {
        !self.is_empty() && !o.is_empty() && l3(self.min, o.max) && l3(o.min, self.max)
    }
    #[must_use]
    pub fn contains(&self, o: &Self) -> bool {
        o.is_empty() || (!self.is_empty() && l3(self.min, o.min) && l3(o.max, self.max))
    }
    #[must_use]
    pub fn union(&self, o: &Self) -> Self {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        Self {
            min: z3(self.min, o.min, f64::min),
            max: z3(self.max, o.max, f64::max),
        }
    }
    #[must_use]
    pub fn intersect(&self, o: &Self) -> Self {
        if self.is_empty() || o.is_empty() {
            return Self::EMPTY;
        }
        let r = Self {
            min: z3(self.min, o.min, f64::max),
            max: z3(self.max, o.max, f64::min),
        };
        if r.is_empty() { Self::EMPTY } else { r }
    }
    #[must_use]
    pub fn transform_affine(&self, m: &[f64; 16]) -> Self {
        if self.is_empty() {
            return Self::EMPTY;
        }
        let [m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, ma, mb, _, _, _, _] = *m;
        let ((lx, hx), (ly, hy), (lz, hz)) = (
            av([m0, m1, m2], m3, self.min, self.max),
            av([m4, m5, m6], m7, self.min, self.max),
            av([m8, m9, ma], mb, self.min, self.max),
        );
        Self {
            min: [lx, ly, lz],
            max: [hx, hy, hz],
        }
    }
}

#[must_use]
pub const fn mat4_identity() -> [f64; 16] {
    [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]
}
#[must_use]
pub const fn mat4_translation(x: f64, y: f64, z: f64) -> [f64; 16] {
    [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z, 0., 0., 0., 1.]
}
#[must_use]
pub const fn mat4_scale(x: f64, y: f64, z: f64) -> [f64; 16] {
    [x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.]
}
#[must_use]
pub fn mat4_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let (mut o, (ar, _), (br, _)) = ([0.0; 16], a.as_chunks::<4>(), b.as_chunks::<4>());
    for (or, rr) in o.as_chunks_mut::<4>().0.iter_mut().zip(ar) {
        for (c, cl) in or.iter_mut().enumerate() {
            *cl = rr.iter().enumerate().fold(0.0, |ac, (k, &ak)| {
                br.get(k)
                    .and_then(|r| r.get(c))
                    .map_or(ac, |&bk| ak.mul_add(bk, ac))
            });
        }
    }
    o
}
#[must_use]
pub fn mat4_is_identity(m: &[f64; 16], eps: f64) -> bool {
    m.iter()
        .zip(mat4_identity())
        .all(|(&a, b)| (a - b).abs() <= eps)
}

#[derive(Clone, Debug, PartialEq)]
pub enum CsgNode {
    Empty,
    Leaf { tag: u32, aabb: Bb },
    Transform { mat4: [f64; 16], child: Id },
    Union(Vec<Id>),
    Intersect(Vec<Id>),
    Difference { base: Id, tools: Vec<Id> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CsgArena {
    nodes: Vec<Nd>,
}
impl CsgArena {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    pub fn with_capacity(c: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(c),
        }
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Nd> {
        self.nodes.get(uz(id.0)?)
    }
    #[must_use]
    pub fn nodes(&self) -> &[Nd] {
        &self.nodes
    }
    pub fn push(&mut self, n: Nd) -> Id {
        let i = u3(self.nodes.len()).unwrap_or(u32::MAX);
        self.nodes.push(n);
        CsgId(i)
    }
    pub fn empty(&mut self) -> Id {
        self.push(Nd::Empty)
    }
    pub fn leaf(&mut self, tag: u32, aabb: Bb) -> Id {
        self.push(Nd::Leaf { tag, aabb })
    }
    pub fn transform(&mut self, mat4: [f64; 16], child: Id) -> Id {
        self.push(Nd::Transform { mat4, child })
    }
    pub fn union(&mut self, cs: Vec<Id>) -> Id {
        self.push(Nd::Union(cs))
    }
    pub fn intersect(&mut self, cs: Vec<Id>) -> Id {
        self.push(Nd::Intersect(cs))
    }
    pub fn difference(&mut self, base: Id, tools: Vec<Id>) -> Id {
        self.push(Nd::Difference { base, tools })
    }
    #[must_use]
    pub fn node_aabb(&self, root: Id) -> Bb {
        let (mut ch, lk) = (vec![Bb::EMPTY; self.nodes.len()], |c: &[Bb], id: Id| {
            uz(id.0)
                .and_then(|i| c.get(i).copied())
                .unwrap_or(Bb::EMPTY)
        });
        for id in post_order(self, root) {
            let (Some(ix), Some(nd)) = (uz(id.0), self.get(id)) else {
                continue;
            };
            let bb = match nd {
                Nd::Empty => Bb::EMPTY,
                Nd::Leaf { aabb, .. } => *aabb,
                Nd::Transform { mat4, child } => lk(&ch, *child).transform_affine(mat4),
                Nd::Union(cs) => cs.iter().fold(Bb::EMPTY, |a, &c| a.union(&lk(&ch, c))),
                Nd::Intersect(cs) => cs.split_first().map_or(Bb::EMPTY, |(&f, r)| {
                    r.iter().fold(lk(&ch, f), |a, &c| a.intersect(&lk(&ch, c)))
                }),
                Nd::Difference { base, .. } => lk(&ch, *base),
            };
            if let Some(s) = ch.get_mut(ix) {
                *s = bb;
            }
        }
        lk(&ch, root)
    }
}
fn pch(n: &Nd, o: &mut Vec<Id>) {
    match n {
        Nd::Empty | Nd::Leaf { .. } => {}
        Nd::Transform { child, .. } => o.push(*child),
        Nd::Union(cs) | Nd::Intersect(cs) => o.extend_from_slice(cs),
        Nd::Difference { base, tools } => {
            o.push(*base);
            o.extend_from_slice(tools);
        }
    }
}
fn post_order(ar: &CsgArena, root: Id) -> Vec<Id> {
    let (mut st, mut sk, mut ord) = (
        vec![0u8; ar.len()],
        vec![root],
        Vec::with_capacity(ar.len()),
    );
    while let Some(id) = sk.pop() {
        let Some(ix) = uz(id.0) else { continue };
        let Some(v) = st.get_mut(ix) else { continue };
        if *v == 2 {
            continue;
        }
        if *v == 1 {
            *v = 2;
            ord.push(id);
            continue;
        }
        *v = 1;
        sk.push(id);
        if let Some(n) = ar.nodes.get(ix) {
            pch(n, &mut sk);
        }
    }
    ord
}
fn depth_refs(ar: &CsgArena, root: Id) -> (usize, usize, Vec<u32>) {
    let (ord, mut dp, mut rf, mut tm) = (
        post_order(ar, root),
        vec![0usize; ar.len()],
        vec![0u32; ar.len()],
        Vec::new(),
    );
    for &id in &ord {
        let (Some(ix), Some(nd)) = (uz(id.0), ar.get(id)) else {
            continue;
        };
        tm.clear();
        pch(nd, &mut tm);
        let mut mx = 0usize;
        for &c in &tm {
            let Some(ci) = uz(c.0) else { continue };
            if let Some(r) = rf.get_mut(ci) {
                *r = r.saturating_add(1);
            }
            if let Some(&d) = dp.get(ci) {
                mx = mx.max(d);
            }
        }
        if let Some(d) = dp.get_mut(ix) {
            *d = mx.saturating_add(1);
        }
    }
    (
        ord.len(),
        uz(root.0).and_then(|i| dp.get(i).copied()).unwrap_or(0),
        rf,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptStats {
    pub original_nodes: usize,
    pub optimized_nodes: usize,
    pub max_depth_before: usize,
    pub max_depth_after: usize,
    pub pruned_ops: usize,
    pub fused_transforms: usize,
}
struct Ctx<'a> {
    src: &'a CsgArena,
    rf: Vec<u32>,
    out: CsgArena,
    bbs: Vec<Bb>,
    mm: Vec<Id>,
    pr: usize,
    fu: usize,
}
#[derive(Clone, Copy, Eq, PartialEq)]
enum Op {
    U,
    I,
}
impl<'a> Ctx<'a> {
    fn new(src: &'a CsgArena, rf: Vec<u32>) -> Self {
        let n = src.len();
        Self {
            src,
            rf,
            out: CsgArena::with_capacity(n),
            bbs: Vec::with_capacity(n),
            mm: vec![Id::NONE; n],
            pr: 0,
            fu: 0,
        }
    }
    fn em(&mut self, n: Nd, bb: Bb) -> Id {
        let i = self.out.push(n);
        self.bbs.push(bb);
        i
    }
    fn bb(&self, id: Id) -> Bb {
        uz(id.0)
            .and_then(|i| self.bbs.get(i).copied())
            .unwrap_or(Bb::EMPTY)
    }
    fn emp(&self, id: Id) -> bool {
        matches!(self.out.get(id), Some(Nd::Empty) | None)
    }
    fn gm(&self, id: Id) -> Id {
        uz(id.0)
            .and_then(|i| self.mm.get(i).copied())
            .unwrap_or(Id::NONE)
    }
    fn sm(&mut self, id: Id, m: Id) {
        if let Some(s) = uz(id.0).and_then(|i| self.mm.get_mut(i)) {
            *s = m;
        }
    }
    fn rc(&self, id: Id) -> u32 {
        uz(id.0).and_then(|i| self.rf.get(i).copied()).unwrap_or(0)
    }
    fn spine(&self, base: Id, tools: &[Id], out: &mut Vec<Id>) -> Id {
        out.clear();
        out.extend_from_slice(tools);
        let mut cur = base;
        while let Some(Nd::Difference {
            base: nb,
            tools: nt,
        }) = self.src.get(cur)
        {
            if self.rc(cur) != 1 {
                break;
            }
            out.extend_from_slice(nt);
            cur = *nb;
        }
        cur
    }
    fn bal_un(&mut self, mut it: Vec<Id>) -> Id {
        let Some(&o) = it.first() else {
            return self.em(Nd::Empty, Bb::EMPTY);
        };
        let mut nx = Vec::with_capacity(it.len().div_ceil(2));
        while it.len() > 1 {
            nx.clear();
            let (ps, rm) = it.as_chunks::<2>();
            for &[a, b] in ps {
                let bb = self.bb(a).union(&self.bb(b));
                nx.push(self.em(Nd::Union(vec![a, b]), bb));
            }
            if let Some(&l) = rm.first() {
                nx.push(l);
            }
            std::mem::swap(&mut it, &mut nx);
        }
        it.first().copied().unwrap_or(o)
    }
    fn o_xf(&mut self, m: &[f64; 16], ch: Id) -> Id {
        let oc = self.gm(ch);
        if self.emp(oc) {
            self.pr += 1;
            return self.em(Nd::Empty, Bb::EMPTY);
        }
        if mat4_is_identity(m, MEPS) {
            self.fu += 1;
            return oc;
        }
        if let Some(Nd::Transform {
            mat4: im,
            child: ic,
        }) = self.out.get(oc).cloned()
        {
            let cb = mat4_mul(m, &im);
            self.fu += 1;
            if mat4_is_identity(&cb, MEPS) {
                return ic;
            }
            return self.em(
                Nd::Transform {
                    mat4: cb,
                    child: ic,
                },
                self.bb(ic).transform_affine(&cb),
            );
        }
        self.em(
            Nd::Transform {
                mat4: *m,
                child: oc,
            },
            self.bb(oc).transform_affine(m),
        )
    }
    fn o_ui(&mut self, cs: &[Id], op: Op) -> Id {
        let (mut fl, mut ac, mut sd) = (Vec::with_capacity(cs.len()), Bb::EMPTY, false);
        for &cid in cs {
            let oc = self.gm(cid);
            if self.emp(oc) {
                self.pr += 1;
                if op == Op::I {
                    return self.em(Nd::Empty, Bb::EMPTY);
                }
                continue;
            }
            let sub = match (op, self.out.get(oc).cloned()) {
                (Op::U, Some(Nd::Union(s))) | (Op::I, Some(Nd::Intersect(s))) => s,
                _ => vec![oc],
            };
            for s in sub {
                let sb = self.bb(s);
                ac = if op == Op::U {
                    ac.union(&sb)
                } else if sd {
                    ac.intersect(&sb)
                } else {
                    sd = true;
                    sb
                };
                if op == Op::I && ac.is_empty() {
                    self.pr += 1;
                    return self.em(Nd::Empty, Bb::EMPTY);
                }
                fl.push(s);
            }
        }
        match fl.len() {
            0 => self.em(Nd::Empty, Bb::EMPTY),
            1 => fl.first().copied().unwrap_or(Id::NONE),
            _ => self.em(
                if op == Op::U {
                    Nd::Union(fl)
                } else {
                    Nd::Intersect(fl)
                },
                ac,
            ),
        }
    }
    fn o_df(&mut self, base: Id, tools: &[Id]) -> Id {
        let (ob, bb) = (self.gm(base), self.bb(self.gm(base)));
        if self.emp(ob) {
            self.pr += 1;
            return self.em(Nd::Empty, Bb::EMPTY);
        }
        let (mut kp, mut sk) = (
            Vec::with_capacity(tools.len()),
            tools.iter().map(|&t| self.gm(t)).collect::<Vec<_>>(),
        );
        while let Some(ot) = sk.pop() {
            if self.emp(ot) || !self.bb(ot).overlaps(&bb) {
                self.pr += 1;
                continue;
            }
            if let Some(Nd::Union(s)) = self.out.get(ot).cloned() {
                sk.extend_from_slice(&s);
            } else {
                kp.push(ot);
            }
        }
        match kp.len() {
            0 => ob,
            1 => self.em(
                Nd::Difference {
                    base: ob,
                    tools: kp,
                },
                bb,
            ),
            _ => {
                let u = self.bal_un(kp);
                self.em(
                    Nd::Difference {
                        base: ob,
                        tools: vec![u],
                    },
                    bb,
                )
            }
        }
    }
    fn run(&mut self, root: Id) -> Id {
        let (mut st, mut sk, mut sp) = (vec![0u8; self.src.len()], vec![root], Vec::new());
        while let Some(id) = sk.pop() {
            let (Some(ix), Some(nd)) = (uz(id.0), self.src.get(id)) else {
                continue;
            };
            let Some(v) = st.get_mut(ix) else { continue };
            if *v == 2 {
                continue;
            }
            if *v == 0 {
                *v = 1;
                sk.push(id);
                if let Nd::Difference { base, tools } = nd {
                    let cb = self.spine(*base, tools, &mut sp);
                    sk.extend_from_slice(&sp);
                    sk.push(cb);
                } else {
                    pch(nd, &mut sk);
                }
                continue;
            }
            *v = 2;
            let mp = match nd {
                Nd::Empty => self.em(Nd::Empty, Bb::EMPTY),
                Nd::Leaf { aabb, .. } if aabb.is_empty() => {
                    self.pr += 1;
                    self.em(Nd::Empty, Bb::EMPTY)
                }
                Nd::Leaf { tag, aabb } => self.em(
                    Nd::Leaf {
                        tag: *tag,
                        aabb: *aabb,
                    },
                    *aabb,
                ),
                Nd::Transform { mat4, child } => self.o_xf(mat4, *child),
                Nd::Union(cs) => self.o_ui(cs, Op::U),
                Nd::Intersect(cs) => self.o_ui(cs, Op::I),
                Nd::Difference { base, tools } => {
                    let mut b = std::mem::take(&mut sp);
                    let cb = self.spine(*base, tools, &mut b);
                    let r = self.o_df(cb, &b);
                    sp = b;
                    r
                }
            };
            self.sm(id, mp);
        }
        self.gm(root)
    }
}
fn compact(ar: CsgArena, root: Id) -> (CsgArena, Id, usize) {
    let ord = post_order(&ar, root);
    let n = ar.len();
    let (mut mp, mut dp, mut out, mut mx) = (
        vec![Id::NONE; n],
        vec![0usize; n],
        CsgArena::with_capacity(ord.len()),
        0usize,
    );
    let g = |m: &[Id], id: Id| uz(id.0).and_then(|i| m.get(i).copied()).unwrap_or(Id::NONE);
    let gd = |d: &[usize], id: Id| uz(id.0).and_then(|i| d.get(i).copied()).unwrap_or(0);
    let ml = |m: &[Id], d: &[usize], cs: &[Id]| {
        (
            cs.iter().map(|&c| g(m, c)).collect::<Vec<_>>(),
            cs.iter().map(|&c| gd(d, c)).max().unwrap_or(0),
        )
    };
    for id in ord {
        let (Some(ix), Some(nd)) = (uz(id.0), ar.get(id)) else {
            continue;
        };
        let (nn, md) = match nd {
            Nd::Empty => (Nd::Empty, 1),
            Nd::Leaf { tag, aabb } => (
                Nd::Leaf {
                    tag: *tag,
                    aabb: *aabb,
                },
                1,
            ),
            Nd::Transform { mat4, child } => (
                Nd::Transform {
                    mat4: *mat4,
                    child: g(&mp, *child),
                },
                gd(&dp, *child) + 1,
            ),
            Nd::Union(cs) => {
                let (v, m) = ml(&mp, &dp, cs);
                (Nd::Union(v), m + 1)
            }
            Nd::Intersect(cs) => {
                let (v, m) = ml(&mp, &dp, cs);
                (Nd::Intersect(v), m + 1)
            }
            Nd::Difference { base, tools } => {
                let (v, m) = ml(&mp, &dp, tools);
                (
                    Nd::Difference {
                        base: g(&mp, *base),
                        tools: v,
                    },
                    gd(&dp, *base).max(m) + 1,
                )
            }
        };
        let nid = out.push(nn);
        if let Some(s) = mp.get_mut(ix) {
            *s = nid;
        }
        if let Some(s) = dp.get_mut(ix) {
            *s = md;
        }
        if id == root {
            mx = md;
        }
    }
    (out, g(&mp, root), mx)
}
#[must_use]
pub fn optimize_csg(ar: &CsgArena, root: Id) -> (CsgArena, Id, OptStats) {
    let (original_nodes, max_depth_before, rf) = depth_refs(ar, root);
    let mut ctx = Ctx::new(ar, rf);
    let nr = ctx.run(root);
    let (out, new_root, max_depth_after) = compact(ctx.out, nr);
    let optimized_nodes = out.len();
    (
        out,
        new_root,
        OptStats {
            original_nodes,
            optimized_nodes,
            max_depth_before,
            max_depth_after,
            pruned_ops: ctx.pr,
            fused_transforms: ctx.fu,
        },
    )
}

fn h_comm(cs: &[Id], hs: &[Mh], sd: u64) -> Mh {
    let (mut s0, mut s1, mut x0, mut x1, sb) = (0u64, 0u64, 0u64, 0u64, sd ^ S[6]);
    for &c in cs {
        let [h0, h1] = uz(c.0).and_then(|i| hs.get(i).copied()).unwrap_or([0, 0]);
        let (p0, p1) = (m64(h0 ^ sd), m64(h1 ^ sb));
        s0 = s0.wrapping_add(p0);
        s1 = s1.wrapping_add(p1);
        x0 ^= p0.rotate_left(17);
        x1 ^= p1.rotate_left(31);
    }
    let ln = u64::try_from(cs.len()).unwrap_or(u64::MAX);
    [
        m64(s0 ^ x0 ^ m64(ln ^ sd)),
        m64(s1 ^ x1 ^ m64(ln ^ sb.rotate_left(29))),
    ]
}
fn h_seq(mut h0: u64, mut h1: u64, vs: &[f64], rot: u32) -> Mh {
    for &v in vs {
        let q = cf(v);
        h0 = m64(h0 ^ q);
        h1 = m64(h1.wrapping_add(q.rotate_left(rot)));
    }
    [h0, h1]
}
fn h_node(n: &Nd, hs: &[Mh]) -> Mh {
    let gh = |id: Id| uz(id.0).and_then(|i| hs.get(i).copied()).unwrap_or([0, 0]);
    match n {
        Nd::Empty => [m64(S[0]), m64(S[0] ^ S[6])],
        Nd::Leaf { tag, aabb } => {
            let ([a, b, c], [d, e, f]) = (aabb.min, aabb.max);
            h_seq(
                m64(S[1] ^ u64::from(*tag)),
                m64(S[1] ^ S[6] ^ u64::from(*tag).rotate_left(19)),
                &[a, b, c, d, e, f],
                13,
            )
        }
        Nd::Transform { mat4, child } => {
            let [c0, c1] = gh(*child);
            h_seq(m64(S[2] ^ c0), m64(S[2] ^ S[6] ^ c1), mat4, 11)
        }
        Nd::Union(cs) => h_comm(cs, hs, S[3]),
        Nd::Intersect(cs) => h_comm(cs, hs, S[4]),
        Nd::Difference { base, tools } => {
            let ([b0, b1], [t0, t1]) = (gh(*base), h_comm(tools, hs, S[5]));
            [
                m64(S[5] ^ b0 ^ t0.rotate_left(23)),
                m64((S[5] ^ S[6]) ^ b1.wrapping_add(t1.rotate_left(7))),
            ]
        }
    }
}
#[must_use]
pub fn merkle_hash_all(ar: &CsgArena) -> Vec<Mh> {
    let (n, mut hs, mut dn, mut sk) = (
        ar.len(),
        vec![[0u64; 2]; ar.len()],
        vec![0u8; ar.len()],
        Vec::new(),
    );
    for raw in 0..n {
        if dn.get(raw).copied() == Some(2) {
            continue;
        }
        let Some(rt) = u3(raw).map(CsgId) else {
            continue;
        };
        sk.push(rt);
        h_walk(ar, &mut sk, &mut dn, &mut hs);
    }
    hs
}
fn h_walk(ar: &CsgArena, sk: &mut Vec<Id>, dn: &mut [u8], hs: &mut [Mh]) {
    while let Some(id) = sk.pop() {
        let (Some(ix), Some(nd)) = (uz(id.0), ar.get(id)) else {
            continue;
        };
        let Some(d) = dn.get_mut(ix) else { continue };
        if *d == 2 {
            continue;
        }
        if *d == 0 {
            *d = 1;
            sk.push(id);
            pch(nd, sk);
        } else {
            *d = 2;
            let h = h_node(nd, hs);
            if let Some(s) = hs.get_mut(ix) {
                *s = h;
            }
        }
    }
}
#[must_use]
pub fn merkle_hash(ar: &CsgArena, root: Id) -> Mh {
    let (mut hs, mut dn, mut sk) = (vec![[0u64; 2]; ar.len()], vec![0u8; ar.len()], vec![root]);
    h_walk(ar, &mut sk, &mut dn, &mut hs);
    uz(root.0)
        .and_then(|i| hs.get(i).copied())
        .unwrap_or([0, 0])
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefixCacheDiff {
    pub reusable: Vec<Id>,
    pub dirty: Vec<Id>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Zs {
    No,
    Yes,
}
#[must_use]
pub fn diff_prefix_cache(old_h: &[Mh], new_h: &[Mh]) -> PrefixCacheDiff {
    let cap = old_h.len().saturating_mul(2).max(16).next_power_of_two();
    let (msk, mu, mut sl, mut z) = (
        cap - 1,
        u64::try_from(cap - 1).unwrap_or(0),
        vec![[0u64; 2]; cap],
        Zs::No,
    );
    let si = |[a, b]: Mh| usize::try_from((a ^ b.rotate_left(17)) & mu).unwrap_or(0);
    for &h in old_h {
        if h == [0, 0] {
            z = Zs::Yes;
            continue;
        }
        let mut ix = si(h);
        while let Some(s) = sl.get_mut(ix) {
            if *s == [0, 0] || *s == h {
                *s = h;
                break;
            }
            ix = (ix + 1) & msk;
        }
    }
    let (mut reusable, mut dirty) = (Vec::with_capacity(new_h.len()), Vec::new());
    for (raw, &h) in new_h.iter().enumerate() {
        let (id, mut hit) = (
            CsgId(u3(raw).unwrap_or(u32::MAX)),
            h == [0, 0] && z == Zs::Yes,
        );
        if h != [0, 0] {
            let mut ix = si(h);
            while let Some(&c) = sl.get(ix) {
                if c == [0, 0] {
                    break;
                } else if c == h {
                    hit = true;
                    break;
                }
                ix = (ix + 1) & msk;
            }
        }
        if hit {
            reusable.push(id);
        } else {
            dirty.push(id);
        }
    }
    PrefixCacheDiff { reusable, dirty }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SnapshotError {
    #[error("trunc")]
    Truncated,
    #[error("magic")]
    BadMagic,
    #[error("ver")]
    VersionMismatch { expected: [u16; 3], found: [u16; 3] },
    #[error("crc")]
    ChecksumMismatch { expected: u32, found: u32 },
    #[error("tail")]
    TrailingBytes,
    #[error("cap")]
    CapacityExceeded,
    #[error("idx")]
    IndexOutOfRange,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GeometrySnapshot {
    pub kernel_version: [u16; 3],
    pub merkle_hash: Mh,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}
fn ce<T>(o: Option<T>) -> Re<T> {
    o.ok_or(Se::CapacityExceeded)
}
fn pl(vl: usize, tl: usize) -> Re<(usize, usize, usize)> {
    let (vb, tb) = (ce(vl.checked_mul(VB))?, ce(tl.checked_mul(TB))?);
    Ok((
        vb,
        tb,
        ce(HDR.checked_add(vb).and_then(|n| n.checked_add(tb)))?,
    ))
}
pub fn encode_snapshot(s: &GeometrySnapshot) -> Re<Vec<u8>> {
    let (vc, tc) = (ce(u3(s.vertices.len()))?, ce(u3(s.triangles.len()))?);
    let mut b = Vec::with_capacity(ce(pl(s.vertices.len(), s.triangles.len())?
        .2
        .checked_add(CRC))?);
    b.extend_from_slice(SNAPSHOT_MAGIC);
    for v in s.kernel_version {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for h in s.merkle_hash {
        b.extend_from_slice(&h.to_le_bytes());
    }
    b.extend_from_slice(&vc.to_le_bytes());
    b.extend_from_slice(&tc.to_le_bytes());
    for &x in s.vertices.iter().flatten() {
        b.extend_from_slice(&x.to_le_bytes());
    }
    for &i in s.triangles.iter().flatten() {
        b.extend_from_slice(&i.to_le_bytes());
    }
    b.extend_from_slice(&crc32_slice8(&b).to_le_bytes());
    Ok(b)
}
fn r<const N: usize>(sl: &[u8], o: usize) -> Re<[u8; N]> {
    sl.get(o..o + N)
        .ok_or(Se::Truncated)?
        .try_into()
        .map_err(|_err| Se::Truncated)
}
pub fn decode_snapshot(bytes: &[u8], expected_version: [u16; 3]) -> Re<GeometrySnapshot> {
    if bytes.len() < HDR + CRC {
        return Err(Se::Truncated);
    }
    let (b, tl) = bytes
        .split_at_checked(bytes.len() - CRC)
        .ok_or(Se::Truncated)?;
    if b.get(..8) != Some(SNAPSHOT_MAGIC.as_slice()) {
        return Err(Se::BadMagic);
    }
    let (fc, ec) = (
        u32::from_le_bytes(tl.try_into().map_err(|_err| Se::Truncated)?),
        crc32_slice8(b),
    );
    if fc != ec {
        return Err(Se::ChecksumMismatch {
            expected: ec,
            found: fc,
        });
    }
    let fd = [
        u16::from_le_bytes(r(b, 8)?),
        u16::from_le_bytes(r(b, 10)?),
        u16::from_le_bytes(r(b, 12)?),
    ];
    if fd != expected_version {
        return Err(Se::VersionMismatch {
            expected: expected_version,
            found: fd,
        });
    }
    let mh = [u64::from_le_bytes(r(b, 14)?), u64::from_le_bytes(r(b, 22)?)];
    let (vc, tc) = (u32::from_le_bytes(r(b, 30)?), u32::from_le_bytes(r(b, 34)?));
    let (vl, tln) = (ce(uz(vc))?, ce(uz(tc))?);
    let (vb, _, end) = pl(vl, tln)?;
    if b.len() < end {
        return Err(Se::Truncated);
    }
    if b.len() > end {
        return Err(Se::TrailingBytes);
    }
    let (vs, ts) = (
        b.get(HDR..HDR + vb).ok_or(Se::Truncated)?,
        b.get(HDR + vb..end).ok_or(Se::Truncated)?,
    );
    let vertices = vs
        .as_chunks::<8>()
        .0
        .as_chunks::<3>()
        .0
        .iter()
        .map(|[x, y, z]| {
            [
                f64::from_le_bytes(*x),
                f64::from_le_bytes(*y),
                f64::from_le_bytes(*z),
            ]
        })
        .collect();
    let mut triangles = Vec::with_capacity(tln);
    for [a, c, d] in ts.as_chunks::<4>().0.as_chunks::<3>().0 {
        let (p, q, w) = (
            u32::from_le_bytes(*a),
            u32::from_le_bytes(*c),
            u32::from_le_bytes(*d),
        );
        if p >= vc || q >= vc || w >= vc {
            return Err(Se::IndexOutOfRange);
        }
        triangles.push([p, q, w]);
    }
    Ok(GeometrySnapshot {
        kernel_version: fd,
        merkle_hash: mh,
        vertices,
        triangles,
    })
}

#[cfg(test)]
#[path = "csg_opt.test.rs"]
mod tests;
