use std::collections::BTreeSet;
use std::fmt::Write as _;

use arc_solid::V3;

use crate::skin::Skin;
use WavefrontIssue as I;

const NS: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const UNITS: [&[u8]; 6] = [
    b"micron",
    b"millimeter",
    b"centimeter",
    b"inch",
    b"foot",
    b"meter",
];
const PAL: [[f64; 3]; 6] = [
    [0.72, 0.74, 0.77],
    [0.58, 0.68, 0.8],
    [0.78, 0.66, 0.56],
    [0.58, 0.75, 0.64],
    [0.76, 0.6, 0.66],
    [0.78, 0.75, 0.56],
];
const EMPTY: u32 = u32::MAX;
const FX: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WavefrontIssue {
    EmptyInput,
    InvalidSyntax,
    NonFiniteNumber,
    InvalidIndex,
    ZeroGeometry,
    MissingHeader,
    InvalidNamespace,
    InvalidUnit,
    UnbalancedTag,
    DuplicateObjectId,
    DanglingObjectRef,
    DegenerateFace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WavefrontProof {
    pub passed: bool,
    pub vertex_count: usize,
    pub normal_count: usize,
    pub face_count: usize,
    pub object_count: usize,
    pub issues: Vec<WavefrontIssue>,
}

const fn lb(v: u64) -> u8 {
    let [b, ..] = v.to_le_bytes();
    b
}
const fn ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}
fn w(o: &mut Vec<u8>, s: &[u8]) {
    o.extend_from_slice(s);
}
fn tl(b: &[u8], i: usize) -> &[u8] {
    b.get(i..).unwrap_or(b"")
}
fn hd(b: &[u8], i: usize) -> &[u8] {
    b.get(..i).unwrap_or(b"")
}
fn pos(b: &[u8], c: u8) -> Option<usize> {
    b.iter().position(|&x| x == c)
}
fn tstr(o: Vec<u8>) -> String {
    String::from_utf8(o).unwrap_or_default()
}
fn ws_idx(b: &[u8]) -> usize {
    b.iter().position(|&c| ws(c)).unwrap_or(b.len())
}
fn nws_idx(b: &[u8]) -> usize {
    b.iter().position(|&c| !ws(c)).unwrap_or(b.len())
}
fn skw(b: &[u8]) -> &[u8] {
    tl(b, nws_idx(b))
}
fn tr(b: &[u8]) -> &[u8] {
    let s = nws_idx(b);
    b.get(s..b.iter().rposition(|&c| !ws(c)).map_or(s, |p| p + 1))
        .unwrap_or(b"")
}
fn pi(iss: &mut Vec<I>, i: I) {
    if !iss.contains(&i) {
        iss.push(i);
    }
}
fn fin(v: f64) -> f64 {
    if !v.is_finite() || v.to_bits() == (-0.0_f64).to_bits() {
        0.0
    } else {
        v
    }
}
fn dn(v: usize, n: usize, f: usize, o: usize, issues: Vec<I>) -> WavefrontProof {
    WavefrontProof {
        passed: issues.is_empty(),
        vertex_count: v,
        normal_count: n,
        face_count: f,
        object_count: o,
        issues,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "normal keys quantize to f32"
)]
const fn q32(v: f64) -> f32 {
    v as f32
}

fn nbits(v: V3) -> [u32; 3] {
    [v.x, v.y, v.z].map(|c| {
        let q = q32(fin(c));
        if q.is_finite() && q.to_bits() != (-0.0_f32).to_bits() {
            q.to_bits()
        } else {
            0
        }
    })
}
fn hn([x, y, z]: [u32; 3]) -> usize {
    let h = (u64::from(x) | (u64::from(y) << 32)).wrapping_mul(FX);
    usize::try_from((h.rotate_left(5) ^ u64::from(z)).wrapping_mul(FX) & 0xffff_ffff).unwrap_or(0)
}

