use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::model::{StepDocument, StepEntity};
use crate::mcad::step::parse::{
    parse_entity_ref, split_top_level_csv, strip_parens,
};

const CIRCLE_SEGMENTS: usize = 32;
const PT_MERGE_QUANT: f64 = 1e6;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepSurfaceCounts {
    pub plane: usize,
    pub cylinder: usize,
    pub cone: usize,
    pub sphere: usize,
    pub torus: usize,
    pub other: usize,
}

impl StepSurfaceCounts {
    pub(crate) fn add_assign(&mut self, other: Self) {
        self.plane = self.plane.saturating_add(other.plane);
        self.cylinder = self.cylinder.saturating_add(other.cylinder);
        self.cone = self.cone.saturating_add(other.cone);
        self.sphere = self.sphere.saturating_add(other.sphere);
        self.torus = self.torus.saturating_add(other.torus);
        self.other = self.other.saturating_add(other.other);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Frame3 {
    pub(crate) origin: V3,
    pub(crate) axis: V3,
    pub(crate) side: V3,
}

impl Frame3 {
    fn ortho_up(self) -> V3 {
        self.axis.cross(self.side).unit()
    }

    pub(crate) fn map_point(self, target: Self, p: V3) -> V3 {
        let d = p - self.origin;
        let local = V3::new(d.dot(self.side), d.dot(self.ortho_up()), d.dot(self.axis));
        target.origin + target.side * local.x + target.ortho_up() * local.y + target.axis * local.z
    }
}

pub(crate) fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_str = false;
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            out.push(ch);
            if in_str {
                if chars.peek().copied() == Some('\'') {
                    if let Some(esc) = chars.next() {
                        out.push(esc);
                    }
                } else {
                    in_str = false;
                }
            } else {
                in_str = true;
            }
        } else if !in_str && ch == '/' && chars.peek().copied() == Some('*') {
            let _ = chars.next();
            let mut prev = '\0';
            for inner in chars.by_ref() {
                if prev == '*' && inner == '/' {
                    break;
                }
                prev = inner;
            }
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        ".T." => Some(true),
        ".F." => Some(false),
        _ => None,
    }
}

pub(crate) fn parse_triple(raw: &str, ctx: &'static str) -> Result<V3, StepError> {
    let inner = strip_parens(raw)
        .ok_or_else(|| StepError::MalformedStep { reason: format!("expected tuple in {ctx}") })?;
    let parts = split_top_level_csv(inner)?;
    if parts.len() < 3 {
        return Err(StepError::MalformedStep { reason: format!("expected 3 numbers in {ctx}") });
    }
    let x = parse_finite_f64(parts.first().map_or("", String::as_str), ctx)?;
    let y = parse_finite_f64(parts.get(1).map_or("", String::as_str), ctx)?;
    let z = parse_finite_f64(parts.get(2).map_or("", String::as_str), ctx)?;
    Ok(V3::new(x, y, z))
}

pub(crate) fn parse_ref_list(raw: &str) -> Result<Vec<u64>, StepError> {
    let inner = strip_parens(raw)
        .ok_or_else(|| StepError::MalformedStep { reason: format!("expected ref list: {raw}") })?;
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in split_top_level_csv(trimmed)? {
        if let Some(id) = parse_entity_ref(&item) {
            out.push(id);
        }
    }
    Ok(out)
}

pub(crate) fn parse_usize_list(raw: &str) -> Result<Vec<usize>, StepError> {
    let inner = strip_parens(raw)
        .ok_or_else(|| StepError::MalformedStep { reason: format!("expected index list: {raw}") })?;
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in split_top_level_csv(trimmed)? {
        let val = item
            .trim()
            .parse::<usize>()
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        out.push(val);
    }
    Ok(out)
}

fn pt_quant(p: V3) -> (i64, i64, i64) {
    let q = |v: f64| {
        let s = (v * PT_MERGE_QUANT).round();
        if !s.is_finite() {
            return 0_i64;
        }
        format!("{:.0}", s.clamp(-9.0e15, 9.0e15))
            .parse::<i64>()
            .unwrap_or(0)
    };
    (q(p.x), q(p.y), q(p.z))
}

