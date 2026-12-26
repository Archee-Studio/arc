use std::borrow::Cow;
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

use arc_mesh::Skin;
use arc_solid::V3;

use super::StepHeader;
use super::lex::{Entity, StepData};

#[derive(Debug)]
pub(super) enum IdTable<T> {
    Dense(Vec<Option<T>>),
    Sparse(BTreeMap<usize, T>),
}

impl<T> IdTable<T> {
    pub(super) fn from_entries(entries: Vec<(usize, T)>, max_id: usize) -> Self {
        if entries.is_empty() {
            return Self::Dense(Vec::new());
        }
        if max_id <= entries.len().max(64).saturating_mul(4) && max_id <= 16_000_000 {
            let mut slots = Vec::with_capacity(max_id.saturating_add(1));
            slots.resize_with(max_id.saturating_add(1), || None);
            for (id, val) in entries {
                if let Some(s) = slots.get_mut(id) {
                    *s = Some(val);
                }
            }
            Self::Dense(slots)
        } else {
            Self::Sparse(entries.into_iter().collect())
        }
    }

    pub(super) fn get(&self, id: usize) -> Option<&T> {
        match self {
            Self::Dense(s) => s.get(id).and_then(Option::as_ref),
            Self::Sparse(m) => m.get(&id),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Dense(s) => s.iter().all(Option::is_none),
            Self::Sparse(m) => m.is_empty(),
        }
    }

    pub(super) fn for_each(&self, mut f: impl FnMut(&T)) {
        match self {
            Self::Dense(s) => s.iter().flatten().for_each(&mut f),
            Self::Sparse(m) => m.values().for_each(&mut f),
        }
    }
}

#[inline]
pub(super) fn skip_comment(b: &[u8], mut i: usize) -> usize {
    let n = b.len();
    i += 2;
    while i + 1 < n && !(b.get(i) == Some(&b'*') && b.get(i + 1) == Some(&b'/')) {
        i += 1;
    }
    if i + 1 < n { i + 2 } else { n }
}

#[inline]
pub(super) fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while let Some(&c) = b.get(i) {
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = skip_comment(b, i);
        } else {
            break;
        }
    }
    i
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub(super) origin: V3,
    pub(super) axis: V3,
    pub(super) ref_dir: V3,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum FaceMesh {
    Planar,
    Cylinder,
    Cone,
    Sphere {
        center: V3,
        radius: f64,
    },
    Torus {
        frame: Frame,
        major: f64,
        minor: f64,
    },
}

fn decode_hex(hex: &str, width: usize, out: &mut String) {
    let step = if width == 8 && !hex.len().is_multiple_of(8) && hex.len().is_multiple_of(4) {
        4
    } else {
        width
    };
    let mut pos = 0;
    while pos + step <= hex.len() {
        if let Some(chunk) = hex.get(pos..pos + step)
            && let Ok(code) = u32::from_str_radix(chunk, 16)
            && let Some(ch) = char::from_u32(code)
        {
            out.push(ch);
        }
        pos += step;
    }
}

pub(super) fn parse_string_cow(s: &str, i: usize) -> (Cow<'_, str>, usize) {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'\'') {
        return (Cow::Borrowed(""), i);
    }
    let start = i + 1;
    let mut j = start;
    while let Some(&c) = b.get(j) {
        if c == b'\'' {
            return if b.get(j + 1) == Some(&b'\'') {
                parse_escaped(s, start, j)
            } else {
                (Cow::Borrowed(s.get(start..j).unwrap_or("")), j + 1)
            };
        }
        if c == b'\\' {
            return parse_escaped(s, start, j);
        }
        j += 1;
    }
    (Cow::Borrowed(s.get(start..j).unwrap_or("")), j)
}

