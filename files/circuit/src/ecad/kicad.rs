use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write as _;

use super::{EcadError, EcadFault, EcadFaultKind};

const MAX_DEPTH: usize = 128;
const DEF_T: f64 = 1.6;
const DEF_H: f64 = 2.0;
const P10: [f64; 16] = [
    1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

#[derive(Debug, Clone, PartialEq)]
pub struct MountHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub drill_mm: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct KeepoutBox {
    pub name: String,
    pub min_mm: [f64; 3],
    pub max_mm: [f64; 3],
}
#[derive(Debug, Clone, PartialEq)]
pub struct BoardSpec {
    pub width_mm: f64,
    pub height_mm: f64,
    pub thickness_mm: f64,
    pub origin_mm: [f64; 2],
    pub mount_holes: Vec<MountHole>,
    pub keepouts: Vec<KeepoutBox>,
}

#[derive(Clone, Copy)]
struct B2(Option<[f64; 4]>);
impl B2 {
    const E: Self = Self(None);
    fn inc(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.0 = Some(match self.0 {
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        });
    }
}

#[derive(Clone, Copy)]
struct Pose(f64, f64, f64, f64);
impl Pose {
    const ID: Self = Self(0.0, 0.0, 0.0, 1.0);
    fn xf(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.0 + x * self.3 - y * self.2,
            self.1 + x * self.2 + y * self.3,
        )
    }
}

#[derive(Clone, Copy)]
enum Nd {
    A(u32, u32),
    E(u32),
    L(u32),
}
struct Tp<'a> {
    s: &'a str,
    n: Vec<Nd>,
    esc: Vec<String>,
}
fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
fn usz(n: u32) -> usize {
    usize::try_from(n).unwrap_or(0)
}
impl<'a> Tp<'a> {
    fn at(&self, i: usize) -> Option<&str> {
        match *self.n.get(i)? {
            Nd::A(a, b) => self.s.get(usz(a)..usz(b)),
            Nd::E(k) => self.esc.get(usz(k)).map(String::as_str),
            Nd::L(_) => None,
        }
    }
    fn end(&self, i: usize) -> Option<usize> {
        match *self.n.get(i)? {
            Nd::L(e) => Some(usz(e)),
            _ => None,
        }
    }
    fn nxt(&self, i: usize) -> usize {
        self.end(i).unwrap_or(i + 1)
    }
    fn te(&self, i: usize) -> Option<(&str, usize)> {
        Some((self.at(i + 1)?, self.end(i)?))
    }
    fn ch(&self, s: usize, e: usize, k: &str) -> Option<(usize, usize)> {
        let mut i = s + 2;
        while i < e {
            if let Some((t, ce)) = self.te(i)
                && t == k
            {
                return Some((i, ce));
            }
            i = self.nxt(i);
        }
        None
    }
    fn fi(&self, i: usize, e: usize) -> Option<f64> {
        (i < e).then(|| pnum(self.at(i)?)).flatten()
    }
    fn pose(&self, s: usize, e: usize) -> Pose {
        let Some((a, ae)) = self.ch(s, e, "at") else {
            return Pose::ID;
        };
        let (sn, cs) = self.fi(a + 4, ae).unwrap_or(0.0).to_radians().sin_cos();
        Pose(
            self.fi(a + 2, ae).unwrap_or(0.0),
            self.fi(a + 3, ae).unwrap_or(0.0),
            sn,
            cs,
        )
    }
    fn lyr(&self, s: usize, e: usize) -> Option<&str> {
        let (l, le) = self.ch(s, e, "layer")?;
        (l + 2 < le).then(|| self.at(l + 2)).flatten()
    }
    fn pt(&self, s: usize, e: usize, k: &str, p: Pose) -> Option<(f64, f64)> {
        let (j, je) = self.ch(s, e, k)?;
        Some(p.xf(self.fi(j + 2, je)?, self.fi(j + 3, je)?))
    }
}

fn pe(m: &str) -> EcadError {
    EcadError::Parse(m.to_owned())
}
fn pnum(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let (neg, body) = match b.first()? {
        b'-' => (true, b.get(1..)?),
        b'+' => (false, b.get(1..)?),
        _ => (false, b),
    };
    let (mut m, mut n, mut f, mut dot) = (0.0_f64, 0usize, 0usize, false);
    for &c in body {
        if c.is_ascii_digit() && n < 15 {
            n += 1;
            m = m.mul_add(10.0, f64::from(c - b'0'));
            f += usize::from(dot);
        } else if c == b'.' && !dot {
            dot = true;
        } else {
            return s.parse().ok().filter(|v: &f64| v.is_finite());
        }
    }
    let v = m / *P10.get(f)?;
    (n > 0).then_some(if neg { -v } else { v })
}