fn ortho_frame(origin: V3, axis: V3, ref_dir: Option<V3>) -> Frame3 {
    let ax = if axis.size() > 1e-12 { axis.unit() } else { V3::Z };
    let side = ref_dir
        .map(|r| r - ax * r.dot(ax))
        .filter(|v| v.size() > 1e-9)
        .map_or_else(|| ax.normal(), V3::unit);
    Frame3 {
        origin,
        axis: ax,
        side,
    }
}

pub(crate) struct Pool {
    pub(crate) points: Vec<V3>,
    map: BTreeMap<(i64, i64, i64), usize>,
}

impl Pool {
    pub(crate) fn new() -> Self {
        Self {
            points: Vec::new(),
            map: BTreeMap::new(),
        }
    }

    pub(crate) fn intern(&mut self, p: V3) -> usize {
        let key = pt_quant(p);
        if let Some(&id) = self.map.get(&key) {
            return id;
        }
        let id = self.points.len() + 1;
        self.points.push(p);
        let _ = self.map.insert(key, id);
        id
    }

    pub(crate) fn get(&self, idx1: usize) -> V3 {
        self.points
            .get(idx1.saturating_sub(1))
            .copied()
            .unwrap_or_default()
    }
}

pub(crate) struct Env<'a> {
    pub(crate) doc: &'a StepDocument,
    points: BTreeMap<u64, V3>,
    dirs: BTreeMap<u64, V3>,
    frames: BTreeMap<u64, Frame3>,
    coords: BTreeMap<u64, Vec<V3>>,
}

impl<'a> Env<'a> {
    pub(crate) fn new(doc: &'a StepDocument) -> Self {
        Self {
            doc,
            points: BTreeMap::new(),
            dirs: BTreeMap::new(),
            frames: BTreeMap::new(),
            coords: BTreeMap::new(),
        }
    }

