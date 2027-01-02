use std::collections::BTreeMap;

use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::model::{StepDocument, StepEntity};
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv, strip_parens};
use crate::mcad::step::units::StepUnits;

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
    pub(crate) fn ortho_up(self) -> V3 {
        self.axis.cross(self.side).unit()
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
    units: StepUnits,
    points: BTreeMap<u64, V3>,
    dirs: BTreeMap<u64, V3>,
    frames: BTreeMap<u64, Frame3>,
    coords: BTreeMap<u64, Vec<V3>>,
}

impl<'a> Env<'a> {
    pub(crate) fn new(doc: &'a StepDocument) -> Self {
        Self {
            doc,
            units: StepUnits::default(),
            points: BTreeMap::new(),
            dirs: BTreeMap::new(),
            frames: BTreeMap::new(),
            coords: BTreeMap::new(),
        }
    }

    pub(crate) fn set_units(&mut self, units: StepUnits) {
        self.units = units;
    }

    pub(crate) fn length_scale(&self) -> f64 {
        self.units.length_to_mm
    }

    pub(crate) fn angle_scale(&self) -> f64 {
        self.units.angle_to_rad
    }

    pub(crate) fn entity(&self, id: u64) -> Option<&'a StepEntity> {
        self.doc.entities.get(&id)
    }

    pub(crate) fn point_2d(&mut self, id: u64) -> Option<(f64, f64)> {
        let ent = self.entity(id)?;
        if ent.name != "CARTESIAN_POINT" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let inner = strip_parens(fields.get(1)?)?;
        let parts = split_top_level_csv(inner).ok()?;
        if parts.len() < 2 {
            return None;
        }
        let u = parse_finite_f64(parts.first()?, "step.read.pt2.u").ok()?;
        let v = parse_finite_f64(parts.get(1)?, "step.read.pt2.v").ok()?;
        Some((u, v))
    }

    pub(crate) fn dir_2d(&mut self, id: u64) -> Option<(f64, f64)> {
        let ent = self.entity(id)?;
        if ent.name != "DIRECTION" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let inner = strip_parens(fields.get(1)?)?;
        let parts = split_top_level_csv(inner).ok()?;
        if parts.len() < 2 {
            return None;
        }
        let u = parse_finite_f64(parts.first()?, "step.read.dir2.u").ok()?;
        let v = parse_finite_f64(parts.get(1)?, "step.read.dir2.v").ok()?;
        let len = u.hypot(v);
        if len > 1e-12 { Some((u / len, v / len)) } else { None }
    }

    pub(crate) fn point_raw(&mut self, id: u64) -> Option<V3> {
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

    pub(crate) fn point(&mut self, id: u64) -> Option<V3> {
        Some(self.point_raw(id)? * self.units.length_to_mm)
    }

    pub(crate) fn vertex(&mut self, id: u64) -> Option<V3> {
        let ent = self.entity(id)?;
        if ent.name != "VERTEX_POINT" {
            return self.point(id);
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let pt_id = parse_entity_ref(fields.get(1)?)?;
        self.point(pt_id)
    }

    pub(crate) fn dir(&mut self, id: u64) -> Option<V3> {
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

    pub(crate) fn frame_scaled(&mut self, id: u64, scale: f64) -> Option<Frame3> {
        let f = if let Some(&cached) = self.frames.get(&id) {
            cached
        } else {
            let ent = self.entity(id)?;
            if ent.name != "AXIS2_PLACEMENT_3D" {
                return None;
            }
            let fields = split_top_level_csv(&ent.args).ok()?;
            let origin = self.point_raw(parse_entity_ref(fields.get(1)?)?)?;
            let axis = fields
                .get(2)
                .and_then(|s| parse_entity_ref(s))
                .and_then(|d| self.dir(d))
                .unwrap_or(V3::Z);
            let ref_dir = fields
                .get(3)
                .and_then(|s| parse_entity_ref(s))
                .and_then(|d| self.dir(d));
            let built = ortho_frame(origin, axis, ref_dir);
            let _ = self.frames.insert(id, built);
            built
        };
        Some(Frame3 { origin: f.origin * scale, axis: f.axis, side: f.side })
    }

    pub(crate) fn frame(&mut self, id: u64) -> Option<Frame3> {
        self.frame_scaled(id, self.units.length_to_mm)
    }

    pub(crate) fn coords_list(&mut self, id: u64) -> Option<Vec<V3>> {
        if let Some(cached) = self.coords.get(&id) {
            let ls = self.units.length_to_mm;
            return Some(cached.iter().map(|&p| p * ls).collect());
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
        let ls = self.units.length_to_mm;
        Some(pts.into_iter().map(|p| p * ls).collect())
    }
}