fn is_gr(t: &str) -> bool {
    matches!(
        t,
        "gr_rect" | "gr_line" | "gr_arc" | "gr_circle" | "gr_poly"
    )
}
fn is_top(t: &str) -> bool {
    is_gr(t) || matches!(t, "general" | "footprint" | "module" | "pad")
}
fn ws_len(s: &str, b: u8, p: usize) -> usize {
    if matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        return 1;
    }
    if b >= 0x80
        && let Some(c) = s.get(p..).and_then(|t| t.chars().next())
        && c.is_whitespace()
    {
        return c.len_utf8();
    }
    0
}

fn scan_q(s: &str, bs: &[u8], p: &mut usize) -> Result<(usize, usize, bool), EcadError> {
    *p += 1;
    let (st, mut e) = (*p, false);
    while let Some(&c) = bs.get(*p) {
        if c == b'"' {
            let end = *p;
            *p += 1;
            return Ok((st, end, e));
        }
        if c == b'\\' {
            e = true;
            *p += 1;
            if *p >= bs.len() {
                return Err(pe("unterminated escape"));
            }
            *p += s
                .get(*p..)
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8);
        } else {
            *p += 1;
        }
    }
    Err(pe("unterminated string"))
}

fn parse_tape(s: &str) -> Result<Tp<'_>, EcadError> {
    if u32::try_from(s.len()).is_err() {
        return Err(pe("input exceeds 4 GiB"));
    }
    let (bs, mut p, mut n, mut st, mut esc) = (
        s.as_bytes(),
        0,
        Vec::with_capacity(s.len() / 24 + 16),
        Vec::new(),
        Vec::new(),
    );
    let (mut pcb, mut root, mut sk) = (false, false, 0usize);
    while let Some(&b) = bs.get(p) {
        if sk > 0 {
            match b {
                b'(' if sk >= MAX_DEPTH => return Err(pe("sexpr nesting exceeds limit")),
                b'(' => {
                    sk += 1;
                    p += 1;
                }
                b')' => {
                    p += 1;
                    sk = if sk == 2 { 0 } else { sk - 1 };
                }
                b'"' => {
                    let _ = scan_q(s, bs, &mut p)?;
                }
                _ => p += 1,
            }
            continue;
        }
        let wl = ws_len(s, b, p);
        if wl > 0 {
            p += wl;
            continue;
        }
        if b == b')' {
            p += 1;
            let o = st
                .pop()
                .ok_or_else(|| pe("unexpected closing parenthesis"))?;
            let e = u32_of(n.len());
            if let Some(slot) = n.get_mut(o) {
                *slot = Nd::L(e);
            }
            root |= st.is_empty();
            continue;
        }
        if st.is_empty() && root {
            return Err(pe("multiple root expressions"));
        }
        if b == b'(' {
            p += 1;
            if st.len() >= MAX_DEPTH {
                return Err(pe("sexpr nesting exceeds limit"));
            }
            st.push(n.len());
            n.push(Nd::L(0));
            continue;
        }
        let nd = if b == b'"' {
            let (a, z, e) = scan_q(s, bs, &mut p)?;
            if !e {
                Nd::A(u32_of(a), u32_of(z))
            } else {
                let mut o = String::with_capacity(z - a);
                let mut it = s.get(a..z).ok_or_else(|| pe("bad slice"))?.chars();
                while let Some(c) = it.next() {
                    if c == '\\' {
                        let k = it.next().ok_or_else(|| pe("unterminated escape"))?;
                        o.push(match k {
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            x => x,
                        });
                    } else {
                        o.push(c);
                    }
                }
                esc.push(o);
                Nd::E(u32_of(esc.len() - 1))
            }
        } else {
            let a = p;
            while let Some(&c) = bs.get(p) {
                if matches!(c, b'(' | b')' | b'"') || ws_len(s, c, p) > 0 {
                    break;
                }
                p += 1;
            }
            Nd::A(u32_of(a), u32_of(p))
        };
        if let Nd::A(x, y) = nd {
            let ts = s.get(usz(x)..usz(y)).unwrap_or("");
            if st.len() == 1 && n.len() == 1 {
                pcb = ts == "kicad_pcb";
            }
            if pcb && st.len() == 2 && st.last().is_some_and(|&o| o + 1 == n.len()) && !is_top(ts) {
                if let Some(o) = st.pop() {
                    n.truncate(o);
                }
                sk = 2;
                continue;
            }
        }
        root |= st.is_empty();
        n.push(nd);
    }
    if sk > 0 || !st.is_empty() {
        return Err(pe("unclosed parenthesis"));
    }
    if !root {
        return Err(pe("empty sexpr input"));
    }
    Ok(Tp { s, n, esc })
}