    pub(crate) fn entity(&self, id: u64) -> Option<&'a StepEntity> {
        self.doc.entities.get(&id)
    }

    pub(crate) fn point(&mut self, id: u64) -> Option<V3> {
        if let Some(&p) = self.points.get(&id) {
            return Some(p);
        }
        let ent = self.entity(id)?;
        if ent.name != "CARTESIAN_POINT" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let p = parse_triple(fields.get(1)?, "step.read.pt").ok()?;
        let _ = self.points.insert(id, p);
        Some(p)
    }

    fn vertex(&mut self, id: u64) -> Option<V3> {
        let ent = self.entity(id)?;
        if ent.name != "VERTEX_POINT" {
            return self.point(id);
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let pt_id = parse_entity_ref(fields.get(1)?)?;
        self.point(pt_id)
    }

    fn dir(&mut self, id: u64) -> Option<V3> {
        if let Some(&d) = self.dirs.get(&id) {
            return Some(d);
        }
        let ent = self.entity(id)?;
        if ent.name != "DIRECTION" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let raw = parse_triple(fields.get(1)?, "step.read.dir").ok()?;
        let d = if raw.size() > 1e-12 { raw.unit() } else { V3::Z };
        let _ = self.dirs.insert(id, d);
        Some(d)
    }

    pub(crate) fn frame(&mut self, id: u64) -> Option<Frame3> {
        if let Some(&f) = self.frames.get(&id) {
            return Some(f);
        }
        let ent = self.entity(id)?;
        if ent.name != "AXIS2_PLACEMENT_3D" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let origin = self.point(parse_entity_ref(fields.get(1)?)?)?;
        let axis = fields
            .get(2)
            .and_then(|s| parse_entity_ref(s))
            .and_then(|d| self.dir(d))
            .unwrap_or(V3::Z);
        let ref_dir = fields
            .get(3)
            .and_then(|s| parse_entity_ref(s))
            .and_then(|d| self.dir(d));
        let f = ortho_frame(origin, axis, ref_dir);
        let _ = self.frames.insert(id, f);
        Some(f)
    }

    fn curve_3d(&self, id: u64) -> Option<u64> {
        let mut cur = id;
        for _ in 0..8 {
            let ent = self.entity(cur)?;
            match ent.name.as_str() {
                "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => {
                    let fields = split_top_level_csv(&ent.args).ok()?;
                    cur = parse_entity_ref(fields.get(1)?)?;
                }
                _ => return Some(cur),
            }
        }
        Some(cur)
    }

    pub(crate) fn surface(&mut self, id: u64, counts: &mut StepSurfaceCounts) -> Option<Surface> {
        let ent = self.entity(id)?;
        let fields = split_top_level_csv(&ent.args).ok()?;
        let f = self.frame(parse_entity_ref(fields.get(1)?)?)?;
        match ent.name.as_str() {
            "PLANE" => {
                counts.plane = counts.plane.saturating_add(1);
                Some(Surface::Plane { at: f.origin, normal: f.axis })
            }
            "CYLINDRICAL_SURFACE" => {
                counts.cylinder = counts.cylinder.saturating_add(1);
                let radius = parse_finite_f64(fields.get(2)?, "step.read.cyl.r").ok()?;
                Some(Surface::Cylinder { at: f.origin, axis: f.axis, radius })
            }
            "CONICAL_SURFACE" => {
                counts.cone = counts.cone.saturating_add(1);
                let radius = parse_finite_f64(fields.get(2)?, "step.read.cone.r").ok()?;
                let semi = parse_finite_f64(fields.get(3)?, "step.read.cone.a").ok()?;
                Some(Surface::Cone { at: f.origin, axis: f.axis, radius, slope: semi.tan() })
            }
            "SPHERICAL_SURFACE" => {
                counts.sphere = counts.sphere.saturating_add(1);
                let radius = parse_finite_f64(fields.get(2)?, "step.read.sph.r").ok()?;
                Some(Surface::Sphere { at: f.origin, radius })
            }
            "TOROIDAL_SURFACE" => {
                counts.torus = counts.torus.saturating_add(1);
                let major = parse_finite_f64(fields.get(2)?, "step.read.tor.maj").ok()?;
                let minor = parse_finite_f64(fields.get(3)?, "step.read.tor.min").ok()?;
                Some(Surface::Torus { at: f.origin, axis: f.axis, major, minor })
            }
            _ => {
                counts.other = counts.other.saturating_add(1);
                None
            }
        }
    }

    fn sample_circle(&mut self, cid: u64, p0: V3, p1: V3, closed: bool, forward: bool) -> Option<Vec<V3>> {
        let ent = self.entity(cid)?;
        let fields = split_top_level_csv(&ent.args).ok()?;
        let f = self.frame(parse_entity_ref(fields.get(1)?)?)?;
        let radius = parse_finite_f64(fields.get(2)?, "step.read.circ.r").ok()?;
        let up = f.ortho_up();
        let point_at = |theta: f64| {
            let (st, ct) = theta.sin_cos();
            f.origin + f.side * (radius * ct) + up * (radius * st)
        };
        if closed {
            let step = TAU / u32::try_from(CIRCLE_SEGMENTS).map_or(32.0, f64::from);
            let sign = if forward { 1.0 } else { -1.0 };
            let mut out = Vec::with_capacity(CIRCLE_SEGMENTS + 1);
            for k in 0..=CIRCLE_SEGMENTS {
                let ku = u32::try_from(k).map_or(0.0, f64::from);
                out.push(point_at(ku * step * sign));
            }
            return Some(out);
        }
        let d0 = p0 - f.origin;
        let d1 = p1 - f.origin;
        let a0 = d0.dot(up).atan2(d0.dot(f.side));
        let a1 = d1.dot(up).atan2(d1.dot(f.side));
        let mut da = a1 - a0;
        if forward {
            while da <= 1e-9 {
                da += TAU;
            }
        } else {
            while da >= -1e-9 {
                da -= TAU;
            }
        }
        let mut steps = 2_u32;
        while steps < 64 && da.abs() / f64::from(steps) > TAU / 32.0 {
            steps = steps.saturating_add(1);
        }
        let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(2) + 1);
        out.push(p0);
        for k in 1..steps {
            let t = f64::from(k) / f64::from(steps);
            out.push(point_at(a0 + da * t));
        }
        out.push(p1);
        Some(out)
    }

    fn sample_cubic_span(a: V3, b: V3, c: V3, d: V3, depth: u8, out: &mut Vec<V3>) {
        let ch = d - a;
        let l2 = ch.dot(ch);
        let dev = |p: V3| if l2 <= 1e-24 { (p - a).size() } else { (p - (a + ch * ((p - a).dot(ch) / l2).clamp(0.0, 1.0))).size() };
        if depth >= 6 || dev(b).max(dev(c)) <= 1e-4 { out.push(d); return; }
        let (ab, bc, cd) = ((a + b) * 0.5, (b + c) * 0.5, (c + d) * 0.5);
        let (abc, bcd) = ((ab + bc) * 0.5, (bc + cd) * 0.5);
        let m = (abc + bcd) * 0.5;
        Self::sample_cubic_span(a, ab, abc, m, depth + 1, out);
        Self::sample_cubic_span(m, bcd, cd, d, depth + 1, out);
    }

    fn sample_bspline(&mut self, cid: u64, forward: bool) -> Option<Vec<V3>> {
        let ent = self.entity(cid)?;
        let fields = split_top_level_csv(&ent.args).ok()?;
        let refs = parse_ref_list(fields.get(2)?).ok()?;
        let pts: Vec<V3> = refs.into_iter().filter_map(|id| self.point(id)).collect();
        if pts.len() < 2 {
            return None;
        }
        let mut sampled = Vec::with_capacity(pts.len());
        if (pts.len() - 1) % 3 == 0 && pts.len() >= 4 {
            let mut k = 0_usize;
            while k + 3 < pts.len() {
                let (Some(&a), Some(&b), Some(&c), Some(&d)) =
                    (pts.get(k), pts.get(k + 1), pts.get(k + 2), pts.get(k + 3))
                else {
                    break;
                };
                if k == 0 {
                    sampled.push(a);
                }
                Self::sample_cubic_span(a, b, c, d, 0, &mut sampled);
                k += 3;
            }
        } else {
            sampled = pts;
        }
        if !forward {
            sampled.reverse();
        }
        Some(sampled)
    }

    pub(crate) fn sample_edge(&mut self, ec_id: u64, along: bool) -> Option<Vec<V3>> {
        let ent = self.entity(ec_id)?;
        if ent.name != "EDGE_CURVE" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let v0_id = parse_entity_ref(fields.get(1)?)?;
        let v1_id = parse_entity_ref(fields.get(2)?)?;
        let curve_id = self.curve_3d(parse_entity_ref(fields.get(3)?)?)?;
        let same_sense = fields.get(4).and_then(|s| parse_bool(s)).unwrap_or(true);
        let p0 = self.vertex(v0_id)?;
        let p1 = self.vertex(v1_id)?;
        let forward = along == same_sense;
        let (start, end) = if along { (p0, p1) } else { (p1, p0) };
        let curve = self.entity(curve_id)?;
        match curve.name.as_str() {
            "LINE" => Some(vec![start, end]),
            "CIRCLE" => self.sample_circle(curve_id, start, end, v0_id == v1_id, forward),
            "B_SPLINE_CURVE_WITH_KNOTS" | "RATIONAL_B_SPLINE_CURVE" => {
                self.sample_bspline(curve_id, forward)
            }
            _ => Some(vec![start, end]),
        }
    }

    pub(crate) fn coords_list(&mut self, id: u64) -> Option<Vec<V3>> {
        if let Some(cached) = self.coords.get(&id) {
            return Some(cached.clone());
        }
        let ent = self.entity(id)?;
        if ent.name != "COORDINATES_LIST" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let list_raw = fields.get(2).and_then(|s| strip_parens(s))?;
        let mut pts = Vec::new();
        for item in split_top_level_csv(list_raw).ok()? {
            pts.push(parse_triple(&item, "step.read.coords").ok()?);
        }
        let _ = self.coords.insert(id, pts.clone());
        Some(pts)
    }
}