fn nins(sl: &mut Vec<u32>, ky: &mut Vec<[u32; 3]>, k: [u32; 3]) -> Result<u32, u32> {
    if (ky.len() + 1) * 2 > sl.len() {
        let c = (sl.len() * 2).max(64);
        let mut nx = vec![EMPTY; c];
        for (i, &ek) in ky.iter().enumerate() {
            if let Ok(id) = u32::try_from(i) {
                let mut p = hn(ek) & (c - 1);
                while let Some(s) = nx.get_mut(p) {
                    if *s == EMPTY {
                        *s = id;
                        break;
                    }
                    p = (p + 1) & (c - 1);
                }
            }
        }
        *sl = nx;
    }
    let (m, mut p) = (sl.len() - 1, hn(k) & (sl.len() - 1));
    loop {
        let cur = sl.get(p).copied().unwrap_or(EMPTY);
        if cur == EMPTY {
            let id = u32::try_from(ky.len()).unwrap_or(EMPTY - 1);
            if let Some(s) = sl.get_mut(p) {
                *s = id;
            }
            ky.push(k);
            return Err(id);
        }
        if usize::try_from(cur).ok().and_then(|i| ky.get(i)) == Some(&k) {
            return Ok(cur);
        }
        p = (p + 1) & m;
    }
}

fn pu64(o: &mut Vec<u8>, mut v: u64) {
    if v < 10 {
        o.push(48 + lb(v));
        return;
    }
    let (mut b, mut p) = ([0; 20], 20);
    for s in b.iter_mut().rev() {
        *s = 48 + lb(v % 10);
        p -= 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    w(o, tl(&b, p));
}
fn pu(o: &mut Vec<u8>, v: usize) {
    pu64(o, u64::try_from(v).unwrap_or(0));
}

fn pcoord(o: &mut Vec<u8>, sc: &mut String, val: f64) {
    let v = fin(val);
    let av = v.abs();
    if av <= 1e7 {
        let (s, r) = (av * 1e6, (av * 1e6).round_ties_even());
        let (bits, exp) = (r.to_bits(), (r.to_bits() >> 52) & 0x7ff);
        if (s - r).abs() < 0.495 && exp < 1076 {
            let iv = if exp < 1023 {
                0
            } else {
                ((bits & 0xf_ffff_ffff_ffff) | 0x10_0000_0000_0000) >> (1075 - exp)
            };
            if iv == 0 {
                o.push(b'0');
                return;
            }
            if v.is_sign_negative() {
                o.push(b'-');
            }
            pu64(o, iv / 1_000_000);
            let mut rem = iv % 1_000_000;
            if rem != 0 {
                let (mut b, mut e, mut t) = ([b'.', 48, 48, 48, 48, 48, 48], 7, true);
                for x in b.iter_mut().skip(1).rev() {
                    let d = lb(rem % 10);
                    rem /= 10;
                    if t && d == 0 {
                        e -= 1;
                    } else {
                        t = false;
                    }
                    *x = 48 + d;
                }
                w(o, hd(&b, e));
            }
            return;
        }
    }
    sc.clear();
    let _e = write!(sc, "{v:.6}");
    let s = if sc.contains('.') {
        sc.trim_end_matches('0').trim_end_matches('.')
    } else {
        sc.as_str()
    };
    w(
        o,
        if s == "-0" || s.is_empty() {
            b"0"
        } else {
            s.as_bytes()
        },
    );
}

fn pv(o: &mut Vec<u8>, sc: &mut String, tg: &[u8], v: V3) {
    w(o, tg);
    for c in [v.x, v.y, v.z] {
        o.push(32);
        pcoord(o, sc, c);
    }
    o.push(10);
}

fn utoks(parts: &[(String, Skin)]) -> Vec<String> {
    let (mut sn, mut out, mut base) = (
        BTreeSet::new(),
        Vec::with_capacity(parts.len()),
        String::new(),
    );
    for (i, (nm, _)) in parts.iter().enumerate() {
        base.clear();
        for ch in nm.chars() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                base.push(ch);
            } else if !ch.is_control() {
                base.push('_');
            }
        }
        let st = base.trim_matches('_');
        let mut c = String::new();
        if st.is_empty() {
            let _e = write!(c, "part_{}", i + 1);
        } else {
            c.push_str(st);
        }
        if parts.len() > 1 {
            let (rt, mut n) = (c.clone(), 2);
            while sn.contains(&c) {
                c.clear();
                let _e = write!(c, "{rt}_{n}");
                n += 1;
            }
            sn.insert(c.clone());
        }
        out.push(c);
    }
    out
}

