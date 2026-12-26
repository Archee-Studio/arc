use crate::skin::Skin;
use arc_solid::V3;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{BuildHasherDefault, Hasher};

const DW: usize = 72;
const PW: usize = 64;
const LW: usize = 80;
const CAP: usize = 9_999_999;
const TOL: f64 = 1e-6;
const EPS: f64 = 1e-7;
const FX: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IgesStats {
    pub start_lines: usize,
    pub global_lines: usize,
    pub dir_lines: usize,
    pub param_lines: usize,
    pub entity_count: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrepStats {
    pub locations: usize,
    pub curve2ds: usize,
    pub curves: usize,
    pub surfaces: usize,
    pub tshapes: usize,
    pub vertices: usize,
    pub edges: usize,
    pub wires: usize,
    pub faces: usize,
    pub shells: usize,
    pub solids: usize,
    pub compounds: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FormatCheckError {
    #[error("empty")]
    Empty,
    #[error("line {line} len {len}")]
    LineLength { line: usize, len: usize },
    #[error("line {line} byte {byte:#x}")]
    NonAscii { line: usize, byte: u8 },
    #[error("line {line} tag {tag}")]
    SectionOrder { line: usize, tag: char },
    #[error("line {line} seq {got}/{expected}")]
    Sequence {
        line: usize,
        got: usize,
        expected: usize,
    },
    #[error("odd D {0}")]
    OddDirectory(usize),
    #[error("bad D{0}")]
    DirectoryPair(usize),
    #[error("P{0} ptr {1}!=D{2}")]
    BackPointer(usize, usize, usize),
    #[error("term: {detail}")]
    TerminateMismatch { detail: String },
    #[error("bad global")]
    GlobalMetadata,
    #[error("hdr: {expected}")]
    BrepHeader { expected: &'static str },
    #[error("sec: {0}")]
    BrepSection(&'static str),
    #[error("TShapes {declared}!={found}")]
    BrepTshapeCount { declared: usize, found: usize },
    #[error("ref '{token}'")]
    BrepRef { token: String },
    #[error("non-finite")]
    NonFinite,
}
use FormatCheckError as E;

type Z = usize;
type T3 = (Z, Z, Z);
#[derive(Default)]
struct Fx(u64);
impl Hasher for Fx {
    fn write(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0.rotate_left(5) ^ u64::from(x)).wrapping_mul(FX);
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(FX);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(u64::try_from(v).unwrap_or(0));
    }
    fn write_i64(&mut self, v: i64) {
        self.write_u64(v.cast_unsigned());
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
type Hm<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;
#[derive(Clone, Copy)]
struct Fr {
    o: V3,
    u: V3,
    v: V3,
    n: V3,
}
#[derive(Clone, Copy)]
struct Ed {
    l: f64,
    c: Z,
    h: Z,
    t: Z,
    a: Z,
    b: Z,
}
#[derive(Clone, Copy)]
enum Or {
    F,
    R,
}
fn fin(v: f64) -> f64 {
    if !v.is_finite() || v.to_bits() == (-0.0_f64).to_bits() {
        0.0
    } else {
        v
    }
}
fn fm(v: f64) -> (Z, u64) {
    let (b, e) = (v.to_bits(), (v.to_bits() >> 52) & 0x7ff);
    let m = (b & 0xf_ffff_ffff_ffff) | 0x10_0000_0000_0000;
    (
        Z::from(b >> 63 != 0),
        if e < 1023 {
            0
        } else if e >= 1087 {
            u64::MAX
        } else if e >= 1075 {
            m << (e - 1075)
        } else {
            m >> (1075 - e)
        },
    )
}
struct B(Vec<u8>);
impl B {
    fn n(c: Z) -> Self {
        Self(Vec::with_capacity(c))
    }
    fn s(&mut self, x: &[u8]) -> &mut Self {
        self.0.extend_from_slice(x);
        self
    }
    fn c(&mut self, x: u8) -> &mut Self {
        self.0.push(x);
        self
    }
    fn sp(&mut self, n: Z) -> &mut Self {
        self.0.resize(self.0.len() + n, b' ');
        self
    }
    fn w(&mut self, mut v: u64, wd: Z) -> &mut Self {
        let (mut b, mut p) = ([0; 20], 20);
        loop {
            p -= 1;
            if let Some(t) = b.get_mut(p) {
                *t = b'0' + u8::try_from(v % 10).unwrap_or(0);
            }
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.sp(wd.saturating_sub(20 - p))
            .s(b.get(p..).unwrap_or(b""))
    }
    fn u(&mut self, v: Z) -> &mut Self {
        self.w(u64::try_from(v).unwrap_or(0), 0)
    }
    fn d(&mut self, v: Z, wd: Z) -> &mut Self {
        self.w(u64::try_from(v).unwrap_or(0), wd)
    }
    fn f(&mut self, r: f64, dg: Z) -> &mut Self {
        let (v, av, ig) = (fin(r), fin(r).abs(), dg == 8);
        let (ep, sc, dv, mn, z) = if ig {
            (1e-12, 1e8, 100_000_000, 1, b"0.0".as_slice())
        } else {
            (1e-15, 1e12, 1_000_000_000_000, 0, b"0".as_slice())
        };
        if av < ep {
            return self.s(z);
        }
        if if ig {
            (1e-4..1e7).contains(&av)
        } else {
            av < 1e3
        } {
            let q = fm((av * sc).round_ties_even()).1;
            if q == 0 {
                return self.s(z);
            }
            if v.is_sign_negative() {
                self.c(b'-');
            }
            self.w(q / dv, 0);
            let (mut fp, mut b, mut i, mut l) = (q % dv, [b'0'; 12], dg, dg);
            if fp == 0 && mn == 0 {
                return self;
            }
            while i > 0 {
                i -= 1;
                if let Some(t) = b.get_mut(i) {
                    *t = b'0' + u8::try_from(fp % 10).unwrap_or(0);
                }
                fp /= 10;
            }
            while l > mn && b.get(l - 1) == Some(&b'0') {
                l -= 1;
            }
            return self.c(b'.').s(b.get(..l).unwrap_or(b""));
        }
        let mut s = if ig {
            format!("{v:.9E}").replacen('E', "D", 1)
        } else {
            format!("{v:.12}")
        };
        if !ig && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        self.s(if s.is_empty() || s == "-0" {
            z
        } else {
            s.as_bytes()
        })
    }
    fn fs(&mut self, vs: &[f64]) {
        self.c(b'1');
        for &x in vs {
            self.c(b' ').f(x, 12);
        }
        self.c(b'\n');
    }
}
fn dd(sk: &Skin, pts: &mut Vec<V3>) -> Vec<Z> {
    let (b, mut m) = (
        pts.len(),
        Hm::with_capacity_and_hasher(sk.points.len(), BuildHasherDefault::default()),
    );
    sk.points
        .iter()
        .map(|&r| {
            let p = V3::new(fin(r.x), fin(r.y), fin(r.z));
            *m.entry([p.x.to_bits(), p.y.to_bits(), p.z.to_bits()])
                .or_insert_with(|| {
                    let n = pts.len() - b;
                    pts.push(p);
                    n
                })
        })
        .collect()
}
fn tri(r: [Z; 3], ix: &[Z], pts: &[V3]) -> Option<([Z; 3], [V3; 3], Fr)> {
    let (&a0, &b0, &c0) = (
        ix.get(*r.first()?)?,
        ix.get(*r.get(1)?)?,
        ix.get(*r.get(2)?)?,
    );
    if a0 == b0 || b0 == c0 || c0 == a0 {
        return None;
    }
    let (&a, &b, &c) = (pts.get(a0)?, pts.get(b0)?, pts.get(c0)?);
    let (ab, cr) = (b - a, (b - a).cross(c - a));
    let (a2, al) = (cr.size(), ab.size());
    if !a2.is_finite() || !al.is_finite() || a2 < 1e-12 || al < EPS {
        return None;
    }
    let (u, n) = (ab * (1.0 / al), cr * (1.0 / a2));
    Some((
        [a0, b0, c0],
        [a, b, c],
        Fr {
            o: a,
            u,
            v: n.cross(u),
            n,
        },
    ))
}
struct Ib {
    d: B,
    p: B,
    ln: B,
    tk: B,
    n: Z,
    pq: Z,
    ps: Z,
    k: Z,
}
impl Ib {
    fn fl(&mut self) {
        self.pq += 1;
        let n = self.ln.0.len();
        self.p
            .s(&self.ln.0)
            .sp(PW.saturating_sub(n))
            .d((self.n * 2 + 1).min(99_999_999), 8)
            .c(b'P')
            .d(self.pq.min(CAP), 7)
            .c(b'\n');
        self.ln.0.clear();
    }
    fn bg(&mut self, k: Z, h: &[u8]) {
        self.ps = self.pq + 1;
        self.k = k;
        self.ln.0.clear();
        self.ln.s(h);
    }
    fn fs(&mut self, xs: &[f64], e: u8) {
        for (i, &x) in xs.iter().enumerate() {
            self.tk.0.clear();
            self.tk.f(x, 8);
            if !self.ln.0.is_empty() && self.ln.0.len() + self.tk.0.len() + 1 > PW {
                self.fl();
            }
            self.ln
                .s(&self.tk.0)
                .c(if i + 1 == xs.len() { e } else { b',' });
        }
    }
    fn en(&mut self, f: Z, l: Z, x: Z, lb: &[u8], s: Z) -> Z {
        if !self.ln.0.is_empty() {
            self.fl();
        }
        let (de, pc, z2) = (self.n * 2 + 1, self.pq + 1 - self.ps, b"       0       0");
        self.n += 1;
        self.d
            .d(self.k, 8)
            .d(self.ps.min(CAP), 8)
            .s(z2)
            .d(l.min(CAP), 8)
            .s(z2.get(..8).unwrap_or(z2))
            .d(x.min(CAP), 8)
            .s(b"       000000000D")
            .d(de.min(CAP), 7)
            .c(b'\n');
        self.d
            .d(self.k, 8)
            .s(z2)
            .d(pc.min(CAP), 8)
            .d(f, 8)
            .sp(16)
            .s(lb)
            .sp(8_usize.saturating_sub(lb.len()))
            .d(s.min(CAP), 8)
            .c(b'D')
            .d((de + 1).min(CAP), 7)
            .c(b'\n');
        de
    }
}
fn emit(w: &mut Ib, sk: &Skin, lv: Z, pl: &mut Hm<[i64; 4], (Fr, Z)>, cnt: &mut [Z; 4]) {
    let mut pts = Vec::new();
    let ix = dd(sk, &mut pts);
    let (mut es, mut ed, mut fa) = (Hm::default(), Vec::new(), Vec::new());
    let mut bp = |i: Z| {
        cnt.get_mut(i).map_or(1, |x| {
            *x += 1;
            *x
        })
    };
    for &r in &sk.faces {
        let Some(([a, b, c], [pa, _, _], fr)) = tri(r, &ix, &pts) else {
            continue;
        };
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let e = (u.min(v), u.max(v));
            es.entry(e).or_insert_with(|| ed.push(e));
        }
        if fr.n.x.abs() < 1e-9 && fr.n.y.abs() < 1e-9 && (fr.n.z - 1.0).abs() < 1e-9 {
            fa.push((
                [a, b, c],
                0,
                Fr {
                    o: V3::default(),
                    u: V3::X,
                    v: V3::Y,
                    n: V3::Z,
                },
                pa.z,
            ));
            continue;
        }
        let k = [fr.n.x, fr.n.y, fr.n.z, fr.n.dot(pa)].map(|v| {
            let (n, m) = fm((fin(v) * 1e6).round());
            let q = i64::try_from(m).unwrap_or(i64::MAX);
            if n == 1 { q.saturating_neg() } else { q }
        });
        let (pf, de) = match pl.get(&k).copied() {
            Some(r) if (pa - r.0.o).dot(r.0.n).abs() < EPS => r,
            _ => {
                w.bg(124, b"124,");
                w.fs(
                    &[
                        fr.u.x, fr.v.x, fr.n.x, fr.o.x, fr.u.y, fr.v.y, fr.n.y, fr.o.y, fr.u.z,
                        fr.v.z, fr.n.z, fr.o.z,
                    ],
                    b';',
                );
                let r = (fr, w.en(0, lv, 0, b"XFRM", bp(0)));
                pl.entry(k).or_insert(r);
                r
            }
        };
        let d = (pa - pf.o).dot(pf.n);
        fa.push(([a, b, c], de, pf, if d.abs() < EPS { 0.0 } else { d }));
    }
    for &p in &pts {
        w.bg(116, b"116,");
        w.fs(&[p.x, p.y, p.z], b',');
        if !w.ln.0.is_empty() && w.ln.0.len() + 2 > PW {
            w.fl();
        }
        w.ln.s(b"0;");
        w.en(0, lv, 0, b"PT", bp(1));
    }
    for &(u, v) in &ed {
        if let (Some(&a), Some(&b)) = (pts.get(u), pts.get(v)) {
            w.bg(110, b"110,");
            w.fs(&[a.x, a.y, a.z, b.x, b.y, b.z], b';');
            w.en(0, lv, 0, b"LN", bp(2));
        }
    }
    for (t, xf, f, zt) in fa {
        let (Some(&a), Some(&b), Some(&c)) = (
            pts.get(*t.first().unwrap_or(&0)),
            pts.get(*t.get(1).unwrap_or(&0)),
            pts.get(*t.get(2).unwrap_or(&0)),
        ) else {
            continue;
        };
        let (da, db, dc) = (a - f.o, b - f.o, c - f.o);
        w.bg(106, b"106,1,4,");
        w.fs(
            &[
                zt,
                da.dot(f.u),
                da.dot(f.v),
                db.dot(f.u),
                db.dot(f.v),
                dc.dot(f.u),
                dc.dot(f.v),
                da.dot(f.u),
                da.dot(f.v),
            ],
            b';',
        );
        w.en(63, lv, xf, b"FACE", bp(3));
    }
}
#[must_use]
pub fn iges(name: &str, parts: &[(String, Skin)]) -> String {
    let s: String = name
        .chars()
        .take(48)
        .map(|c| {
            if (' '..='~').contains(&c) && c != ',' && c != ';' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cl = if s.trim().is_empty() {
        "arc_model"
    } else {
        s.trim()
    };
    let fe: Z = parts.iter().map(|(_, k)| k.faces.len()).sum();
    let hi = parts
        .iter()
        .flat_map(|(_, k)| &k.points)
        .fold(1.0_f64, |m, &p| {
            m.max(fin(p.x).abs())
                .max(fin(p.y).abs())
                .max(fin(p.z).abs())
        });
    let (mut o, mut hb, mut gs, mut g) = (
        String::with_capacity(320 + fe * 840),
        B::n(32),
        0,
        String::new(),
    );
    hb.f(hi, 8);
    let m = format!("Arc IGES 5.3 export: {cl} ({} parts)", parts.len());
    writeln!(
        o,
        "{:<DW$}S{:>7}",
        m.get(..m.len().min(DW)).unwrap_or("IGES 5.3"),
        1
    )
    .unwrap_or(());
    let (p0, f0, ts) = (
        format!("{}H{cl}", cl.len()),
        format!("{}H{cl}.igs", cl.len() + 4),
        "15H20260101.000000",
    );
    let tks = [
        "1H,",
        "1H;",
        &p0,
        &f0,
        "3HArc",
        "10Harc-mesh 1",
        "32",
        "38",
        "6",
        "308",
        "15",
        &p0,
        "1.0",
        "2",
        "2HMM",
        "1",
        "0.01",
        ts,
        "1.0D-6",
        std::str::from_utf8(&hb.0).unwrap_or("1.0"),
        "3HArc",
        "13HArchee Studio",
        "11",
        "0",
        ts,
    ];
    for (i, tk) in tks.iter().enumerate() {
        if !g.is_empty() && g.len() + tk.len() + 1 > DW {
            gs += 1;
            writeln!(o, "{g:<DW$}G{:>7}", gs.min(CAP)).unwrap_or(());
            g.clear();
        }
        g.push_str(tk);
        g.push(if i + 1 == tks.len() { ';' } else { ',' });
    }
    if !g.is_empty() {
        gs += 1;
        writeln!(o, "{g:<DW$}G{:>7}", gs.min(CAP)).unwrap_or(());
    }
    let (mut w, mut pl, mut cnt) = (
        Ib {
            d: B::n(fe * 500 + 512),
            p: B::n(fe * 330 + 1024),
            ln: B::n(PW),
            tk: B::n(48),
            n: 0,
            pq: 0,
            ps: 1,
            k: 0,
        },
        Hm::default(),
        [0; 4],
    );
    for (i, (_, sk)) in parts.iter().enumerate() {
        emit(&mut w, sk, i + 1, &mut pl, &mut cnt);
    }
    o.push_str(std::str::from_utf8(&w.d.0).unwrap_or(""));
    o.push_str(std::str::from_utf8(&w.p.0).unwrap_or(""));
    writeln!(
        o,
        "S{:>7}G{:>7}D{:>7}P{:>7}{:40}T{:>7}",
        1,
        gs.min(CAP),
        (w.n * 2).min(CAP),
        w.pq.min(CAP),
        "",
        1
    )
    .unwrap_or(());
    o
}
#[must_use]
pub fn occt_brep(parts: &[(String, Skin)]) -> String {
    let fe: Z = parts.iter().map(|(_, s)| s.faces.len()).sum();
    let (mut pts, mut crv, mut c2d, mut srf, mut edg, mut pcs, mut fas, mut rng) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::<Ed>::new(),
        Vec::<(Z, Z)>::new(),
        Vec::new(),
        Vec::new(),
    );
    for (_, sk) in parts {
        let (b, f0, ix) = (pts.len(), fas.len(), dd(sk, &mut pts));
        let mut em =
            Hm::with_capacity_and_hasher(sk.faces.len() * 2, BuildHasherDefault::default());
        for &r in &sk.faces {
            let Some(([la, lb, lc], [a, b0, c], fr)) = tri(r, &ix, pts.get(b..).unwrap_or(&[]))
            else {
                continue;
            };
            srf.push(fr);
            let (ai, bi, ci, si, mut wr) = (b + la, b + lb, b + lc, srf.len(), [(0, Or::F); 3]);
            for (slot, (u, v, p0, p1)) in
                wr.iter_mut()
                    .zip([(ai, bi, a, b0), (bi, ci, b0, c), (ci, ai, c, a)])
            {
                let (lo, hi, ori, q0, q1) = if u < v {
                    (u, v, Or::F, p0, p1)
                } else {
                    (v, u, Or::R, p1, p0)
                };
                let ei = *em.entry((lo, hi)).or_insert_with(|| {
                    let d = q1 - q0;
                    let l = d.size().max(TOL);
                    crv.push((q0, d * (1.0 / l)));
                    edg.push(Ed {
                        l,
                        c: crv.len(),
                        h: 0,
                        t: 0,
                        a: lo,
                        b: hi,
                    });
                    edg.len() - 1
                });
                let (d0, d1) = (q0 - fr.o, q1 - fr.o);
                let (u0, v0) = (d0.dot(fr.u), d0.dot(fr.v));
                let (du, dv) = (d1.dot(fr.u) - u0, d1.dot(fr.v) - v0);
                let l2 = du.hypot(dv).max(TOL);
                c2d.push((u0, v0, du / l2, dv / l2));
                let cid = c2d.len();
                pcs.push((si, 0));
                if let Some(e) = edg.get_mut(ei) {
                    if e.h == 0 {
                        e.h = cid;
                    } else if let Some(tl) = pcs.get_mut(e.t - 1) {
                        tl.1 = cid;
                    }
                    e.t = cid;
                }
                *slot = (ei, ori);
            }
            fas.push((si, wr));
        }
        if fas.len() > f0 {
            rng.push((f0, fas.len()));
        }
    }
    let (nv, ne, nf, np) = (pts.len(), edg.len(), fas.len(), rng.len());
    let tot = nv + ne + nf * 2 + np * 2 + 1;
    let id = |p: Z| tot.saturating_sub(p);
    let (mut o, mut tol, mut lb) = (B::n(128 + fe * 580), B::n(16), B::n(24));
    tol.f(TOL, 12);
    const Z0: &[u8] = b"\n0101000\n+";
    const Z1: &[u8] = b"0101100\n";
    o.s(b"DBRep_DrawableShape\n\nCASCADE Topology V1, (c) Matra-Datavision\nLocations 1\n1\n1 0 0 0\n0 1 0 0\n0 0 1 0\nCurve2ds ").u(c2d.len()).c(b'\n');
    for &(u, v, du, dv) in &c2d {
        o.fs(&[u, v, du, dv]);
    }
    o.s(b"Curves ").u(crv.len()).c(b'\n');
    for &(p, d) in &crv {
        o.fs(&[p.x, p.y, p.z, d.x, d.y, d.z]);
    }
    o.s(b"Polygon3D 0\nSurfaces ").u(srf.len()).c(b'\n');
    for f in &srf {
        o.fs(&[
            f.o.x, f.o.y, f.o.z, f.n.x, f.n.y, f.n.z, f.u.x, f.u.y, f.u.z, f.v.x, f.v.y, f.v.z,
        ]);
    }
    o.s(b"PolygonOnTriangulations 0\nTriangulations 0\nTShapes ")
        .u(tot)
        .c(b'\n');
    for p in &pts {
        o.s(b"Ve\n")
            .s(&tol.0)
            .c(b'\n')
            .f(p.x, 12)
            .c(b' ')
            .f(p.y, 12)
            .c(b' ')
            .f(p.z, 12)
            .s(b"\n0 0\n0101000\n*\n");
    }
    for e in &edg {
        lb.0.clear();
        lb.f(e.l, 12);
        o.s(b"Ed\n ")
            .s(&tol.0)
            .s(b" 1 1 0\n1 ")
            .u(e.c)
            .s(b" 0 0 ")
            .s(&lb.0)
            .c(b'\n');
        let mut c = e.h;
        while c != 0 {
            let Some(&(s, nx)) = pcs.get(c - 1) else {
                break;
            };
            o.s(b"2 ").u(c).c(b' ').u(s).s(b" 0 0 ").s(&lb.0).c(b'\n');
            c = nx;
        }
        o.s(b"0")
            .s(Z0)
            .u(id(e.a))
            .s(b" 0 -")
            .u(id(e.b))
            .s(b" 0 *\n");
    }
    for (_, w) in &fas {
        o.s(b"Wi\n").s(Z1);
        for &(ei, ori) in w {
            o.c(if matches!(ori, Or::F) { b'+' } else { b'-' })
                .u(id(nv + ei))
                .s(b" 0 ");
        }
        o.s(b"*\n");
    }
    for (i, &(si, _)) in fas.iter().enumerate() {
        o.s(b"Fa\n0  ")
            .s(&tol.0)
            .c(b' ')
            .u(si)
            .s(b" 0")
            .s(Z0)
            .u(id(nv + ne + i))
            .s(b" 0 *\n");
    }
    for &(s, e) in &rng {
        o.s(b"Sh\n").s(Z1);
        for i in s..e {
            o.c(b'+').u(id(nv + ne + nf + i)).s(b" 0 ");
        }
        o.s(b"*\n");
    }
    for i in 0..np {
        o.s(b"So").s(Z0).u(id(nv + ne + nf * 2 + i)).s(b" 0 *\n");
    }
    o.s(b"Co").s(Z0);
    for i in 0..np {
        if i > 0 {
            o.c(b'+');
        }
        o.u(id(nv + ne + nf * 2 + np + i)).s(b" 0 ");
    }
    o.s(b"*\n+1 0\n");
    String::from_utf8(o.0).unwrap_or_default()
}
fn pu(b: &[u8]) -> Option<Z> {
    let s = b.trim_ascii();
    (!s.is_empty())
        .then_some(s)?
        .iter()
        .try_fold(0_usize, |v, &c| {
            c.is_ascii_digit()
                .then(|| v.checked_mul(10)?.checked_add(Z::from(c - b'0')))
                .flatten()
        })
}
fn cu(l: &[u8], a: Z, b: Z) -> Option<Z> {
    pu(l.get(a..b)?)
}
pub fn verify_iges_80col(text: &str) -> Result<IgesStats, E> {
    if text.is_empty() {
        return Err(E::Empty);
    }
    let (bs, mut cnt, mut mr, mut gt, mut tl) =
        (text.as_bytes(), [0; 5], 0_u8, Vec::new(), [0; 32]);
    let (mut dr, mut dp, mut bp, mut pc, mut ri, mut ln) =
        (Vec::new(), None::<T3>, None::<T3>, 0, 0, 0);
    let mut chk = |l: &[u8]| -> Result<(), E> {
        ln += 1;
        if l.len() != LW {
            return Err(E::LineLength {
                line: ln,
                len: l.len(),
            });
        }
        if let Some(&byte) = l.iter().find(|&&b| !(0x20..=0x7E).contains(&b)) {
            return Err(E::NonAscii { line: ln, byte });
        }
        let tg = l.get(DW).copied().unwrap_or(b'?');
        let rk = match tg {
            b'S' => 0_u8,
            b'G' => 1,
            b'D' => 2,
            b'P' => 3,
            b'T' => 4,
            _ => {
                return Err(E::SectionOrder {
                    line: ln,
                    tag: char::from(tg),
                });
            }
        };
        if rk < mr {
            return Err(E::SectionOrder {
                line: ln,
                tag: char::from(tg),
            });
        }
        mr = rk;
        let exp = cnt.get(Z::from(rk)).copied().unwrap_or(0) + 1;
        let got = cu(l, 73, LW).ok_or(E::Sequence {
            line: ln,
            got: 0,
            expected: exp,
        })?;
        if got != exp {
            return Err(E::Sequence {
                line: ln,
                got,
                expected: exp,
            });
        }
        if let Some(c) = cnt.get_mut(Z::from(rk)) {
            *c = exp;
        }
        match tg {
            b'G' => {
                if let Some(s) = l.get(..DW) {
                    gt.extend_from_slice(s);
                }
            }
            b'D' => {
                let t = cu(l, 0, 8);
                if let Some((t1, ds, ps)) = dp.take() {
                    let pl = cu(l, 24, 32).unwrap_or(0);
                    if t1 == 0 || t != Some(t1) || pl == 0 || ps != pc + 1 {
                        return Err(E::DirectoryPair(ds));
                    }
                    pc += pl;
                    dr.push((pc, ds));
                } else {
                    dp = Some((t.unwrap_or(0), got, cu(l, 8, 16).unwrap_or(0)));
                }
            }
            b'P' => {
                let p = cu(l, PW, DW).unwrap_or(0);
                while let Some(&(e, _)) = dr.get(ri) {
                    if exp > e {
                        ri += 1;
                    } else {
                        break;
                    }
                }
                let w = dr.get(ri).map_or(0, |&(_, ds)| ds);
                if p != w && bp.is_none() {
                    bp = Some((exp, p, w));
                }
            }
            b'T' => {
                if let Some(d) = l.get(..32) {
                    tl.copy_from_slice(d);
                }
            }
            _ => {}
        }
        Ok(())
    };
    let (ch, rem) = bs.as_chunks::<81>();
    if rem.is_empty() && ch.iter().all(|c| c.get(80) == Some(&b'\n')) {
        for c in ch {
            chk(c.get(..LW).unwrap_or(b""))?;
        }
    } else {
        for r in bs.strip_suffix(b"\n").unwrap_or(bs).split(|&b| b == b'\n') {
            chk(r.strip_suffix(b"\r").unwrap_or(r))?;
        }
    }
    let [sc, gc, dc, pn, tc] = cnt;
    if sc == 0 || gc == 0 || tc != 1 {
        return Err(E::TerminateMismatch {
            detail: format!("S={sc} G={gc} T={tc}"),
        });
    }
    let g = gt.trim_ascii_end();
    if g.last() != Some(&b';') || !g.windows(4).any(|w| w == b"2HMM" || w == b"2HIN") {
        return Err(E::GlobalMetadata);
    }
    if !dc.is_multiple_of(2) {
        return Err(E::OddDirectory(dc));
    }
    if let Some((p, ptr, d)) = bp {
        return Err(E::BackPointer(p, ptr, d));
    }
    if pc != pn {
        return Err(E::TerminateMismatch {
            detail: format!("P {pc}!={pn}"),
        });
    }
    let got = (
        cu(&tl, 1, 8),
        cu(&tl, 9, 16),
        cu(&tl, 17, 24),
        cu(&tl, 25, 32),
    );
    if got != (Some(sc), Some(gc), Some(dc), Some(pn)) {
        return Err(E::TerminateMismatch {
            detail: format!("{got:?}"),
        });
    }
    Ok(IgesStats {
        start_lines: sc,
        global_lines: gc,
        dir_lines: dc,
        param_lines: pn,
        entity_count: dc / 2,
    })
}
pub fn verify_occt_brep(text: &str) -> Result<BrepStats, E> {
    if text.is_empty() {
        return Err(E::Empty);
    }
    let (bs, mut sec, mut hdr2, mut in_ts, mut k, mut ln, mut last) = (
        text.as_bytes(),
        [None; 8],
        false,
        false,
        [0; 8],
        0,
        b"".as_slice(),
    );
    let secs = [
        "Locations",
        "Curve2ds",
        "Curves",
        "Polygon3D",
        "Surfaces",
        "PolygonOnTriangulations",
        "Triangulations",
        "TShapes",
    ];
    for raw in bs.strip_suffix(b"\n").unwrap_or(bs).split(|&b| b == b'\n') {
        let l = raw.strip_suffix(b"\r").unwrap_or(raw);
        if l.iter().any(|&b| b == b'N' || b == b'i')
            && l.windows(3).any(|w| w == b"NaN" || w == b"inf")
        {
            return Err(E::NonFinite);
        }
        if ln == 0 && l != b"DBRep_DrawableShape" {
            return Err(E::BrepHeader {
                expected: "DBRep_DrawableShape",
            });
        }
        if ln < 5 && l.starts_with(b"CASCADE Topology V") {
            hdr2 = true;
        }
        last = l;
        if !in_ts {
            for (sl, &n) in sec.iter_mut().zip(&secs) {
                if sl.is_none()
                    && let Some(v) = l
                        .strip_prefix(n.as_bytes())
                        .and_then(|r| r.strip_prefix(b" "))
                        .and_then(pu)
                {
                    *sl = Some(v);
                    if n == "TShapes" {
                        in_ts = true;
                    }
                    break;
                }
            }
        } else if l.len() == 2 {
            if let Some(i) = [b"Ve", b"Ed", b"Wi", b"Fa", b"Sh", b"So", b"Co", b"CS"]
                .iter()
                .position(|t| *t == l)
                && let Some(c) = k.get_mut(i)
            {
                *c += 1;
            }
        } else if let Some(body) = l.strip_suffix(b"*") {
            let (ts, locs) = (
                sec.get(7).copied().flatten().unwrap_or(0),
                sec.first().copied().flatten().unwrap_or(0),
            );
            let mut it = body.split(|&b| b <= b' ').filter(|t| !t.is_empty());
            while let (Some(a), Some(b)) = (it.next(), it.next()) {
                let mut t = a;
                while let Some((&c, r)) = t.split_first() {
                    if matches!(c, b'+' | b'-' | b'i' | b'e') {
                        t = r;
                    } else {
                        break;
                    }
                }
                let id = pu(t).unwrap_or(0);
                if id == 0 || id > ts || pu(b).unwrap_or(Z::MAX) > locs {
                    return Err(E::BrepRef {
                        token: format!(
                            "{} {}",
                            String::from_utf8_lossy(a),
                            String::from_utf8_lossy(b)
                        ),
                    });
                }
            }
        }
        ln += 1;
    }
    if !hdr2 {
        return Err(E::BrepHeader {
            expected: "CASCADE Topology V1",
        });
    }
    let mut v = [0; 8];
    for ((x, s), &n) in v.iter_mut().zip(sec).zip(&secs) {
        *x = s.ok_or(E::BrepSection(n))?;
    }
    let [locations, curve2ds, curves, _, surfaces, _, _, tshapes] = v;
    let found: Z = k.iter().sum();
    if found != tshapes {
        return Err(E::BrepTshapeCount {
            declared: tshapes,
            found,
        });
    }
    if last != b"+1 0" {
        return Err(E::BrepRef {
            token: String::from_utf8_lossy(last).into_owned(),
        });
    }
    let [vertices, edges, wires, faces, shells, solids, compounds, _] = k;
    Ok(BrepStats {
        locations,
        curve2ds,
        curves,
        surfaces,
        tshapes,
        vertices,
        edges,
        wires,
        faces,
        shells,
        solids,
        compounds,
    })
}

#[cfg(test)]
#[path = "iges.test.rs"]
mod tests;