fn inc_arc(b: &mut B2, tp: &Tp<'_>, s: usize, e: usize, p: Pose) {
    let (sp, mp, ep) = (
        tp.pt(s, e, "start", p),
        tp.pt(s, e, "mid", p),
        tp.pt(s, e, "end", p),
    );
    for (x, y) in [sp, mp, ep].into_iter().flatten() {
        b.inc(x, y);
    }
    let (Some(a), Some(m), Some(z)) = (sp, mp, ep) else {
        return;
    };
    let (a2, m2, z2) = (
        a.0 * a.0 + a.1 * a.1,
        m.0 * m.0 + m.1 * m.1,
        z.0 * z.0 + z.1 * z.1,
    );
    let d = 2.0 * (a.0 * (m.1 - z.1) + m.0 * (z.1 - a.1) + z.0 * (a.1 - m.1));
    if d.abs() <= 1e-12 * (a2 + m2 + z2).max(1.0) {
        return;
    }
    let cx = (a2 * (m.1 - z.1) + m2 * (z.1 - a.1) + z2 * (a.1 - m.1)) / d;
    let cy = (a2 * (z.0 - m.0) + m2 * (a.0 - z.0) + z2 * (m.0 - a.0)) / d;
    let r = (a.0 - cx).hypot(a.1 - cy);
    if !cx.is_finite() || !cy.is_finite() || !r.is_finite() {
        return;
    }
    let (ta, tb) = ((a.1 - cy).atan2(a.0 - cx), (z.1 - cy).atan2(z.0 - cx));
    let (cb, wb) = ((tb - ta).rem_euclid(TAU), (ta - tb).rem_euclid(TAU));
    let ccw = ((m.1 - cy).atan2(m.0 - cx) - ta).rem_euclid(TAU) <= cb;
    for (ang, px, py) in [
        (0.0, cx + r, cy),
        (FRAC_PI_2, cx, cy + r),
        (PI, cx - r, cy),
        (3.0 * FRAC_PI_2, cx, cy - r),
    ] {
        if (ccw && (ang - ta).rem_euclid(TAU) <= cb) || (!ccw && (ta - ang).rem_euclid(TAU) <= wb) {
            b.inc(px, py);
        }
    }
}

fn inc_gfx(b: &mut B2, tp: &Tp<'_>, tag: &str, s: usize, e: usize, p: Pose) {
    match tag {
        "gr_arc" | "fp_arc" => inc_arc(b, tp, s, e, p),
        "gr_circle" | "fp_circle" => {
            if let (Some(c), Some(z)) = (tp.pt(s, e, "center", p), tp.pt(s, e, "end", p)) {
                let r = (z.0 - c.0).hypot(z.1 - c.1);
                if r.is_finite() && r >= 0.0 {
                    b.inc(c.0 - r, c.1 - r);
                    b.inc(c.0 + r, c.1 + r);
                }
            }
        }
        "gr_poly" | "fp_poly" => {
            if let Some((pts, pe)) = tp.ch(s, e, "pts") {
                let mut i = pts + 2;
                while i < pe {
                    if let Some((t, te)) = tp.te(i) {
                        if t == "xy"
                            && let (Some(x), Some(y)) = (tp.fi(i + 2, te), tp.fi(i + 3, te))
                        {
                            let (bx, by) = p.xf(x, y);
                            b.inc(bx, by);
                        } else if t == "arc" {
                            inc_arc(b, tp, i, te, p);
                        }
                    }
                    i = tp.nxt(i);
                }
            }
        }
        _ => {
            for k in ["start", "mid", "end"] {
                if let Some((x, y)) = tp.pt(s, e, k, p) {
                    b.inc(x, y);
                }
            }
        }
    }
}