fn xesc(o: &mut Vec<u8>, txt: &str) {
    let (bs, mut s) = (txt.as_bytes(), 0);
    for (i, &b) in bs.iter().enumerate() {
        let r: Option<&[u8]> = match b {
            b'&' => Some(b"&amp;"),
            b'<' => Some(b"&lt;"),
            b'>' => Some(b"&gt;"),
            b'"' => Some(b"&quot;"),
            b'\'' => Some(b"&apos;"),
            0..=8 | 11..=12 | 14..=31 | 127 => Some(b""),
            _ => None,
        };
        if let Some(p) = r {
            if let Some(c) = bs.get(s..i) {
                w(o, c);
            }
            w(o, p);
            s = i + 1;
        }
    }
    w(o, tl(bs, s));
}

fn vf([a, b, c]: [usize; 3], l: usize) -> Option<[usize; 3]> {
    (a != b && b != c && c != a && a < l && b < l && c < l).then_some([a, b, c])
}

#[must_use]
pub fn obj(parts: &[(String, Skin)]) -> String {
    let (tv, tf): (usize, usize) = (
        parts.iter().map(|(_, s)| s.points.len()).sum(),
        parts.iter().map(|(_, s)| s.faces.len()).sum(),
    );
    let (mut o, mut sc) = (
        Vec::with_capacity(tv * 36 + tf * 52 + 256),
        String::with_capacity(32),
    );
    if !parts.is_empty() {
        w(&mut o, b"mtllib arc.mtl\n");
    }
    let (mut sl, mut ky) = (
        vec![EMPTY; tf.clamp(64, 4096).next_power_of_two()],
        Vec::with_capacity(tf.min(2048)),
    );
    let (mut fm, mut vo) = (
        Vec::with_capacity(parts.iter().map(|(_, s)| s.faces.len()).max().unwrap_or(0)),
        0,
    );
    for ((_, sk), tk) in parts.iter().zip(utoks(parts)) {
        for h in [b"o ".as_slice(), b"\ng ", b"\nusemtl "] {
            w(&mut o, h);
            w(&mut o, tk.as_bytes());
        }
        o.push(b'\n');
        for &p in &sk.points {
            pv(&mut o, &mut sc, b"v", p);
        }
        fm.clear();
        let l = sk.points.len();
        for &raw in &sk.faces {
            let Some([a, b, c]) = vf(raw, l) else {
                fm.push(EMPTY);
                continue;
            };
            let (Some(&pa), Some(&pb), Some(&pc)) =
                (sk.points.get(a), sk.points.get(b), sk.points.get(c))
            else {
                fm.push(EMPTY);
                continue;
            };
            let cr = (pb - pa).cross(pc - pa);
            let m = cr.size();
            let n = if m > 1e-18 { cr * (1.0 / m) } else { V3::Z };
            fm.push(
                match nins(&mut sl, &mut ky, nbits(n)) {
                    Ok(i) => i,
                    Err(i) => {
                        pv(&mut o, &mut sc, b"vn", n);
                        i
                    }
                } + 1,
            );
        }
        for (&[a, b, c], &vn) in sk.faces.iter().zip(&fm) {
            if vn != EMPTY {
                let n = u64::from(vn);
                w(&mut o, b"f ");
                pu(&mut o, vo + a + 1);
                w(&mut o, b"//");
                pu64(&mut o, n);
                w(&mut o, b" ");
                pu(&mut o, vo + b + 1);
                w(&mut o, b"//");
                pu64(&mut o, n);
                w(&mut o, b" ");
                pu(&mut o, vo + c + 1);
                w(&mut o, b"//");
                pu64(&mut o, n);
                o.push(10);
            }
        }
        vo += l;
    }
    tstr(o)
}

#[must_use]
pub fn mtl(parts: &[(String, Skin)]) -> String {
    let tks = utoks(parts);
    let (mut o, mut sc) = (
        Vec::with_capacity(tks.len() * 160),
        String::with_capacity(32),
    );
    for (i, tk) in tks.iter().enumerate() {
        w(&mut o, b"newmtl ");
        w(&mut o, tk.as_bytes());
        w(&mut o, b"\nKa 0.1 0.1 0.1\nKd");
        for c in PAL
            .get(i % PAL.len())
            .copied()
            .unwrap_or([0.72, 0.74, 0.77])
        {
            o.push(b' ');
            pcoord(&mut o, &mut sc, c);
        }
        w(
            &mut o,
            b"\nKs 0.35 0.35 0.35\nNs 48\nd 1\nillum 2\nPr 0.5\nPm 0.3\n",
        );
    }
    tstr(o)
}