fn parse_escaped(s: &str, start: usize, first: usize) -> (Cow<'_, str>, usize) {
    let b = s.as_bytes();
    let mut out = String::with_capacity(first.saturating_sub(start).saturating_add(16));
    out.push_str(s.get(start..first).unwrap_or(""));
    let mut i = first;
    while let Some(&c) = b.get(i) {
        if c == b'\'' {
            if b.get(i + 1) == Some(&b'\'') {
                out.push('\'');
                i += 2;
            } else {
                i += 1;
                break;
            }
        } else if c == b'\\'
            && let Some(tail) = s.get(i..)
            && let Some(w) = tail
                .starts_with("\\X4\\")
                .then_some(8)
                .or_else(|| tail.starts_with("\\X2\\").then_some(4))
            && let Some(rest) = tail.get(4..)
            && let Some(end) = rest.find("\\X0\\")
        {
            if let Some(hex) = rest.get(..end) {
                decode_hex(hex, w, &mut out);
            }
            i += 8 + end;
        } else if c == b'\\' && b.get(i + 1) == Some(&b'\\') {
            out.push('\\');
            i += 2;
        } else if let Some(ch) = s.get(i..).and_then(|t| t.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (Cow::Owned(out), i)
}

fn find_header_clause<'a>(header: &'a str, key_upper: &[u8]) -> Option<&'a str> {
    let bytes = header.as_bytes();
    let m = key_upper.len();
    if m == 0 || m > bytes.len() {
        return None;
    }
    let first = *key_upper.first()?;
    let limit = bytes.len() - m;
    let mut i = 0;
    while i <= limit {
        if let Some(&b) = bytes.get(i)
            && b.to_ascii_uppercase() == first
            && bytes
                .get(i..i + m)
                .is_some_and(|w| w.eq_ignore_ascii_case(key_upper))
        {
            let tail = header.get(i..)?;
            let open = tail.find('(')?;
            return tail.get(open..);
        }
        i += 1;
    }
    None
}

fn extract_clause_strings(clause: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = clause.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b';' {
            break;
        }
        if b == b'\'' {
            let (s, next) = parse_string_cow(clause, i);
            out.push(s.into_owned());
            i = if next > i { next } else { i + 1 };
        } else {
            i += 1;
        }
    }
    out
}

pub(super) fn extract_header(header: &str) -> (String, StepHeader) {
    let schema = find_header_clause(header, b"FILE_SCHEMA")
        .and_then(|c| extract_clause_strings(c).into_iter().next())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "UNKNOWN".to_owned());

    let description = find_header_clause(header, b"FILE_DESCRIPTION")
        .map(extract_clause_strings)
        .and_then(|mut v| {
            if v.len() > 1 {
                v.pop();
            }
            let joined = v
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            (!joined.is_empty()).then_some(joined)
        })
        .unwrap_or_default();

    let fn_strs = find_header_clause(header, b"FILE_NAME")
        .map(extract_clause_strings)
        .unwrap_or_default();
    let field = |idx: usize| fn_strs.get(idx).cloned().unwrap_or_default();
    let meta = StepHeader {
        description,
        file_name: field(0),
        timestamp: field(1),
        preprocessor: field(4),
        originating_system: field(5),
    };
    (schema, meta)
}

fn si_prefix_mm(raw: &str) -> Option<f64> {
    if raw.contains(".NANO.") {
        Some(1e-6)
    } else if raw.contains(".MICRO.") {
        Some(1e-3)
    } else if raw.contains(".MILLI.") {
        Some(1.0)
    } else if raw.contains(".CENTI.") {
        Some(10.0)
    } else if raw.contains(".DECI.") {
        Some(100.0)
    } else if raw.contains(".DECA.") {
        Some(10_000.0)
    } else if raw.contains(".HECTO.") {
        Some(100_000.0)
    } else if raw.contains(".KILO.") {
        Some(1_000_000.0)
    } else if raw.contains("SI_UNIT") && raw.contains(".METRE.") {
        Some(1000.0)
    } else {
        None
    }
}

