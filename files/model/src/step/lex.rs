use std::borrow::Cow;

use super::surf::{IdTable, parse_string_cow, skip_comment, skip_ws};

use arc_solid::V3;

#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub(super) start: u32,
    pub(super) len: u32,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct RawFrame {
    pub(super) origin: u32,
    pub(super) axis: u32,
    pub(super) ref_dir: Option<u32>,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct FaceDef {
    pub(super) name: u32,
    pub(super) bounds: Span,
    pub(super) surf: u32,
    pub(super) same: bool,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct SolidDef {
    pub(super) name: u32,
    pub(super) shell: u32,
    pub(super) voids: Span,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct EdgeDef {
    pub(super) a: Option<u32>,
    pub(super) b: Option<u32>,
    pub(super) curve: Option<u32>,
    pub(super) same: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Entity {
    Circle { frame: u32, radius: f64 },
    CurvePts(Span),
    EdgeCurve(EdgeDef),
    OrientedEdge { edge: u32, sense: bool },
    EdgeLoop(Span),
    VertexLoop(u32),
    FaceBound(u32),
    Plane(u32),
    Cylinder { frame: u32, radius: f64 },
    Cone { frame: u32, radius: f64, angle: f64 },
    Sphere { frame: u32, radius: f64 },
    Torus { frame: u32, major: f64, minor: f64 },
    AdvFace(FaceDef),
    Shell { open: bool, faces: Span },
    OrientedShell(u32),
    Solid(SolidDef),
    LengthMeasure { factor: f64, unit: u32 },
    ConversionUnit { name: u32, measure: Option<u32> },
    LengthUnitSpec(u32),
    AngleUnitSpec(u32),
}

#[derive(Debug)]
pub(super) struct StepData<'a> {
    pub(super) entities: IdTable<Entity>,
    pub(super) points: IdTable<V3>,
    pub(super) dirs: IdTable<V3>,
    pub(super) frames: IdTable<RawFrame>,
    pub(super) verts: IdTable<u32>,
    pub(super) refs: Vec<u32>,
    pub(super) strs: Vec<Cow<'a, str>>,
    pub(super) products: Vec<u32>,
    pub(super) solids: Vec<usize>,
    pub(super) open_shells: Vec<usize>,
    pub(super) adv_faces: Vec<usize>,
    pub(super) unit_ids: Vec<usize>,
}
impl<'a> StepData<'a> {
    pub(super) fn ref_slice(&self, span: Span) -> &[u32] {
        let s = usize::try_from(span.start).unwrap_or(0);
        self.refs
            .get(s..s.saturating_add(usize::try_from(span.len).unwrap_or(0)))
            .unwrap_or(&[])
    }
    pub(super) fn str_at(&self, idx: u32) -> &str {
        self.strs
            .get(usize::try_from(idx).unwrap_or(0))
            .map_or("", Cow::as_ref)
    }
}

#[inline]
fn parse_usize(b: &[u8], mut i: usize) -> Option<(usize, usize)> {
    let (mut val, mut saw) = (0_usize, false);
    while let Some(&c) = b.get(i) {
        if !c.is_ascii_digit() {
            break;
        }
        val = val.checked_mul(10)?.checked_add(usize::from(c - b'0'))?;
        saw = true;
        i += 1;
    }
    saw.then_some((val, i))
}

#[inline]
fn parse_ref(b: &[u8], i: usize) -> Option<(u32, usize)> {
    let j = skip_ws(b, i);
    if b.get(j) != Some(&b'#') {
        return None;
    }
    let (v, next) = parse_usize(b, j + 1)?;
    Some((u32::try_from(v).ok()?, next))
}

#[inline]
fn comma(b: &[u8], i: usize) -> usize {
    let j = skip_ws(b, i);
    j + usize::from(b.get(j) == Some(&b','))
}

fn skip_arg(s: &str, b: &[u8], i: usize) -> usize {
    let mut j = skip_ws(b, i);
    match b.get(j) {
        Some(b'\'') => parse_string_cow(s, j).1,
        Some(b'(') => {
            let mut d = 1_usize;
            j += 1;
            while let Some(&c) = b.get(j) {
                if c == b'\'' {
                    j = parse_string_cow(s, j).1;
                } else if c == b'/' && b.get(j + 1) == Some(&b'*') {
                    j = skip_comment(b, j);
                } else {
                    if c == b'(' {
                        d += 1;
                    } else if c == b')' {
                        d -= 1;
                    }
                    j += 1;
                    if d == 0 {
                        break;
                    }
                }
            }
            j
        }
        Some(b'.') => {
            j += 1;
            while let Some(&c) = b.get(j) {
                j += 1;
                if c == b'.' {
                    break;
                }
            }
            j
        }
        _ => {
            while b.get(j).is_some_and(|&c| c != b',' && c != b')') {
                j += 1;
            }
            j
        }
    }
}

#[inline]
fn skip_n(s: &str, b: &[u8], mut i: usize, n: usize) -> usize {
    for _ in 0..n {
        i = comma(b, skip_arg(s, b, i));
    }
    i
}

const POW10: [f64; 16] = [
    1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

#[inline]
fn u64_to_f64_15(v: u64) -> f64 {
    let hi = u32::try_from(v / 1_000_000_000).unwrap_or(0);
    let lo = u32::try_from(v % 1_000_000_000).unwrap_or(0);
    f64::from(hi).mul_add(1_000_000_000.0, f64::from(lo))
}

#[inline]
fn parse_num(s: &str, b: &[u8], i: usize) -> Option<(f64, usize)> {
    let st = skip_ws(b, i);
    let mut j = st;
    let neg = match b.get(j) {
        Some(b'-') => {
            j += 1;
            true
        }
        Some(b'+') => {
            j += 1;
            false
        }
        _ => false,
    };
    let (mut acc, mut digits, mut frac, mut dot) = (0_u64, 0_usize, 0_usize, false);
    while let Some(&c) = b.get(j) {
        if c.is_ascii_digit() {
            if digits < 15 {
                acc = acc.wrapping_mul(10).wrapping_add(u64::from(c - b'0'));
            }
            digits += 1;
            if dot {
                frac += 1;
            }
            j += 1;
        } else if c == b'.' && !dot {
            dot = true;
            j += 1;
        } else {
            break;
        }
    }
    if digits == 0 {
        return None;
    }
    let has_exp = matches!(b.get(j), Some(b'e' | b'E'));
    if !has_exp
        && digits <= 15
        && let Some(&div) = POW10.get(frac)
    {
        let v = u64_to_f64_15(acc) / div;
        return Some((if neg { -v } else { v }, j));
    }
    if has_exp {
        let e0 = j;
        j += 1 + usize::from(matches!(b.get(j + 1), Some(b'+' | b'-')));
        let mut ed = false;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            ed = true;
            j += 1;
        }
        if !ed {
            j = e0;
        }
    }
    let v = s.get(st..j)?.parse::<f64>().ok()?;
    v.is_finite().then_some((v, j))
}

#[inline]
fn parse_bool(b: &[u8], i: usize) -> Option<(bool, usize)> {
    let j = skip_ws(b, i);
    if b.get(j) == Some(&b'.') && b.get(j + 2) == Some(&b'.') {
        return match b.get(j + 1)? {
            b'T' | b't' => Some((true, j + 3)),
            b'F' | b'f' => Some((false, j + 3)),
            _ => None,
        };
    }
    None
}

fn parse_v3(s: &str, b: &[u8], i: usize) -> Option<V3> {
    let j = skip_ws(b, i);
    if b.get(j) != Some(&b'(') {
        return None;
    }
    let (x, i1) = parse_num(s, b, j + 1)?;
    let (y, i2) = parse_num(s, b, comma(b, i1))?;
    let (z, _) = parse_num(s, b, comma(b, i2))?;
    Some(V3::new(x, y, z))
}

fn parse_refs(b: &[u8], i: usize, out: &mut Vec<u32>) -> (Span, usize) {
    let start = u32::try_from(out.len()).unwrap_or(u32::MAX);
    let mut j = skip_ws(b, i);
    if b.get(j) != Some(&b'(') {
        return (Span { start, len: 0 }, j);
    }
    j += 1;
    let mut len = 0_u32;
    loop {
        j = skip_ws(b, j);
        match b.get(j) {
            None => break,
            Some(b')') => {
                j += 1;
                break;
            }
            Some(b'#') => {
                if let Some((v, next)) = parse_usize(b, j + 1) {
                    if let Ok(id) = u32::try_from(v) {
                        out.push(id);
                        len = len.saturating_add(1);
                    }
                    j = next;
                } else {
                    j += 1;
                }
            }
            _ => j += 1,
        }
    }
    (Span { start, len }, j)
}

#[inline]
fn find_stmt_end(b: &[u8], mut i: usize) -> usize {
    let mut in_str = false;
    while let Some(&c) = b.get(i) {
        if in_str {
            if c == b'\'' {
                if b.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_str = false;
            }
        } else if c == b'\'' {
            in_str = true;
        } else if c == b';' {
            return i;
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = skip_comment(b, i);
            continue;
        }
        i += 1;
    }
    b.len()
}

#[derive(Clone, Copy)]
enum Kind {
    Point,
    Dir,
    Frame,
    Vertex,
    Circle,
    Polyline,
    BSpline,
    EdgeCurve,
    OrientedEdge,
    EdgeLoop,
    VertexLoop,
    FaceBound,
    AdvFace,
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    ClosedShell,
    OpenShell,
    OrientedShell,
    Solid,
    BrepVoids,
    Product,
    LengthMeasure,
    ConvUnit,
    Skip,
}

#[inline]
fn classify_c(k: &[u8]) -> Kind {
    match k.len() {
        6 if k.eq_ignore_ascii_case(b"CIRCLE") => Kind::Circle,
        12 if k.eq_ignore_ascii_case(b"CLOSED_SHELL") => Kind::ClosedShell,
        15 if k.eq_ignore_ascii_case(b"CARTESIAN_POINT") => Kind::Point,
        15 if k.eq_ignore_ascii_case(b"CONICAL_SURFACE") => Kind::Cone,
        19 if k.eq_ignore_ascii_case(b"CYLINDRICAL_SURFACE") => Kind::Cylinder,
        21 if k.eq_ignore_ascii_case(b"CONVERSION_BASED_UNIT") => Kind::ConvUnit,
        _ => Kind::Skip,
    }
}

#[inline]
fn classify_other(c0: u8, k: &[u8]) -> Kind {
    match c0 {
        b'P' if k.eq_ignore_ascii_case(b"PLANE") => Kind::Plane,
        b'P' if k.eq_ignore_ascii_case(b"PRODUCT") => Kind::Product,
        b'P' if k.eq_ignore_ascii_case(b"POLYLINE") => Kind::Polyline,
        b'S' if k.eq_ignore_ascii_case(b"SPHERICAL_SURFACE") => Kind::Sphere,
        b'T' if k.eq_ignore_ascii_case(b"TOROIDAL_SURFACE") => Kind::Torus,
        b'M' if k.eq_ignore_ascii_case(b"MANIFOLD_SOLID_BREP") => Kind::Solid,
        b'L' if k.eq_ignore_ascii_case(b"LENGTH_MEASURE_WITH_UNIT") => Kind::LengthMeasure,
        b'B' if k.eq_ignore_ascii_case(b"BREP_WITH_VOIDS") => Kind::BrepVoids,
        b'B' | b'R'
            if k.eq_ignore_ascii_case(b"B_SPLINE_CURVE_WITH_KNOTS")
                || k.eq_ignore_ascii_case(b"B_SPLINE_CURVE")
                || k.eq_ignore_ascii_case(b"RATIONAL_B_SPLINE_CURVE") =>
        {
            Kind::BSpline
        }
        _ => Kind::Skip,
    }
}

#[inline]
fn classify(k: &[u8]) -> Kind {
    let Some(&c0) = k.first() else {
        return Kind::Skip;
    };
    let up = c0.to_ascii_uppercase();
    match up {
        b'C' => classify_c(k),
        b'D' if k.eq_ignore_ascii_case(b"DIRECTION") => Kind::Dir,
        b'A' if k.eq_ignore_ascii_case(b"AXIS2_PLACEMENT_3D") => Kind::Frame,
        b'A' if k.eq_ignore_ascii_case(b"ADVANCED_FACE") => Kind::AdvFace,
        b'V' if k.eq_ignore_ascii_case(b"VERTEX_POINT") => Kind::Vertex,
        b'V' if k.eq_ignore_ascii_case(b"VERTEX_LOOP") => Kind::VertexLoop,
        b'E' if k.eq_ignore_ascii_case(b"EDGE_CURVE") => Kind::EdgeCurve,
        b'E' if k.eq_ignore_ascii_case(b"EDGE_LOOP") => Kind::EdgeLoop,
        b'O' if k.eq_ignore_ascii_case(b"ORIENTED_EDGE") => Kind::OrientedEdge,
        b'O' if k.eq_ignore_ascii_case(b"OPEN_SHELL") => Kind::OpenShell,
        b'O' if k.eq_ignore_ascii_case(b"ORIENTED_CLOSED_SHELL") => Kind::OrientedShell,
        b'F' if k.eq_ignore_ascii_case(b"FACE_BOUND")
            || k.eq_ignore_ascii_case(b"FACE_OUTER_BOUND") =>
        {
            Kind::FaceBound
        }
        _ => classify_other(up, k),
    }
}

fn intern<'a>(strs: &mut Vec<Cow<'a, str>>, s: Cow<'a, str>) -> u32 {
    if s.is_empty() {
        return 0;
    }
    let idx = u32::try_from(strs.len()).unwrap_or(u32::MAX);
    strs.push(s);
    idx
}

struct Builder<'a> {
    entities: Vec<(usize, Entity)>,
    points: Vec<(usize, V3)>,
    dirs: Vec<(usize, V3)>,
    frames: Vec<(usize, RawFrame)>,
    verts: Vec<(usize, u32)>,
    refs: Vec<u32>,
    strs: Vec<Cow<'a, str>>,
    products: Vec<(usize, u32)>,
    solids: Vec<usize>,
    open_shells: Vec<usize>,
    adv_faces: Vec<usize>,
    unit_ids: Vec<usize>,
    max: [usize; 5],
}

impl<'a> Builder<'a> {
    #[inline]
    fn ent(&mut self, id: usize, e: Entity) {
        self.entities.push((id, e));
        self.max[0] = self.max[0].max(id);
    }

    fn parse_body(&mut self, d: &'a str, b: &[u8], id: usize, kind: Kind, i: usize) {
        if b.get(i) != Some(&b'(') {
            return;
        }
        let p0 = i + 1;
        let p1 = || skip_n(d, b, p0, 1);
        let ref_or = |p| parse_ref(b, p).unwrap_or((u32::MAX, skip_arg(d, b, p)));
        let opt_r = |p| match parse_ref(b, p) {
            Some((r, n)) => (Some(r), n),
            None => (None, skip_arg(d, b, p)),
        };
        match kind {
            Kind::Point => {
                if let Some(v) = parse_v3(d, b, p1()) {
                    self.points.push((id, v));
                    self.max[1] = self.max[1].max(id);
                }
            }
            Kind::Dir => {
                if let Some(v) = parse_v3(d, b, p1()) {
                    let m = v.size();
                    self.dirs
                        .push((id, if m > 1e-12 { v * (1.0 / m) } else { V3::Z }));
                    self.max[2] = self.max[2].max(id);
                }
            }
            Kind::Vertex => {
                if let Some((pid, _)) = parse_ref(b, p1()) {
                    self.verts.push((id, pid));
                    self.max[4] = self.max[4].max(id);
                }
            }
            Kind::Frame => {
                let (origin, n1) = ref_or(p1());
                let (axis, n2) = ref_or(comma(b, n1));
                let ref_dir = parse_ref(b, comma(b, n2)).map(|(r, _)| r);
                self.frames.push((
                    id,
                    RawFrame {
                        origin,
                        axis,
                        ref_dir,
                    },
                ));
                self.max[3] = self.max[3].max(id);
            }
            Kind::OrientedEdge => {
                if let Some((edge, n)) = parse_ref(b, skip_n(d, b, p0, 3)) {
                    self.ent(
                        id,
                        Entity::OrientedEdge {
                            edge,
                            sense: parse_bool(b, comma(b, n)).is_none_or(|(v, _)| v),
                        },
                    );
                }
            }
            Kind::EdgeCurve => {
                let (a, n1) = opt_r(p1());
                let (ev, n2) = opt_r(comma(b, n1));
                let (curve, n3) = opt_r(comma(b, n2));
                self.ent(
                    id,
                    Entity::EdgeCurve(EdgeDef {
                        a,
                        b: ev,
                        curve,
                        same: parse_bool(b, comma(b, n3)).is_none_or(|(v, _)| v),
                    }),
                );
            }
            Kind::FaceBound => {
                if let Some((lid, _)) = parse_ref(b, p1()) {
                    self.ent(id, Entity::FaceBound(lid));
                }
            }
            Kind::EdgeLoop => {
                let sp = parse_refs(b, p1(), &mut self.refs).0;
                self.ent(id, Entity::EdgeLoop(sp));
            }
            Kind::VertexLoop => {
                if let Some((vid, _)) = parse_ref(b, p1()) {
                    self.ent(id, Entity::VertexLoop(vid));
                }
            }
            Kind::Plane => {
                if let Some((fid, _)) = parse_ref(b, p1()) {
                    self.ent(id, Entity::Plane(fid));
                }
            }
            Kind::Circle | Kind::Cylinder | Kind::Sphere => {
                if let Some((frame, n)) = parse_ref(b, p1()) {
                    let radius = parse_num(d, b, comma(b, n)).map_or(0.0, |(v, _)| v);
                    self.ent(
                        id,
                        match kind {
                            Kind::Circle => Entity::Circle { frame, radius },
                            Kind::Cylinder => Entity::Cylinder { frame, radius },
                            _ => Entity::Sphere { frame, radius },
                        },
                    );
                }
            }
            Kind::Cone | Kind::Torus => parse_body_pair(self, d, b, id, kind, p1()),
            Kind::AdvFace => {
                let (nc, n0) = parse_string_cow(d, skip_ws(b, p0));
                let name = intern(&mut self.strs, nc);
                let (bounds, n1) = parse_refs(b, comma(b, n0), &mut self.refs);
                if let Some((surf, n2)) = parse_ref(b, comma(b, n1)) {
                    let same = parse_bool(b, comma(b, n2)).is_none_or(|(v, _)| v);
                    self.ent(
                        id,
                        Entity::AdvFace(FaceDef {
                            name,
                            bounds,
                            surf,
                            same,
                        }),
                    );
                    self.adv_faces.push(id);
                }
            }
            Kind::ClosedShell | Kind::OpenShell => {
                let faces = parse_refs(b, p1(), &mut self.refs).0;
                let open = matches!(kind, Kind::OpenShell);
                if open {
                    self.open_shells.push(id);
                }
                self.ent(id, Entity::Shell { open, faces });
            }
            Kind::OrientedShell => {
                if let Some((inner, _)) = parse_ref(b, skip_n(d, b, p0, 2)) {
                    self.ent(id, Entity::OrientedShell(inner));
                }
            }
            Kind::Solid | Kind::BrepVoids => {
                let (nc, n0) = parse_string_cow(d, skip_ws(b, p0));
                let name = intern(&mut self.strs, nc);
                let (shell, n1) = ref_or(comma(b, n0));
                let voids = if matches!(kind, Kind::BrepVoids) {
                    parse_refs(b, comma(b, n1), &mut self.refs).0
                } else {
                    Span { start: 0, len: 0 }
                };
                self.ent(id, Entity::Solid(SolidDef { name, shell, voids }));
                self.solids.push(id);
            }
            Kind::Product => {
                let (nc, _) = parse_string_cow(d, skip_ws(b, p0));
                if !nc.trim().is_empty() {
                    let idx = intern(&mut self.strs, nc);
                    self.products.push((id, idx));
                }
            }
            Kind::Polyline => {
                let sp = parse_refs(b, p1(), &mut self.refs).0;
                self.ent(id, Entity::CurvePts(sp));
            }
            Kind::BSpline => {
                let sp = parse_refs(b, skip_n(d, b, p0, 2), &mut self.refs).0;
                self.ent(id, Entity::CurvePts(sp));
            }
            Kind::LengthMeasure => self.parse_length_measure(d, b, id, p0),
            Kind::ConvUnit => {
                let (nc, n0) = parse_string_cow(d, skip_ws(b, p0));
                let name = intern(&mut self.strs, nc);
                self.ent(
                    id,
                    Entity::ConversionUnit {
                        name,
                        measure: parse_ref(b, comma(b, n0)).map(|(r, _)| r),
                    },
                );
                self.unit_ids.push(id);
            }
            Kind::Skip => {}
        }
    }

    fn parse_length_measure(&mut self, d: &str, b: &[u8], id: usize, p0: usize) {
        let q = skip_ws(b, p0);
        let parsed = if b.get(q) == Some(&b'(') {
            parse_num(d, b, q + 1).map(|(v, _)| (v, skip_arg(d, b, q)))
        } else if b.get(q).is_some_and(u8::is_ascii_alphabetic) {
            let mut j = q;
            while b
                .get(j)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                j += 1;
            }
            let j = skip_ws(b, j);
            (b.get(j) == Some(&b'('))
                .then(|| parse_num(d, b, j + 1).map(|(v, _)| (v, skip_arg(d, b, j))))
                .flatten()
        } else {
            parse_num(d, b, q)
        };
        if let Some((factor, n0)) = parsed
            && factor > 0.0
            && let Some((unit, _)) = parse_ref(b, comma(b, n0))
        {
            self.ent(id, Entity::LengthMeasure { factor, unit });
        }
    }
}