#[must_use]
pub const fn threemf_content_types_xml() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n  <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n</Types>\n"
}

#[must_use]
pub const fn threemf_rels_xml() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n  <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\n</Relationships>\n"
}

#[must_use]
pub fn threemf_model_xml(parts: &[(String, Skin)]) -> String {
    let (tv, tf): (usize, usize) = (
        parts.iter().map(|(_, s)| s.points.len()).sum(),
        parts.iter().map(|(_, s)| s.faces.len()).sum(),
    );
    let (mut o, mut sc, mut ids) = (
        Vec::with_capacity(tv * 76 + tf * 60 + 512),
        String::with_capacity(32),
        Vec::with_capacity(parts.len()),
    );
    w(&mut o, b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"");
    w(&mut o, NS.as_bytes());
    w(
        &mut o,
        concat!(
            "\">\n  <metadata name=\"Application\">arc ",
            env!("CARGO_PKG_VERSION"),
            "</metadata>\n  <metadata name=\"Title\">arc export</metadata>\n  <resources>\n"
        )
        .as_bytes(),
    );
    for (nm, sk) in parts {
        let l = sk.points.len();
        if l == 0 || !sk.faces.iter().any(|&f| vf(f, l).is_some()) {
            continue;
        }
        let id = ids.len() + 1;
        ids.push(id);
        w(&mut o, b"    <object id=\"");
        pu(&mut o, id);
        w(&mut o, b"\" type=\"model\" name=\"");
        xesc(&mut o, nm);
        w(&mut o, b"\">\n      <mesh>\n        <vertices>\n");
        for &p in &sk.points {
            w(&mut o, b"          <vertex x=\"");
            pcoord(&mut o, &mut sc, p.x);
            w(&mut o, b"\" y=\"");
            pcoord(&mut o, &mut sc, p.y);
            w(&mut o, b"\" z=\"");
            pcoord(&mut o, &mut sc, p.z);
            w(&mut o, b"\"/>\n");
        }
        w(&mut o, b"        </vertices>\n        <triangles>\n");
        for &raw in &sk.faces {
            if let Some([a, b, c]) = vf(raw, l) {
                w(&mut o, b"          <triangle v1=\"");
                pu(&mut o, a);
                w(&mut o, b"\" v2=\"");
                pu(&mut o, b);
                w(&mut o, b"\" v3=\"");
                pu(&mut o, c);
                w(&mut o, b"\"/>\n");
            }
        }
        w(
            &mut o,
            b"        </triangles>\n      </mesh>\n    </object>\n",
        );
    }
    w(&mut o, b"  </resources>\n  <build>\n");
    for id in ids {
        w(&mut o, b"    <item objectid=\"");
        pu(&mut o, id);
        w(&mut o, b"\"/>\n");
    }
    w(&mut o, b"  </build>\n</model>\n");
    tstr(o)
}

fn is_fin(tok: &[u8]) -> bool {
    let s = match tok {
        [b'+' | b'-', r @ ..] => r,
        o => o,
    };
    let (mut id, mut fd, mut dot, mut f) = (0_usize, 0_usize, false, true);
    for &c in s {
        if c.is_ascii_digit() {
            if dot {
                fd += 1;
            } else {
                id += 1;
            }
        } else if c == b'.' && !dot {
            dot = true;
        } else {
            f = false;
            break;
        }
    }
    (f && id <= 18 && id + fd > 0)
        || std::str::from_utf8(tok)
            .ok()
            .and_then(|x| x.parse::<f64>().ok())
            .is_some_and(f64::is_finite)
}