fn named_unit_mm(raw: &str) -> Option<f64> {
    if raw.contains("'INCH'") {
        Some(25.4)
    } else if raw.contains("'FOOT'") || raw.contains("'FEET'") {
        Some(304.8)
    } else if raw.contains("'YARD'") {
        Some(914.4)
    } else if raw.contains("'MIL'") {
        Some(0.0254)
    } else if raw.contains("'MICRON'") {
        Some(0.001)
    } else {
        None
    }
}

fn measure_with_unit_scale(data: &StepData<'_>, id: usize) -> Option<f64> {
    let Entity::LengthMeasure { factor, unit } = *data.entities.get(id)? else {
        return None;
    };
    let uid = usize::try_from(unit).ok()?;
    let Entity::LengthUnitSpec(sidx) = *data.entities.get(uid)? else {
        return None;
    };
    let base_mm = si_prefix_mm(data.str_at(sidx))?;
    Some(factor * base_mm)
}

fn extract_ref_after_keyword(raw: &str, keyword: &str) -> Option<usize> {
    let pos = raw.find(keyword)?;
    let tail = raw.get(pos + keyword.len()..)?;
    let hash = tail.find('#')?;
    let digits_tail = tail.get(hash + 1..)?;
    let end = digits_tail.bytes().take_while(u8::is_ascii_digit).count();
    digits_tail.get(..end)?.parse::<usize>().ok()
}

pub(super) fn detect_unit_scale_mm(data: &StepData<'_>) -> f64 {
    for &uid in &data.unit_ids {
        match data.entities.get(uid) {
            Some(Entity::LengthUnitSpec(sidx)) => {
                let raw = data.str_at(*sidx);
                if raw.contains("CONVERSION_BASED_UNIT") {
                    if let Some(ref_id) = extract_ref_after_keyword(raw, "CONVERSION_BASED_UNIT")
                        && let Some(scale) = measure_with_unit_scale(data, ref_id)
                    {
                        return scale;
                    }
                    if let Some(scale) = named_unit_mm(raw) {
                        return scale;
                    }
                }
            }
            Some(Entity::ConversionUnit { name, measure }) => {
                if let Some(mid) = measure
                    && let Ok(mid_u) = usize::try_from(*mid)
                    && let Some(scale) = measure_with_unit_scale(data, mid_u)
                {
                    return scale;
                }
                let raw = data.str_at(*name);
                if raw.eq_ignore_ascii_case("INCH") {
                    return 25.4;
                } else if raw.eq_ignore_ascii_case("FOOT") || raw.eq_ignore_ascii_case("FEET") {
                    return 304.8;
                } else if raw.eq_ignore_ascii_case("YARD") {
                    return 914.4;
                } else if raw.eq_ignore_ascii_case("MIL") {
                    return 0.0254;
                } else if raw.eq_ignore_ascii_case("MICRON") {
                    return 0.001;
                }
            }
            _ => {}
        }
    }
    for &uid in &data.unit_ids {
        if let Some(Entity::LengthUnitSpec(sidx)) = data.entities.get(uid)
            && let Some(scale) = si_prefix_mm(data.str_at(*sidx))
        {
            return scale;
        }
    }
    1.0
}

pub(super) fn detect_angle_scale_rad(data: &StepData<'_>) -> f64 {
    for &uid in &data.unit_ids {
        if let Some(Entity::AngleUnitSpec(sidx)) = data.entities.get(uid) {
            let raw = data.str_at(*sidx);
            if raw.contains("CONVERSION_BASED_UNIT") && raw.contains("'DEGREE'") {
                return PI / 180.0;
            }
        }
    }
    1.0
}

fn circle_24_table() -> &'static [(f64, f64); 24] {
    static TABLE: OnceLock<[(f64, f64); 24]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|k| {
            let angle = TAU * (f64::from(u32::try_from(k).unwrap_or(0)) / 24.0);
            let (s, c) = angle.sin_cos();
            (c, s)
        })
    })
}

type CosSin = (f64, f64);
type SphereTables = (&'static [CosSin; 11], &'static [CosSin; 16]);
type TorusTables = (&'static [CosSin; 20], &'static [CosSin; 12]);