const SPHERE_LAT: usize = 16;
const SPHERE_LON: usize = 24;
const TORUS_MAJ: usize = 24;
const TORUS_MIN: usize = 16;

pub(crate) fn sphere_tris(center: V3, radius: f64, outward: bool, pool: &mut Pool) -> Vec<[usize; 3]> {
    let south = pool.intern(center - V3::Z * radius);
    let mut rings = Vec::with_capacity(SPHERE_LAT.saturating_sub(1));
    let nlat = f64::from(u32::try_from(SPHERE_LAT).unwrap_or(2));
    let nlon = f64::from(u32::try_from(SPHERE_LON).unwrap_or(1));
    for i in 1..SPHERE_LAT {
        let (sl, cl) = (-PI * 0.5 + PI * f64::from(u32::try_from(i).unwrap_or(1)) / nlat).sin_cos();
        let mut ring = Vec::with_capacity(SPHERE_LON);
        for j in 0..SPHERE_LON {
            let (so, co) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / nlon).sin_cos();
            ring.push(pool.intern(center + V3::new(radius * cl * co, radius * cl * so, radius * sl)));
        }
        rings.push(ring);
    }
    let north = pool.intern(center + V3::Z * radius);
    let mut out = Vec::new();
    let push = |out: &mut Vec<[usize; 3]>, a: usize, b: usize, c: usize| {
        out.push(if outward { [a, b, c] } else { [a, c, b] });
    };
    if let Some(first) = rings.first() {
        for j in 0..SPHERE_LON {
            if let (Some(&a), Some(&b)) = (first.get(j), first.get((j + 1) % SPHERE_LON)) {
                push(&mut out, south, b, a);
            }
        }
    }
    for i in 0..rings.len().saturating_sub(1) {
        if let (Some(r0), Some(r1)) = (rings.get(i), rings.get(i + 1)) {
            for j in 0..SPHERE_LON {
                let j2 = (j + 1) % SPHERE_LON;
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (r0.get(j), r0.get(j2), r1.get(j2), r1.get(j)) {
                    push(&mut out, a, b, c);
                    push(&mut out, a, c, d);
                }
            }
        }
    }
    if let Some(last) = rings.last() {
        for j in 0..SPHERE_LON {
            if let (Some(&a), Some(&b)) = (last.get(j), last.get((j + 1) % SPHERE_LON)) {
                push(&mut out, a, b, north);
            }
        }
    }
    out
}