fn take_u(b: &[u8]) -> Option<(u64, &[u8])> {
    let (mut a, mut n) = (0_u64, 0);
    for &c in b {
        let d = c.wrapping_sub(48);
        if d > 9 {
            break;
        }
        a = a.checked_mul(10)?.checked_add(u64::from(d))?;
        n += 1;
    }
    (n > 0).then(|| (a, tl(b, n)))
}
fn pu64b(t: &[u8]) -> Option<u64> {
    let (v, r) = take_u(t)?;
    r.is_empty().then_some(v)
}
fn pusb(t: &[u8]) -> Option<usize> {
    usize::try_from(pu64b(t)?).ok()
}
fn ridx(raw: &[u8], av: usize) -> Option<usize> {
    match raw {
        [b'-', r @ ..] => {
            let m = pusb(r)?;
            (m > 0).then(|| av.checked_sub(m)).flatten()
        }
        [b'+', r @ ..] | r => {
            let p = pusb(r)?;
            (p > 0 && p <= av).then(|| p - 1)
        }
    }
}
fn ntok(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let s = skw(b);
    if s.is_empty() {
        return None;
    }
    let e = ws_idx(s);
    Some((hd(s, e), tl(s, e)))
}

fn ftri(mut r: &[u8], vc: usize, vnc: usize) -> Option<()> {
    let mut vs = [0_u64; 3];
    for (i, d) in vs.iter_mut().enumerate() {
        r = if i == 0 {
            skw(r)
        } else {
            r.strip_prefix(b" ")?
        };
        let (v, r1) = take_u(r)?;
        let (n, r2) = take_u(r1.strip_prefix(b"//")?)?;
        if v == 0 || n == 0 || usize::try_from(v).ok()? > vc || usize::try_from(n).ok()? > vnc {
            return None;
        }
        *d = v;
        r = r2;
    }
    let [a, b, c] = vs;
    (r.is_empty() && a != b && b != c && c != a).then_some(())
}

fn cface(
    mut rest: &[u8],
    [vc, vtc, vnc]: [usize; 3],
    sn: &mut Vec<usize>,
    iss: &mut Vec<I>,
) -> Option<()> {
    if ftri(rest, vc, vnc).is_some() {
        return Some(());
    }
    let (mut st, mut n) = ([0_usize; 8], 0);
    sn.clear();
    while let Some((sp, t)) = ntok(rest) {
        rest = t;
        if sp.iter().filter(|&&c| c == b'/').count() > 2 {
            pi(iss, I::InvalidSyntax);
            return None;
        }
        let s1 = pos(sp, b'/');
        let Some(vi) = ridx(s1.map_or(sp, |i| hd(sp, i)), vc) else {
            pi(iss, I::InvalidIndex);
            return None;
        };
        if let Some(i1) = s1 {
            let r1 = tl(sp, i1 + 1);
            let s2 = pos(r1, b'/');
            let vt = s2.map_or(r1, |i| hd(r1, i));
            if !vt.is_empty() && ridx(vt, vtc).is_none() {
                pi(iss, I::InvalidIndex);
                return None;
            }
            if let Some(i2) = s2 {
                let vn = tl(r1, i2 + 1);
                if !vn.is_empty() && ridx(vn, vnc).is_none() {
                    pi(iss, I::InvalidIndex);
                    return None;
                }
            }
        }
        if if n <= 8 {
            st.get(..n).is_some_and(|s| s.contains(&vi))
        } else {
            sn.contains(&vi)
        } {
            pi(iss, I::DegenerateFace);
        }
        if let Some(sl) = st.get_mut(n) {
            *sl = vi;
        } else {
            if sn.is_empty() {
                sn.extend_from_slice(&st);
            }
            sn.push(vi);
        }
        n += 1;
    }
    if n < 3 {
        pi(iss, I::InvalidSyntax);
        return None;
    }
    Some(())
}

fn cvec(mut rest: &[u8], lo: usize, hi: usize, iss: &mut Vec<I>) -> Option<()> {
    let (mut n, mut bad) = (0, false);
    while let Some((t, r)) = ntok(rest) {
        rest = r;
        if !is_fin(t) {
            bad = true;
        }
        n += 1;
    }
    if n < lo || n > hi {
        pi(iss, I::InvalidSyntax);
        return None;
    }
    if bad {
        pi(iss, I::NonFiniteNumber);
        return None;
    }
    Some(())
}