#[derive(Clone, Copy)]
pub(super) enum ArcDir {
    Forward,
    Reverse,
}

fn sphere_tables() -> SphereTables {
    static STACKS: OnceLock<[(f64, f64); 11]> = OnceLock::new();
    static SLICES: OnceLock<[(f64, f64); 16]> = OnceLock::new();
    let st = STACKS.get_or_init(|| {
        std::array::from_fn(|i| {
            let phi = -FRAC_PI_2 + PI * (f64::from(u32::try_from(i).unwrap_or(0)) / 10.0);
            let (s, c) = phi.sin_cos();
            (c, s)
        })
    });
    let sl = SLICES.get_or_init(|| {
        std::array::from_fn(|j| {
            let theta = TAU * (f64::from(u32::try_from(j).unwrap_or(0)) / 16.0);
            let (s, c) = theta.sin_cos();
            (c, s)
        })
    });
    (st, sl)
}

fn torus_tables() -> TorusTables {
    static U: OnceLock<[(f64, f64); 20]> = OnceLock::new();
    static V: OnceLock<[(f64, f64); 12]> = OnceLock::new();
    let u = U.get_or_init(|| {
        std::array::from_fn(|i| {
            let (s, c) = (TAU * (f64::from(u32::try_from(i).unwrap_or(0)) / 20.0)).sin_cos();
            (c, s)
        })
    });
    let v = V.get_or_init(|| {
        std::array::from_fn(|j| {
            let (s, c) = (TAU * (f64::from(u32::try_from(j).unwrap_or(0)) / 12.0)).sin_cos();
            (c, s)
        })
    });
    (u, v)
}

pub(super) fn sample_circle(frame: Frame, radius: f64) -> Vec<V3> {
    let u = frame.ref_dir.unit();
    let v = frame.axis.cross(u).unit();
    let ur = u * radius;
    let vr = v * radius;
    circle_24_table()
        .iter()
        .map(|&(c, s)| frame.origin + ur * c + vr * s)
        .collect()
}

pub(super) fn sample_arc(frame: Frame, radius: f64, a: V3, b: V3, way: ArcDir) -> Vec<V3> {
    let u = frame.ref_dir.unit();
    let v = frame.axis.cross(u).unit();
    let ang = |p: V3| {
        let d = p - frame.origin;
        d.dot(v).atan2(d.dot(u))
    };
    let start = ang(a);
    let end = ang(b);
    let mut sweep = match way {
        ArcDir::Forward => end - start,
        ArcDir::Reverse => start - end,
    };
    while sweep <= 1e-9 {
        sweep += TAU;
    }
    while sweep > TAU + 1e-9 {
        sweep -= TAU;
    }
    let mut steps = 2_usize;
    while steps < 32 && f64::from(u32::try_from(steps).unwrap_or(32)) * (TAU / 24.0) < sweep {
        steps += 1;
    }
    let dir = match way {
        ArcDir::Forward => 1.0,
        ArcDir::Reverse => -1.0,
    };
    let step_ang = dir * sweep / f64::from(u32::try_from(steps).unwrap_or(1));
    let (ds, dc) = step_ang.sin_cos();
    let (mut s, mut c) = start.sin_cos();
    let ur = u * radius;
    let vr = v * radius;
    let mut out = Vec::with_capacity(steps + 1);
    for _ in 0..=steps {
        out.push(frame.origin + ur * c + vr * s);
        let nc = c * dc - s * ds;
        let ns = s * dc + c * ds;
        c = nc;
        s = ns;
    }
    out
}