pub(crate) fn torus_tris(center: V3, axis: V3, major: f64, minor: f64, outward: bool, pool: &mut Pool) -> Vec<[usize; 3]> {
    let ax = if axis.size() > 1e-12 { axis.unit() } else { V3::Z };
    let ex = ax.normal();
    let ey = ax.cross(ex).unit();
    let nmaj = f64::from(u32::try_from(TORUS_MAJ).unwrap_or(1));
    let nmin = f64::from(u32::try_from(TORUS_MIN).unwrap_or(1));
    let mut grid = Vec::with_capacity(TORUS_MAJ);
    for i in 0..TORUS_MAJ {
        let (su, cu) = (TAU * f64::from(u32::try_from(i).unwrap_or(0)) / nmaj).sin_cos();
        let rad = ex * cu + ey * su;
        let mut ring = Vec::with_capacity(TORUS_MIN);
        for j in 0..TORUS_MIN {
            let (sv, cv) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / nmin).sin_cos();
            ring.push(pool.intern(center + rad * (major + minor * cv) + ax * (minor * sv)));
        }
        grid.push(ring);
    }
    let mut out = Vec::new();
    for i in 0..TORUS_MAJ {
        if let (Some(r0), Some(r1)) = (grid.get(i), grid.get((i + 1) % TORUS_MAJ)) {
            for j in 0..TORUS_MIN {
                let j2 = (j + 1) % TORUS_MIN;
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (r0.get(j), r1.get(j), r1.get(j2), r0.get(j2)) {
                    if outward { out.push([a, b, c]); out.push([a, c, d]); } else { out.push([a, c, b]); out.push([a, d, c]); }
                }
            }
        }
    }
    out
}
