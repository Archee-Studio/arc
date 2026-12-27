use std::collections::HashSet;
use std::f64::consts::TAU;

use arc_design::{Node, Value};
use arc_solid::{Body, Box3, V3};

use super::Piece;
use crate::camera::Camera;
use crate::flat::{Box2, P2};
use crate::sheet::detail::{flowing, lost, spot};
use crate::sight::Plane;

const FACETS: u32 = 128;
const ROOM: f64 = 1.35;
const HALF_PAD: f64 = 2.0;
const HALF_SPAN: f64 = 0.5;

pub(in crate::sheet) fn matches_prefix(path: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return false;
    }
    let clean = |s: &str| {
        s.split('.')
            .map(|seg| seg.split('#').next().unwrap_or(seg))
            .collect::<Vec<_>>()
            .join(".")
    };
    let clean_path = clean(path);
    let clean_prefix = clean(prefix);
    clean_path == clean_prefix
        || clean_path
            .strip_prefix(&clean_prefix)
            .is_some_and(|rest| rest.starts_with('.'))
}

fn wave(middle: P2, wide: f64, high: f64) -> Vec<P2> {
    (0..FACETS)
        .map(|step| {
            let turn = TAU * f64::from(step) / f64::from(FACETS);
            let ripple = 0.036 * 3.0f64.mul_add(turn, 0.6).cos()
                + 0.020 * 7.0f64.mul_add(turn, 1.3).sin()
                + 0.010 * 11.0f64.mul_add(turn, 2.1).cos();
            let swell = 1.0 + ripple;
            middle.shift(wide * swell * turn.cos(), high * swell * turn.sin())
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet) enum Half {
    Left,
    Right,
    Top,
    Bottom,
}

fn half_corners(bounds: Box2, half: Half, span: f64, pad: f64) -> Vec<P2> {
    let w = bounds.high.x - bounds.low.x;
    let h = bounds.high.y - bounds.low.y;
    let lo_x = bounds.low.x - pad;
    let hi_x = bounds.high.x + pad;
    let lo_y = bounds.low.y - pad;
    let hi_y = bounds.high.y + pad;
    match half {
        Half::Right => {
            let cut = w.mul_add(-span, bounds.high.x);
            vec![
                P2::new(cut, lo_y),
                P2::new(hi_x, lo_y),
                P2::new(hi_x, hi_y),
                P2::new(cut, hi_y),
            ]
        }
        Half::Left => {
            let cut = w.mul_add(span, bounds.low.x);
            vec![
                P2::new(lo_x, lo_y),
                P2::new(cut, lo_y),
                P2::new(cut, hi_y),
                P2::new(lo_x, hi_y),
            ]
        }
        Half::Top => {
            let cut = h.mul_add(-span, bounds.high.y);
            vec![
                P2::new(lo_x, cut),
                P2::new(hi_x, cut),
                P2::new(hi_x, hi_y),
                P2::new(lo_x, hi_y),
            ]
        }
        Half::Bottom => {
            let cut = h.mul_add(span, bounds.low.y);
            vec![
                P2::new(lo_x, lo_y),
                P2::new(hi_x, lo_y),
                P2::new(hi_x, cut),
                P2::new(lo_x, cut),
            ]
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(in crate::sheet) enum Mode {
    #[default]
    Section,
    Exterior,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::sheet) struct Spot {
    pub(in crate::sheet) around: Box3,
    pub(in crate::sheet) path: String,
    pub(in crate::sheet) view: Option<String>,
    pub(in crate::sheet) margin: Option<f64>,
    pub(in crate::sheet) named: bool,
    mode: Mode,
    half: Option<Half>,
    span: Option<f64>,
    pad: Option<f64>,
    at: Option<f64>,
    r: Option<f64>,
    outline: Vec<P2>,
    exclude: Vec<String>,
    slice: Vec<String>,
    ring: Vec<P2>,
    veil: Vec<Body>,
}

impl Spot {
    pub(in crate::sheet) const fn mode(&self) -> Mode {
        self.mode
    }

    pub(in crate::sheet) const fn ringed_spot(&self) -> bool {
        !self.ring.is_empty()
    }

    pub(in crate::sheet) const fn polygon(&self) -> bool {
        !self.outline.is_empty() || self.half.is_some()
    }

    pub(in crate::sheet) fn excludes(&self, path: &str) -> bool {
        self.exclude
            .iter()
            .any(|prefix| matches_prefix(path, prefix))
    }

    pub(in crate::sheet) fn slices(&self, path: &str) -> bool {
        self.slice.iter().any(|prefix| matches_prefix(path, prefix))
    }

    pub(in crate::sheet) fn ringed(
        body: (Box3, String),
        view: String,
        (ring, veil): (Vec<P2>, Vec<Body>),
    ) -> Self {
        Self {
            around: body.0,
            path: body.1,
            view: Some(view),
            margin: None,
            named: false,
            mode: Mode::Section,
            half: None,
            span: None,
            pad: None,
            at: None,
            r: None,
            outline: Vec::new(),
            exclude: Vec::new(),
            slice: Vec::new(),
            ring,
            veil,
        }
    }

    pub(in crate::sheet) fn boxed(around: Box3, view: &str, camera: &Camera, room: f64) -> Self {
        let (a, b) = (camera.flat(around.low), camera.flat(around.high));
        let half = P2::new((a.x - b.x).abs() / 2.0, (a.y - b.y).abs() / 2.0);
        let wide = (room - 1.0) * half.x.min(half.y);
        let (x, y) = (half.x + wide, half.y + wide);
        let edge = [
            (-1.0, -1.0),
            (-0.3, -1.06),
            (0.4, -0.97),
            (1.0, -1.0),
            (1.02, 0.1),
        ];
        let back = [
            (1.0, 1.0),
            (0.3, 1.06),
            (-0.4, 0.97),
            (-1.0, 1.0),
            (-1.02, -0.1),
        ];
        let outline = edge.into_iter().chain(back);
        Self {
            around,
            path: String::new(),
            view: Some(view.to_owned()),
            margin: None,
            named: false,
            mode: Mode::Section,
            half: None,
            span: None,
            pad: None,
            at: None,
            r: None,
            outline: outline.map(|(u, v)| P2::new(u * x, v * y)).collect(),
            exclude: Vec::new(),
            slice: Vec::new(),
            ring: Vec::new(),
            veil: Vec::new(),
        }
    }

    pub(in crate::sheet) fn shows(&self, name: &str) -> bool {
        self.view.as_deref().map_or_else(
            || match self.mode {
                Mode::Section => {
                    matches!(name, "front" | "section") || name.starts_with("section ")
                }
                Mode::Exterior => name.starts_with("section"),
            },
            |view| view == name,
        )
    }

    pub(in crate::sheet) fn seen(&self, camera: &Camera) -> Box3 {
        let Some(window) = Box2::around(self.piece(camera, 0.0).ring) else {
            return self.around;
        };
        let at = self.around.middle();
        let middle = camera.flat(at);
        let lift = |p: P2| at + camera.right * (p.x - middle.x) + camera.up * (p.y - middle.y);
        let deep = |p: V3| camera.toward * (p - at).dot(camera.toward);
        let ends = [self.around.low, self.around.high];
        let spots = ends.iter().flat_map(|end| {
            let deep = deep(*end);
            [window.low, window.high].map(|p| lift(p) + deep)
        });
        Box3::around(spots).unwrap_or(self.around)
    }

    pub(in crate::sheet) fn piece(&self, camera: &Camera, deep: f64) -> Piece {
        let (low, high) = (camera.flat(self.around.low), camera.flat(self.around.high));
        let half = |a: f64, b: f64| self.r.unwrap_or((a - b).abs() / 2.0 * ROOM + 1.0);
        let at = self.around.middle();
        let plane_at = self.at.map_or(at, |shift| at + camera.toward * shift);
        let (wide, tall) = (half(high.x, low.x), half(high.y, low.y));
        let plane = Some(Plane {
            at: plane_at,
            toward: camera.toward,
        });
        if !self.ring.is_empty() {
            return Piece::ringed(
                plane,
                self.ring.clone(),
                Box2::around(self.ring.iter().copied()),
                self.veil.clone(),
                *camera,
                self.exclude.clone(),
            );
        }
        if !self.outline.is_empty() {
            let middle = camera.flat(at);
            let corners: Vec<P2> = self
                .outline
                .iter()
                .map(|p| middle.shift(p.x, p.y))
                .collect();
            let ring = flowing(&corners);
            let reach = Box2::around(ring.iter().copied());
            return Piece::with_corners(
                plane,
                ring,
                corners,
                reach,
                *camera,
                self.exclude.clone(),
                self.path.clone(),
            );
        }
        if let Some(half) = self.half
            && let Some(bounds) = Box2::around(self.around.corners().map(|p| camera.flat(p)))
        {
            let corners = half_corners(
                bounds,
                half,
                self.span.unwrap_or(HALF_SPAN),
                self.pad.unwrap_or(HALF_PAD).max(0.0),
            );
            let ring = corners.clone();
            let reach = Box2::around(ring.iter().copied());
            return Piece::with_corners(
                plane,
                ring,
                corners,
                reach,
                *camera,
                self.exclude.clone(),
                self.path.clone(),
            );
        }
        let ring = wave(
            camera.flat(at),
            wide.max(deep * tall),
            tall.max(deep * wide),
        );
        Piece::with_exclude(plane, ring, 0.0, *camera, self.exclude.clone())
    }
}

fn corners(value: &Value) -> Result<Vec<P2>, String> {
    let Some(outline) = value.field("outline") else {
        return Ok(Vec::new());
    };
    let place = |item: &Value| match item {
        Value::List(pair) => match pair.as_slice() {
            [x, y] => Some(P2::new(x.number()?.base, y.number()?.base)),
            _ => None,
        },
        _ => None,
    };
    let found: Option<Vec<P2>> = match outline {
        Value::List(items) => items.iter().map(place).collect(),
        _ => None,
    };
    found.filter(|found| found.len() > 2).ok_or_else(|| {
        "the `outline` of cad.open is three or more places [right, up] on the view, from the middle of the solid: [[-40 mm, -20 mm], [60 mm, -20 mm], [0 mm, 50 mm]]".to_owned()
    })
}

fn owner_rel<'a>(root: &Node, owner: &'a Node) -> &'a str {
    if owner.path == root.path {
        return "";
    }
    owner
        .path
        .strip_prefix(root.path.as_str())
        .map_or("", |rest| rest.trim_start_matches('.'))
}

fn strip_copies(raw: &str) -> String {
    raw.split('.')
        .filter_map(|step| step.split('#').next())
        .filter(|step| !step.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

fn resolve_target(root: &Node, owner: &Node, raw: &str) -> Result<(Box3, String), String> {
    let rel = owner_rel(root, owner);
    let full = if rel.is_empty() {
        raw.to_owned()
    } else {
        format!("{rel}.{raw}")
    };
    if let Some(around) = spot(root, &full) {
        return Ok((around, full));
    }
    if !rel.is_empty()
        && let Some(around) = spot(root, raw)
    {
        return Ok((around, raw.to_owned()));
    }
    Err(lost(owner, raw))
}

fn paths(root: &Node, owner: &Node, value: &Value, name: &str) -> Vec<String> {
    let rel = owner_rel(root, owner);
    let prefix = |item: &str| {
        let joined = strip_copies(item);
        if joined.is_empty() {
            return String::new();
        }
        if rel.is_empty() {
            return format!("{}.{}", root.path, joined);
        }
        let candidate = format!("{rel}.{joined}");
        if spot(root, &candidate).is_some() || spot(root, &joined).is_none() {
            format!("{}.{candidate}", root.path)
        } else {
            format!("{}.{joined}", root.path)
        }
    };
    let items: Vec<String> = match value.field(name) {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).map(prefix).collect(),
        Some(one) => one.text().map(prefix).into_iter().collect(),
        None => Vec::new(),
    };
    items.into_iter().filter(|s| !s.is_empty()).collect()
}

fn one(root: &Node, owner: &Node, value: &Value) -> Result<Spot, String> {
    let named = value.text();
    let path = named.or_else(|| value.field("of").and_then(Value::text)).ok_or(
        "cad.open names the solid to lay open, such as \"bore\", { of = \"bore\", view = \"left\" }, or { of = \"bore\", r = 15 mm }",
    )?;
    let (around, qualified) = resolve_target(root, owner, path)
        .map_err(|fix| format!("cad.open asks for `{path}`, which is not here; {fix}"))?;
    let size = |name: &str| {
        value
            .field(name)
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|v| v.is_finite())
    };
    let mode = match value.field("mode").and_then(Value::text) {
        None | Some("section") => Mode::Section,
        Some("exterior") => Mode::Exterior,
        Some(other) => {
            return Err(format!(
                "cad.open `mode` knows no \"{other}\"; use \"section\" or \"exterior\""
            ));
        }
    };
    let half = match value.field("half").and_then(Value::text) {
        None => None,
        Some("left") => Some(Half::Left),
        Some("right") => Some(Half::Right),
        Some("top") => Some(Half::Top),
        Some("bottom") => Some(Half::Bottom),
        Some(other) => {
            return Err(format!(
                "cad.open `half` knows no \"{other}\"; use \"left\", \"right\", \"top\", or \"bottom\""
            ));
        }
    };
    let span = match value.field("span") {
        None => None,
        Some(raw) => {
            if half.is_none() {
                return Err(
                    "cad.open `span` requires `half` (\"left\", \"right\", \"top\", or \"bottom\")"
                        .to_owned(),
                );
            }
            let number = raw
                .number()
                .filter(|q| q.dims == [0; 5] && q.base.is_finite())
                .map(|q| q.base)
                .filter(|v| *v > 0.0 && *v < 1.0)
                .ok_or_else(|| {
                    "cad.open `span` is a unitless fraction strictly between 0 and 1, such as 0.2"
                        .to_owned()
                })?;
            Some(number)
        }
    };
    let bare = strip_copies(&qualified);
    Ok(Spot {
        around,
        path: format!("{}.{}", root.path, bare),
        view: value.field("view").and_then(Value::text).map(str::to_owned),
        margin: size("margin"),
        named: named.is_some() || value.field("margin").is_some(),
        mode,
        half,
        span,
        pad: size("pad"),
        at: size("at"),
        ring: Vec::new(),
        veil: Vec::new(),
        r: size("r"),
        outline: corners(value)?,
        exclude: paths(root, owner, value, "exclude"),
        slice: paths(root, owner, value, "slice"),
    })
}

pub(in crate::sheet) fn broken(root: &Node) -> (Vec<Spot>, Vec<String>) {
    if matches!(root.hint("cad", "open"), Some(Value::Flag(false))) {
        return (Vec::new(), Vec::new());
    }
    let mut out: Vec<Spot> = Vec::new();
    let mut wrong: Vec<String> = Vec::new();
    let mut root_keys: HashSet<(String, Option<String>)> = HashSet::new();
    let mut desc_keys: HashSet<(String, Option<String>, Mode)> = HashSet::new();
    for owner in root.walk() {
        let asked = match owner.hint("cad", "open") {
            Some(Value::List(items)) => items.as_slice(),
            None | Some(Value::Flag(_)) => continue,
            Some(one) => std::slice::from_ref(one),
        };
        let is_root = owner.path == root.path;
        for value in asked {
            match one(root, owner, value) {
                Ok(item) => {
                    let target_key = (item.path.clone(), item.view.clone());
                    if is_root {
                        root_keys.insert(target_key);
                        out.push(item);
                    } else if !root_keys.contains(&target_key)
                        && desc_keys.insert((item.path.clone(), item.view.clone(), item.mode))
                    {
                        out.push(item);
                    }
                }
                Err(message) => wrong.push(message),
            }
        }
    }
    (out, wrong)
}

#[cfg(test)]
#[path = "spot.test.rs"]
mod tests;