fn hole_of(tp: &Tp<'_>, s: usize, e: usize, par: Pose) -> Option<MountHole> {
    if !matches!(tp.at(s + 3), Some("np_thru_hole" | "thru_hole")) {
        return None;
    }
    let (dr, de) = tp.ch(s, e, "drill")?;
    let v = if dr + 2 < de && tp.at(dr + 2) == Some("oval") {
        let a = tp.fi(dr + 3, de)?;
        a.max(tp.fi(dr + 4, de).unwrap_or(a))
    } else {
        tp.fi(dr + 2, de).or_else(|| tp.fi(dr + 3, de))?
    };
    let lp = tp.pose(s, e);
    let (x_mm, y_mm) = par.xf(lp.0, lp.1);
    (v > 0.0).then_some(MountHole {
        x_mm,
        y_mm,
        drill_mm: v,
    })
}

fn collect_fp(
    tp: &Tp<'_>,
    s: usize,
    e: usize,
    idx: usize,
    tmm: f64,
    hs: &mut Vec<MountHole>,
    kos: &mut Vec<KeepoutBox>,
) -> B2 {
    let (p, mut cty, mut fb, mut ht, mut rn, mut i) =
        (tp.pose(s, e), B2::E, B2::E, None, None, s + 2);
    while i < e {
        if let Some((t, ce)) = tp.te(i) {
            match t {
                "pad" => {
                    if let Some(h) = hole_of(tp, i, ce, p) {
                        hs.push(h);
                    }
                    let lp = tp.pose(i, ce);
                    let (x, y) = p.xf(lp.0, lp.1);
                    fb.inc(x, y);
                }
                "fp_rect" | "fp_line" | "fp_arc" | "fp_circle" | "fp_poly" => {
                    let cy = tp.lyr(i, ce).is_some_and(|l| l.ends_with("CrtYd"));
                    inc_gfx(if cy { &mut cty } else { &mut fb }, tp, t, i, ce, p);
                }
                "height_mm" | "height" if ht.is_none() => {
                    ht = tp.fi(i + 2, ce).filter(|&v| v > 0.0)
                }
                "property" | "fp_text" if i + 3 < ce => {
                    let k = tp.at(i + 2);
                    let is_r = (t == "property" && k == Some("Reference"))
                        || (t == "fp_text" && k == Some("reference"));
                    if rn.is_none() && is_r {
                        rn = tp.at(i + 3).filter(|v| !v.is_empty()).map(str::to_owned);
                    } else if t == "property"
                        && ht.is_none()
                        && matches!(k, Some("height_mm" | "height"))
                    {
                        ht = tp.fi(i + 3, ce).filter(|&v| v > 0.0);
                    }
                }
                _ => {}
            }
        }
        i = tp.nxt(i);
    }
    let b = if cty.0.is_some() { cty } else { fb };
    if let Some([x0, y0, x1, y1]) = b.0 {
        let h = ht.unwrap_or(DEF_H);
        let bk = tp.lyr(s, e).is_some_and(|l| l.starts_with("B."));
        let (z0, z1) = if bk { (-(tmm + h), -tmm) } else { (0.0, h) };
        let name = rn
            .or_else(|| {
                tp.at(s + 2)
                    .filter(|v| s + 2 < e && !v.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("fp_{idx}"));
        kos.push(KeepoutBox {
            name,
            min_mm: [x0, y0, z0],
            max_mm: [x1, y1, z1],
        });
    }
    b
}

pub fn parse_kicad_pcb(src: &str) -> Result<BoardSpec, EcadError> {
    let tp = parse_tape(src)?;
    let (tag, end) = tp.te(0).ok_or_else(|| pe("missing root tag"))?;
    let (mut hs, mut kos, mut tmm) = (Vec::new(), Vec::new(), DEF_T);
    let [x0, y0, x1, y1] = if matches!(tag, "footprint" | "module") {
        collect_fp(&tp, 0, end, 0, DEF_T, &mut hs, &mut kos)
            .0
            .ok_or_else(|| pe("footprint has no geometry bounds"))?
    } else if tag == "kicad_pcb" {
        tmm = tp
            .ch(0, end, "general")
            .and_then(|(g, ge)| tp.ch(g, ge, "thickness"))
            .and_then(|(t, te)| tp.fi(t + 2, te))
            .filter(|&v| v > 0.0)
            .unwrap_or(DEF_T);
        let (mut out, mut fi, mut i) = (B2::E, 0usize, 2usize);
        while i < end {
            if let Some((ct, ce)) = tp.te(i) {
                match ct {
                    "footprint" | "module" => {
                        let _ = collect_fp(&tp, i, ce, fi, tmm, &mut hs, &mut kos);
                        fi += 1;
                    }
                    "pad" => {
                        if let Some(h) = hole_of(&tp, i, ce, Pose::ID) {
                            hs.push(h);
                        }
                    }
                    ct if is_gr(ct) && tp.lyr(i, ce) == Some("Edge.Cuts") => {
                        inc_gfx(&mut out, &tp, ct, i, ce, Pose::ID)
                    }
                    _ => {}
                }
            }
            i = tp.nxt(i);
        }
        out.0.ok_or_else(|| pe("missing Edge.Cuts board outline"))?
    } else {
        return Err(EcadError::Parse(format!("unsupported root tag: {tag}")));
    };
    Ok(BoardSpec {
        width_mm: x1 - x0,
        height_mm: y1 - y0,
        thickness_mm: tmm,
        origin_mm: [x0, y0],
        mount_holes: hs,
        keepouts: kos,
    })
}

pub fn parse_kicad_mod(src: &str) -> Result<BoardSpec, EcadError> {
    parse_kicad_pcb(src)
}

#[must_use]
pub fn check_enclosure_clearance(
    b: &BoardSpec,
    enc: [f64; 3],
    lid: f64,
    gap: f64,
) -> Vec<EcadFault> {
    let ([ex, ey, ez], [ox, oy], mut fs) = (enc, b.origin_mm, Vec::new());
    let (bx, by) = (b.width_mm + 2.0 * gap, b.height_mm + 2.0 * gap);
    if bx > ex {
        fs.push(EcadFault::new(
            EcadFaultKind::BoardOutOfBounds,
            "board",
            "board width plus margin exceeds enclosure X",
            bx,
            ex,
        ));
    }
    if by > ey {
        fs.push(EcadFault::new(
            EcadFaultKind::BoardOutOfBounds,
            "board",
            "board height plus margin exceeds enclosure Y",
            by,
            ey,
        ));
    }
    for k in &b.keepouts {
        let ([x0, y0, _], [x1, y1, z1]) = (k.min_mm, k.max_mm);
        let (lx0, lx1, ly0, ly1) = (x0 - ox, x1 - ox, y0 - oy, y1 - oy);
        if lx0 < -gap || lx1 + gap > ex || ly0 < -gap || ly1 + gap > ey {
            fs.push(EcadFault::new(
                EcadFaultKind::KeepoutInterference,
                &k.name,
                "keepout breaches wall clearance",
                lx1.max(ly1) + gap,
                ex.min(ey),
            ));
        }
        let rz = z1 + gap;
        if rz > lid {
            fs.push(EcadFault::new(
                EcadFaultKind::LidInterference,
                &k.name,
                "height interferes with lid",
                rz,
                lid,
            ));
        }
        if rz > ez {
            fs.push(EcadFault::new(
                EcadFaultKind::KeepoutInterference,
                &k.name,
                "height exceeds enclosure Z",
                rz,
                ez,
            ));
        }
    }
    fs
}

#[must_use]
pub fn emit_mount_bosses_arcl(b: &BoardSpec, h_mm: f64) -> String {
    let mut out = String::with_capacity(192 + b.mount_holes.len() * 224);
    let (w, h, [ox, oy]) = (b.width_mm, b.height_mm, b.origin_mm);
    writeln!(
        out,
        "arc 0.1.0\n\npart mount_bosses {{\n  about = \"pcb mounting bosses\"\n  board = extrude {{ length = {:.3} mm, outline = [[0 mm, 0 mm], [{w:.3} mm, 0 mm], [{w:.3} mm, {h:.3} mm], [0 mm, {h:.3} mm]] }}",
        b.thickness_mm
    )
    .unwrap_or(());
    for (i, hl) in b.mount_holes.iter().enumerate() {
        let (lx, ly, d, od) = (hl.x_mm - ox, hl.y_mm - oy, hl.drill_mm, hl.drill_mm + 3.0);
        writeln!(
            out,
            "  boss_{i} = cylinder {{ d = {od:.3} mm, length = {h_mm:.3} mm }}\n  bore_{i} = cylinder {{ d = {d:.3} mm, length = {h_mm:.3} mm, cut = true }}\n  join boss_{i} on board.end {{ at = {lx:.3} mm, across = {ly:.3} mm }}\n  join bore_{i} on boss_{i}"
        )
        .unwrap_or(());
    }
    writeln!(out, "}}").unwrap_or(());
    out
}

#[cfg(test)]
#[path = "kicad.test.rs"]
mod tests;