#[must_use]
pub fn verify_obj_str(text: &str) -> WavefrontProof {
    let (mut iss, mut rem) = (Vec::new(), text.as_bytes());
    if tr(rem).is_empty() {
        pi(&mut iss, I::EmptyInput);
        return dn(0, 0, 0, 0, iss);
    }
    let (mut vc, mut vtc, mut vnc, mut fc, mut oc, mut sn) = (0, 0, 0, 0, 0, Vec::new());
    while !rem.is_empty() {
        let nl = pos(rem, b'\n');
        let ln = tr(nl.map_or(rem, |i| hd(rem, i)));
        rem = nl.map_or(b"", |i| tl(rem, i + 1));
        if ln.is_empty() || ln.starts_with(b"#") {
            continue;
        }
        let Some((cmd, r)) = ntok(ln) else { continue };
        match cmd {
            b"v" => {
                if cvec(r, 3, 4, &mut iss).is_some() {
                    vc += 1;
                }
            }
            b"vn" => {
                if cvec(r, 3, 3, &mut iss).is_some() {
                    vnc += 1;
                }
            }
            b"vt" => {
                if cvec(r, 1, 3, &mut iss).is_some() {
                    vtc += 1;
                }
            }
            b"f" => {
                if cface(r, [vc, vtc, vnc], &mut sn, &mut iss).is_some() {
                    fc += 1;
                }
            }
            b"o" => {
                if ntok(r).is_some() {
                    oc += 1;
                } else {
                    pi(&mut iss, I::InvalidSyntax);
                }
            }
            b"g" | b"s" | b"mtllib" | b"usemtl" => {
                if ntok(r).is_none() {
                    pi(&mut iss, I::InvalidSyntax);
                }
            }
            _ => pi(&mut iss, I::InvalidSyntax),
        }
    }
    if vc == 0 || fc == 0 {
        pi(&mut iss, I::ZeroGeometry);
    }
    dn(vc, vnc, fc, oc, iss)
}

