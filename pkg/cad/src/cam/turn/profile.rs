use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Pose, Shape, V3};

use crate::cam::turn::offset::Spot;

const RAYS: u32 = 48;
const CHORD: f64 = 5e-4;
const EDGE: f64 = 1e-7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Outside,
    Inside,
}

impl Side {
    #[must_use]
    pub const fn sign(self) -> f64 {
        match self {
            Self::Outside => 1.0,
            Self::Inside => -1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Section<'a> {
    pub bodies: Vec<&'a Body>,
    pub front: Pose,
    pub side: Side,
    pub length: f64,
}

pub(crate) fn along(leaf: &Leaf, front: &Pose) -> Option<(f64, f64)> {
    let placed = front.inverse().then(&leaf.pose);
    let straight = placed.turn(V3::new(1.0, 0.0, 0.0));
    if straight.y.hypot(straight.z) > 1e-9 {
        return None;
    }
    let area = leaf.shape.bounds();
    let ends = [area.low.x, area.high.x].map(|x| placed.apply(V3::new(x, 0.0, 0.0)).x);
    let [a, b] = ends;
    Some((a.min(b), a.max(b)))
}

fn marks(leaf: &Leaf, front: &Pose, out: &mut Vec<f64>) {
    let placed = front.inverse().then(&leaf.pose);
    if along(leaf, front).is_none() {
        let area = leaf.shape.bounds().moved(&placed);
        out.extend([area.low.x, area.high.x]);
        return;
    }
    let at = |x: f64| placed.apply(V3::new(x, 0.0, 0.0)).x;
    match &leaf.shape {
        Shape::Extrude { length, .. } => out.extend([at(0.0), at(*length)]),
        Shape::Turn { outline, .. } => out.extend(outline.vertices.iter().map(|v| at(v.x))),
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            let b = leaf.shape.bounds();
            out.extend([at(b.low.x), at(b.high.x)]);
        }
    }
}

impl Section<'_> {
    #[must_use]
    pub fn height(&self, u: f64) -> f64 {
        self.heights(u).fold(f64::NEG_INFINITY, f64::max)
    }

    #[must_use]
    pub fn round_at(&self, u: f64) -> bool {
        let (low, high) = self
            .heights(u)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| (a.min(h), b.max(h)));
        high - low < 1e-3
    }

    #[must_use]
    pub fn hollow_at(&self, u: f64) -> bool {
        let core = Self { side: Side::Inside, ..self.clone() };
        self.side == Side::Outside && core.heights(u).any(|height| height < -1e-6)
    }

    fn heights(&self, u: f64) -> impl Iterator<Item = f64> + '_ {
        let from = self.front.apply(V3::new(u, 0.0, 0.0));
        (0..RAYS).map(move |ray| {
            let angle = (f64::from(ray) + 0.37) * TAU / f64::from(RAYS);
            let way = self.front.turn(V3::new(0.0, angle.cos(), angle.sin()));
            let spans = self.bodies.iter().flat_map(|body| body.spans(from, way));
            let ahead = spans.filter(|(_, b)| *b > 1e-9);
            match self.side {
                Side::Outside => ahead.map(|(_, b)| b).fold(0.0, f64::max),
                Side::Inside => -ahead.map(|(a, _)| a.max(0.0)).fold(f64::INFINITY, f64::min),
            }
        })
    }

    #[must_use]
    pub fn breaks(&self) -> Vec<f64> {
        let mut out = vec![0.0, self.length];
        for leaf in self.bodies.iter().flat_map(|body| &body.leaves) {
            marks(leaf, &self.front, &mut out);
            for shell in leaf.shells() {
                marks(&shell, &self.front, &mut out);
            }
        }
        out.retain(|u| *u >= 0.0 && *u <= self.length);
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        out
    }

    fn split(&self, a: Spot, b: Spot, deep: u32, out: &mut Vec<Spot>) {
        let probe = |share: f64| {
            let u = (b.0 - a.0).mul_add(share, a.0);
            let spot = (u, self.height(u));
            let flat = (b.1 - a.1).mul_add(share, a.1);
            (spot, (spot.1 - flat).abs() <= CHORD)
        };
        let (middle, near) = probe(0.5);
        let bent = !near || !probe(0.21).1 || !probe(0.83).1;
        if bent && deep > 0 && b.0 - a.0 > 1e-6 {
            self.split(a, middle, deep - 1, out);
            self.split(middle, b, deep - 1, out);
        } else {
            out.push(b);
        }
    }

    #[must_use]
    pub fn line(&self) -> Vec<Spot> {
        let breaks = self.breaks();
        let mut out: Vec<Spot> = Vec::new();
        for (a, b) in breaks.iter().zip(breaks.iter().skip(1)) {
            let start = (*a, self.height(a + EDGE));
            let end = (*b, self.height(b - EDGE));
            if out.last().is_none_or(|last| (last.1 - start.1).abs() > 1e-5) {
                out.push(start);
            }
            self.split(start, end, 30, &mut out);
        }
        for spot in &mut out {
            spot.1 = (spot.1 * 1e6).round() / 1e6;
        }
        straight(out)
    }
}

fn straight(line: Vec<Spot>) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::with_capacity(line.len());
    for spot in line {
        if let [.., a, b] = out.as_slice() {
            let cross = (b.0 - a.0) * (spot.1 - a.1) - (b.1 - a.1) * (spot.0 - a.0);
            let far = (spot.0 - a.0).hypot(spot.1 - a.1);
            if cross.abs() <= 1e-5 * far {
                let _last = out.pop();
            }
        }
        out.push(spot);
    }
    out
}