pub(super) fn push_uv_sphere(skin: &mut Skin, center: V3, radius: f64) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let stacks = 10_usize;
    let slices = 16_usize;
    let (st, sl) = sphere_tables();
    let base = skin.points.len();
    skin.points.reserve((stacks + 1) * slices);
    for &(cp, sp) in st {
        let rc = radius * cp;
        let rz = radius * sp;
        for &(ct, st_sin) in sl {
            skin.points.push(center + V3::new(rc * ct, rc * st_sin, rz));
        }
    }
    skin.faces.reserve(stacks * slices * 2);
    skin.on.reserve(stacks * slices * 2);
    for i in 0..stacks {
        for j in 0..slices {
            let jn = (j + 1) % slices;
            let a = base + i * slices + j;
            let b = base + i * slices + jn;
            let c = base + (i + 1) * slices + jn;
            let d = base + (i + 1) * slices + j;
            skin.faces.push([a, b, c]);
            skin.on.push(0);
            skin.faces.push([a, c, d]);
            skin.on.push(0);
        }
    }
}

pub(super) fn push_uv_torus(skin: &mut Skin, frame: Frame, major: f64, minor: f64) {
    if !major.is_finite() || !minor.is_finite() || major <= 0.0 || minor <= 0.0 {
        return;
    }
    let u_ax = frame.ref_dir.unit();
    let v_ax = frame.axis.cross(u_ax).unit();
    let w_ax = frame.axis.unit();
    let seg_u = 20_usize;
    let seg_v = 12_usize;
    let (ut, vt) = torus_tables();
    let base = skin.points.len();
    skin.points.reserve(seg_u * seg_v);
    for &(cu, su) in ut {
        let radial = u_ax * cu + v_ax * su;
        let tube_center = frame.origin + radial * major;
        for &(cv, sv) in vt {
            skin.points
                .push(tube_center + radial * (minor * cv) + w_ax * (minor * sv));
        }
    }
    skin.faces.reserve(seg_u * seg_v * 2);
    skin.on.reserve(seg_u * seg_v * 2);
    for i in 0..seg_u {
        let i_n = (i + 1) % seg_u;
        for j in 0..seg_v {
            let j_n = (j + 1) % seg_v;
            let a = base + i * seg_v + j;
            let b = base + i_n * seg_v + j;
            let c = base + i_n * seg_v + j_n;
            let d = base + i * seg_v + j_n;
            skin.faces.push([a, b, c]);
            skin.on.push(0);
            skin.faces.push([a, c, d]);
            skin.on.push(0);
        }
    }
}

pub(super) fn push_cone_or_band(skin: &mut Skin, loops: &[Vec<V3>]) -> bool {
    if loops.len() != 2 {
        return false;
    }
    let (Some(a), Some(b)) = (loops.first(), loops.get(1)) else {
        return false;
    };
    if a.len() == 1 && b.len() >= 3 {
        let apex = skin.points.len();
        skin.points.extend(a.iter().copied());
        let base = skin.points.len();
        skin.points.extend(b.iter().copied());
        let n = b.len();
        skin.faces.reserve(n);
        skin.on.reserve(n);
        for i in 0..n {
            skin.faces.push([apex, base + i, base + (i + 1) % n]);
            skin.on.push(0);
        }
        return true;
    }
    if b.len() == 1 && a.len() >= 3 {
        let apex = skin.points.len();
        skin.points.extend(b.iter().copied());
        let base = skin.points.len();
        skin.points.extend(a.iter().copied());
        let n = a.len();
        skin.faces.reserve(n);
        skin.on.reserve(n);
        for i in 0..n {
            skin.faces.push([apex, base + (i + 1) % n, base + i]);
            skin.on.push(0);
        }
        return true;
    }
    if a.len() == b.len() && a.len() >= 3 {
        let base_a = skin.points.len();
        skin.points.extend(a.iter().copied());
        let base_b = skin.points.len();
        skin.points.extend(b.iter().copied());
        let n = a.len();
        skin.faces.reserve(n * 2);
        skin.on.reserve(n * 2);
        for i in 0..n {
            let j = (i + 1) % n;
            skin.faces.push([base_a + i, base_a + j, base_b + j]);
            skin.on.push(0);
            skin.faces.push([base_a + i, base_b + j, base_b + i]);
            skin.on.push(0);
        }
        return true;
    }
    false
}