fn xa<'a>(mut r: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    while !r.is_empty() {
        r = skw(r);
        let eq = pos(r, b'=')?;
        let nm = tr(hd(r, eq));
        let (&q, bd) = skw(tl(r, eq + 1)).split_first()?;
        if q != b'"' && q != b'\'' {
            return None;
        }
        let e = pos(bd, q)?;
        if nm == key {
            return bd.get(..e);
        }
        r = tl(bd, e + 1);
    }
    None
}
fn fq<'a>(r: &'a [u8], k: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let b = r.strip_prefix(k)?;
    let e = pos(b, b'"')?;
    Some((hd(b, e), tl(b, e + 1)))
}
fn f3<'a>(r: &'a [u8], [a, b, c]: [&[u8]; 3]) -> Option<([&'a [u8]; 3], &'a [u8])> {
    let (x, r) = fq(r, a)?;
    let (y, r) = fq(r, b)?;
    let (z, r) = fq(r, c)?;
    Some(([x, y, z], r.strip_prefix(b"/>")?))
}

struct XmState {
    saw: bool,
    vt: usize,
    ft: usize,
    lv: usize,
    ids: BTreeSet<u64>,
    refs: Vec<u64>,
}

fn xtag(tg: &[u8], a: &[u8], st: &mut XmState, iss: &mut Vec<I>) {
    match tg {
        b"model" => {
            st.saw = true;
            if xa(a, b"xmlns") != Some(NS.as_bytes()) {
                pi(iss, I::InvalidNamespace);
            }
            if !xa(a, b"unit").is_some_and(|u| UNITS.contains(&u)) {
                pi(iss, I::InvalidUnit);
            }
        }
        b"object" => {
            st.lv = 0;
            match xa(a, b"id").and_then(pu64b) {
                Some(id) if id > 0 => {
                    if !st.ids.insert(id) {
                        pi(iss, I::DuplicateObjectId);
                    }
                }
                _ => pi(iss, I::InvalidSyntax),
            }
        }
        b"vertex" => {
            if [b"x", b"y", b"z"].into_iter().all(|k| {
                xa(a, k).is_some_and(|v| {
                    let f = is_fin(v);
                    if !f {
                        pi(iss, I::NonFiniteNumber);
                    }
                    f
                })
            }) {
                st.lv += 1;
                st.vt += 1;
            } else {
                pi(iss, I::InvalidSyntax);
            }
        }
        b"triangle" => match [b"v1", b"v2", b"v3"].map(|k| xa(a, k).and_then(pusb)) {
            [Some(x), Some(y), Some(z)] if x < st.lv && y < st.lv && z < st.lv => {
                if x == y || y == z || z == x {
                    pi(iss, I::DegenerateFace);
                } else {
                    st.ft += 1;
                }
            }
            [Some(_), Some(_), Some(_)] => pi(iss, I::InvalidIndex),
            _ => pi(iss, I::InvalidSyntax),
        },
        b"item" => match xa(a, b"objectid").and_then(pu64b) {
            Some(id) if id > 0 => st.refs.push(id),
            _ => pi(iss, I::InvalidSyntax),
        },
        _ => {}
    }
}

#[must_use]
pub fn verify_threemf_model_xml(xml: &str) -> WavefrontProof {
    let (mut iss, mut rest) = (Vec::new(), xml.as_bytes());
    if tr(rest).is_empty() {
        pi(&mut iss, I::EmptyInput);
        return dn(0, 0, 0, 0, iss);
    }
    let mut xs = XmState {
        saw: false,
        vt: 0,
        ft: 0,
        lv: 0,
        ids: BTreeSet::new(),
        refs: Vec::new(),
    };
    let mut st = Vec::new();
    while let Some(op) = pos(rest, b'<') {
        let af = tl(rest, op + 1);
        if let Some(r) = af.strip_prefix(b"vertex")
            && let Some(([x, y, z], t)) = f3(r, [b" x=\"", b" y=\"", b" z=\""])
            && is_fin(x)
            && is_fin(y)
            && is_fin(z)
        {
            xs.lv += 1;
            xs.vt += 1;
            rest = t;
            continue;
        }
        if let Some(r) = af.strip_prefix(b"triangle")
            && let Some(([s1, s2, s3], t)) = f3(r, [b" v1=\"", b" v2=\"", b" v3=\""])
            && let (Some(a), Some(b), Some(c)) = (pusb(s1), pusb(s2), pusb(s3))
            && a < xs.lv
            && b < xs.lv
            && c < xs.lv
            && a != b
            && b != c
            && c != a
        {
            xs.ft += 1;
            rest = t;
            continue;
        }
        if let Some((tok, l)) = if af.starts_with(b"?") {
            Some((b"?>".as_slice(), 2))
        } else if af.starts_with(b"!--") {
            Some((b"-->".as_slice(), 3))
        } else {
            None
        } {
            let Some(e) = af.windows(l).position(|w| w == tok) else {
                pi(&mut iss, I::UnbalancedTag);
                break;
            };
            rest = tl(af, e + l);
            continue;
        }
        let Some(cl) = pos(af, b'>') else {
            pi(&mut iss, I::UnbalancedTag);
            break;
        };
        let body = tr(hd(af, cl));
        rest = tl(af, cl + 1);
        if let Some(c) = body.strip_prefix(b"/") {
            if st.pop() != Some(tr(c)) {
                pi(&mut iss, I::UnbalancedTag);
            }
            continue;
        }
        let (ct, sc) = body
            .strip_suffix(b"/")
            .map_or((body, false), |s| (tr(s), true));
        let sp = ws_idx(ct);
        let (tg, a) = (hd(ct, sp), tl(ct, sp));
        if tg.is_empty() {
            pi(&mut iss, I::InvalidSyntax);
            continue;
        }
        xtag(tg, a, &mut xs, &mut iss);
        if !sc {
            st.push(tg);
        }
    }
    if !xs.saw {
        pi(&mut iss, I::MissingHeader);
    }
    if !st.is_empty() {
        pi(&mut iss, I::UnbalancedTag);
    }
    if xs.refs.iter().any(|id| !xs.ids.contains(id)) {
        pi(&mut iss, I::DanglingObjectRef);
    }
    if xs.ids.is_empty() || xs.vt == 0 || xs.ft == 0 {
        pi(&mut iss, I::ZeroGeometry);
    }
    dn(xs.vt, 0, xs.ft, xs.ids.len(), iss)
}

#[cfg(test)]
#[path = "wavefront.test.rs"]
mod tests;
