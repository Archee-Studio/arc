use std::f64::consts::TAU;

use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Box3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::view::camera::Camera;
use crate::project::view::detail::{flowing, found, lost, spot};
use crate::project::view::open::Piece;
use crate::project::view::sight::Plane;

const FACETS: u32 = 128;
const ROOM: f64 = 1.35;
const HALF_PAD: f64 = 2.0;
const LONG: f64 = 2.5;
const BESIDE: f64 = 1.1;
const HALF_SPAN: f64 = 0.5;

pub(crate) fn matches_prefix(path: &str, prefix: &str) -> bool {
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
pub(crate) enum Half {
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Section,
    Exterior,
    Explode,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spot {
    pub(crate) around: Box3,
    pub(crate) also: Vec<(String, Box3)>,
    pub(crate) path: String,
    pub(crate) view: Option<String>,
    pub(crate) margin: Option<f64>,
    pub(crate) named: bool,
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
    pub(crate) const fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) const fn ringed_spot(&self) -> bool {
        !self.ring.is_empty()
    }

    pub(crate) const fn fresh(&self) -> bool {
        self.outline.is_empty()
            && self.half.is_none()
            && self.r.is_none()
            && self.ring.is_empty()
    }

    pub(crate) fn takes(&mut self, other: &Self) {
        self.also.push((other.path.clone(), other.around));
        self.also.extend(other.also.iter().cloned());
        self.exclude.extend(other.exclude.iter().cloned());
        self.slice.extend(other.slice.iter().cloned());
    }

    pub(crate) fn alike(&self, other: &Self) -> bool {
        self.fresh()
            && other.fresh()
            && self.mode == Mode::Section
            && other.mode == Mode::Section
            && self.view.is_some()
            && self.view == other.view
            && self.at == other.at
    }

    pub(crate) fn partial(&self, bodies: &[Body]) -> bool {
        !bodies.iter().any(|body| matches_prefix(&body.path, &self.path))
    }

    pub(crate) const fn polygon(&self) -> bool {
        !self.outline.is_empty() || self.half.is_some() || self.fresh()
    }

    pub(crate) fn excludes(&self, path: &str) -> bool {
        self.exclude
            .iter()
            .any(|prefix| matches_prefix(path, prefix))
    }

    pub(crate) fn slices(&self, path: &str) -> bool {
        self.slice.iter().any(|prefix| matches_prefix(path, prefix))
    }

    pub(crate) fn ringed(
        body: (Box3, String),
        view: String,
        (ring, veil): (Vec<P2>, Vec<Body>),
    ) -> Self {
        Self {
            around: body.0,
            also: Vec::new(),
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

    pub(crate) fn boxed(around: Box3, view: &str, camera: &Camera, room: f64) -> Self {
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
            also: Vec::new(),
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

    pub(crate) fn shows(&self, name: &str) -> bool {
        self.view.as_deref().map_or_else(
            || match self.mode {
                Mode::Section => {
                    matches!(name, "front" | "section") || name.starts_with("section ")
                }
                Mode::Exterior | Mode::Explode => name.starts_with("section"),
            },
            |view| view == name,
        )
    }

    pub(crate) fn piece(&self, camera: &Camera, deep: f64) -> Piece {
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
        if self.fresh() {
            let own = (self.path.clone(), self.around);
            let names: Vec<(String, Box3)> = std::iter::once(own).chain(self.also.clone()).collect();
            let flat = |area: &Box3| Box2::around(area.corners().map(|p| camera.flat(p)));
            return Piece::wanted(
                plane,
                names.iter().filter_map(|(_, area)| flat(area)).collect(),
                names,
                *camera,
                self.exclude.clone(),
            );
        }
        if self.r.is_none() && deep == 0.0 {
            let (w, t) = ((high.x - low.x).abs() / 2.0, (high.y - low.y).abs() / 2.0);
            if w.max(t) > LONG * w.min(t) {
                let corners = beside(camera.flat(at), (w, t));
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
        }
        let ring = wave(
            camera.flat(at),
            wide.max(deep * tall),
            tall.max(deep * wide),
        );
        Piece::with_exclude(plane, ring, 0.0, *camera, self.exclude.clone())
    }
}

fn beside(middle: P2, (w, t): (f64, f64)) -> Vec<P2> {
    let room = BESIDE * w.min(t);
    let spots = [
        (1.0, 0.0),
        (0.9, 0.8),
        (0.4, 1.0),
        (-0.3, 1.1),
        (-0.88, 0.75),
        (-1.0, 0.0),
        (-0.9, -0.8),
        (-0.4, -1.1),
        (0.35, -1.0),
        (0.88, -0.75),
    ];
    spots
        .into_iter()
        .map(|(x, y): (f64, f64)| {
            let (long, short) = if w > t { (x, y) } else { (y, x) };
            middle.shift(w.mul_add(long, room * long), t.mul_add(short, room * short))
        })
        .collect()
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

fn paths(root: &Node, value: &Value, name: &str) -> Vec<String> {
    let prefix = |item: &str| {
        let bare: Vec<&str> = item
            .split('.')
            .filter_map(|step| step.split('#').next())
            .filter(|step| !step.is_empty())
            .collect();
        if bare.is_empty() {
            String::new()
        } else {
            format!("{}.{}", root.path, bare.join("."))
        }
    };
    let items: Vec<String> = match value.field(name) {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).map(prefix).collect(),
        Some(one) => one.text().map(prefix).into_iter().collect(),
        None => Vec::new(),
    };
    items.into_iter().filter(|s| !s.is_empty()).collect()
}

fn whole(root: &Node, path: &str) -> String {
    let bare: Vec<&str> = path
        .split('.')
        .filter_map(|step| step.split('#').next())
        .collect();
    format!("{}.{}", root.path, bare.join("."))
}

fn copies(root: &Node, path: &str) -> Vec<Box3> {
    if path.rsplit('.').next().is_some_and(|step| step.contains('#')) {
        return Vec::new();
    }
    let count = found(root, path).map_or(0, |(node, _)| node.poses.len());
    (2..=count)
        .filter_map(|copy| spot(root, &format!("{path}#{copy}")))
        .collect()
}

fn one(root: &Node, value: &Value) -> Result<Spot, String> {
    let named = value.text();
    let listed: Vec<&str> = match value.field("of") {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).collect(),
        _ => Vec::new(),
    };
    let path = named
        .or_else(|| value.field("of").and_then(Value::text))
        .or_else(|| listed.first().copied())
        .ok_or(
        "cad.open names the solid to lay open, such as \"bore\", { of = \"bore\", view = \"left\" }, or { of = \"bore\", r = 15 mm }",
    )?;
    let around = spot(root, path).ok_or_else(|| {
        let fix = lost(root, path);
        format!("cad.open asks for `{path}`, which is not here; {fix}")
    })?;
    let alone = listed.len() < 2;
    let rest = if alone { Vec::new() } else { copies(root, path) };
    let mut also: Vec<(String, Box3)> =
        rest.into_iter().map(|area| (whole(root, path), area)).collect();
    for more in listed.iter().skip(1) {
        let area = spot(root, more).ok_or_else(|| {
            let fix = lost(root, more);
            format!("cad.open asks for `{more}`, which is not here; {fix}")
        })?;
        also.push((whole(root, more), area));
        also.extend(copies(root, more).into_iter().map(|area| (whole(root, more), area)));
    }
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
        Some("explode") => Mode::Explode,
        Some(other) => {
            return Err(format!(
                "cad.open `mode` knows no \"{other}\"; use \"section\", \"exterior\" or \"explode\""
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
    Ok(Spot {
        around,
        also,
        path: whole(root, path),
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
        exclude: paths(root, value, "exclude"),
        slice: paths(root, value, "slice"),
    })
}

pub(crate) fn broken(root: &Node) -> (Vec<Spot>, Vec<String>) {
    let asked = match root.hint("cad", "open") {
        Some(Value::List(items)) => items.as_slice(),
        None | Some(Value::Flag(_)) => return (Vec::new(), Vec::new()),
        Some(one) => std::slice::from_ref(one),
    };
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    for value in asked {
        match one(root, value) {
            Ok(spot) => out.push(spot),
            Err(message) => wrong.push(message),
        }
    }
    (out, wrong)
}