pub(super) fn parse_entities(data: &str) -> StepData<'_> {
    let bytes = data.as_bytes();
    let est = bytes.len() / 56 + 16;
    let mut b = Builder {
        entities: Vec::with_capacity(est),
        points: Vec::with_capacity(est / 4),
        dirs: Vec::with_capacity(est / 5),
        frames: Vec::with_capacity(est / 16),
        verts: Vec::with_capacity(est / 12),
        refs: Vec::with_capacity(est / 3),
        strs: vec![Cow::Borrowed("")],
        products: Vec::new(),
        solids: Vec::new(),
        open_shells: Vec::new(),
        adv_faces: Vec::new(),
        unit_ids: Vec::new(),
        max: [0; 5],
    };
    let (mut i, n) = (0, bytes.len());
    while i < n {
        i = skip_ws(bytes, i);
        if bytes.get(i) != Some(&b'#') {
            i += 1;
            continue;
        }
        let Some((id, next)) = parse_usize(bytes, i + 1) else {
            i += 1;
            continue;
        };
        i = skip_ws(bytes, next);
        if bytes.get(i) != Some(&b'=') {
            continue;
        }
        i = skip_ws(bytes, i + 1);
        if bytes.get(i) == Some(&b'(') {
            let end = find_stmt_end(bytes, i);
            if let Some(body) = data.get(i + 1..end) {
                let up = body.to_ascii_uppercase();
                let is_len = up.contains("LENGTH_UNIT");
                let is_ang = !is_len && up.contains("PLANE_ANGLE_UNIT");
                if is_len || is_ang {
                    let sidx = intern(&mut b.strs, Cow::Owned(up));
                    b.ent(
                        id,
                        if is_len {
                            Entity::LengthUnitSpec(sidx)
                        } else {
                            Entity::AngleUnitSpec(sidx)
                        },
                    );
                    b.unit_ids.push(id);
                }
            }
            i = (end + 1).min(n);
            continue;
        }
        let k0 = i;
        while bytes
            .get(i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
        {
            i += 1;
        }
        let tag = bytes.get(k0..i).map_or(Kind::Skip, classify);
        if !matches!(tag, Kind::Skip) {
            b.parse_body(data, bytes, id, tag, skip_ws(bytes, i));
        }
        i = find_stmt_end(bytes, i);
        if bytes.get(i) == Some(&b';') {
            i += 1;
        }
    }
    b.products.sort_unstable_by_key(|&(id, _)| id);
    b.solids.sort_unstable();
    b.open_shells.sort_unstable();
    b.adv_faces.sort_unstable();
    b.unit_ids.sort_unstable();
    StepData {
        entities: IdTable::from_entries(b.entities, b.max[0]),
        points: IdTable::from_entries(b.points, b.max[1]),
        dirs: IdTable::from_entries(b.dirs, b.max[2]),
        frames: IdTable::from_entries(b.frames, b.max[3]),
        verts: IdTable::from_entries(b.verts, b.max[4]),
        refs: b.refs,
        strs: b.strs,
        products: b.products.into_iter().map(|(_, s)| s).collect(),
        solids: b.solids,
        open_shells: b.open_shells,
        adv_faces: b.adv_faces,
        unit_ids: b.unit_ids,
    }
}

fn parse_body_pair(bs: &mut Builder<'_>, d: &str, b: &[u8], id: usize, k: Kind, p1: usize) {
    if let Some((frame, n1)) = parse_ref(b, p1) {
        let p2 = comma(b, n1);
        let (r1, n2) = parse_num(d, b, p2).unwrap_or((0.0, skip_arg(d, b, p2)));
        let r2 = parse_num(d, b, comma(b, n2)).map_or(0.0, |(v, _)| v);
        bs.ent(
            id,
            if matches!(k, Kind::Cone) {
                Entity::Cone {
                    frame,
                    radius: r1,
                    angle: r2,
                }
            } else {
                Entity::Torus {
                    frame,
                    major: r1,
                    minor: r2,
                }
            },
        );
    }
}
