use arc_kernel::solid::{Body, Box3, Curve, FeatureKind, Last, Leaf, Near, Shade, V3};

use crate::project::view::teeth::Teeth;

use super::line::{Kind, Line, melted};
use super::mouth::{fillet_wall, mouth};
use super::ring::{LOOSE, NEAR as RING_NEAR, PEEKS, RING, hoop_near, ring_near, smooth_near};
use super::soft;

const CLOSE: f64 = 4e-5;
const SPECK: f64 = 0.04;
const PEEK: f64 = 0.01;
const BEND: f64 = 0.04;
const NOTCH: f64 = 0.15;
const NOTCH_DEEP: [f64; 6] = [0.0, 0.4, 0.8, 1.2, 1.6, 2.0];
const SHALLOW: f64 = 5e-3;
const BEHIND: f64 = 0.6;
const TOUCH: V3 = V3::new(PEEK, PEEK, PEEK);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Nothing,
    Hidden,
    Meshed,
    Visible,
}

pub(super) struct Eye<'a> {
    pub(super) body: &'a Body,
    pub(super) shade: &'a Shade<'a>,
    pub(super) last: Last,
    pub(super) hidden: bool,
    pub(super) bores: bool,
    pub(super) cast: bool,
    pub(super) soft: bool,
    pub(super) section: bool,
    pub(super) leaning: Vec<Box3>,
    pub(super) toes: Vec<Box3>,
    pub(super) toward: V3,
    pub(super) teeth: &'a Teeth<'a>,
}

pub(super) fn leaning(body: &Body) -> Vec<Box3> {
    let melts = |leaf: &Leaf| leaf.fill && leaf.kind == FeatureKind::Round;
    if !body.leaves.iter().any(melts) {
        return Vec::new();
    }
    let drafted = |leaf: &&Leaf| leaf.trims.iter().any(|trim| trim.kind == FeatureKind::Draft);
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    solid.filter(drafted).map(|leaf| leaf.bounds).collect()
}

pub(super) fn toes(body: &Body, toward: V3) -> Vec<Box3> {
    let heels = body.leaves.iter().filter(|leaf| melted(leaf));
    let above = heels.filter(|leaf| leaf.pose.x.cross(leaf.pose.y).dot(toward).abs() > 0.5);
    above.map(|leaf| leaf.bounds).collect()
}

impl Eye<'_> {
    fn leans(&self, p: V3) -> bool {
        self.leaning.iter().any(|area| area.holds(p, RING_NEAR))
    }

    fn open(&self, p: V3, tangent: V3, beside: Option<&str>) -> bool {
        let n = tangent.normal();
        let a = n * PEEK;
        let b = tangent.cross(n) * PEEK;
        PEEKS.as_chunks::<4>().0.iter().any(|&[s0, s1, s2, s3]| {
            let pts = [
                p + a * s0.1.1 + b * s0.1.0,
                p + a * s1.1.1 + b * s1.1.0,
                p + a * s2.1.1 + b * s2.1.0,
                p + a * s3.1.1 + b * s3.1.0,
            ];
            self.shade.any_open4(pts, beside, &self.last)
        })
    }

    fn touches(&self, index: usize, p: V3) -> bool {
        self.body.leaves.get(index).is_none_or(|leaf| {
            let mut spots = Box3 { low: p - TOUCH, high: p + TOUCH }
                .corners()
                .into_iter();
            leaf.trims.is_empty() || leaf.contains(p) || spots.any(|spot| leaf.contains(spot))
        })
    }

    fn state(&self, line: &Line, near: &Near<'_>, t: f64) -> State {
        let Line {
            curve,
            outline,
            kind,
            owners,
            ..
        } = line;
        let fine = *kind == Kind::Fine;
        let (p, tangent) = (curve.at(t), curve.tangent(t));
        if *kind == Kind::Runout {
            let far = V3::new(BEHIND, BEHIND, BEHIND);
            let around = Box3 { low: p - far, high: p + far };
            let held = around.corners().iter().any(|p| near.contains(*p));
            return match (held, self.open(p, tangent, None)) {
                (false, _) => State::Nothing,
                (true, true) => State::Visible,
                (true, false) if self.hidden => State::Hidden,
                _ => State::Nothing,
            };
        }
        if line.ends_before(p) {
            return State::Nothing;
        }
        if !outline && self.toes.iter().any(|toe| toe.holds(p, RING_NEAR)) {
            return State::Nothing;
        }
        if owners.iter().flatten().any(|index| !self.touches(*index, p)) {
            return State::Nothing;
        }
        let traced = matches!(curve, Curve::Trace(_));
        let bend = match (fine, traced) {
            (true, _) => SHALLOW,
            (_, true) => LOOSE,
            _ if self.leans(p) => LOOSE,
            _ => BEND,
        };
        let ring = ring_near(near, p, tangent, bend);
        if ring.inside == 0 || ring.inside == RING || (ring.smooth && !outline) {
            return State::Nothing;
        }
        if self.cast && !outline && !traced {
            let ring = hoop_near(near, (p, CLOSE), tangent, bend);
            if ring.inside == 0 || ring.inside == RING || ring.smooth {
                return State::Nothing;
            }
        }
        if !outline && traced && !fine {
            let t = curve.exact(t);
            if smooth_near(near, curve.at(t), curve.tangent(t)) {
                return State::Nothing;
            }
        }
        if self.soft && !outline && soft::crossed(self.body, *owners, p) {
            let side = tangent.cross(self.toward).unit();
            if !soft::contour(self.body, p, side, self.toward) {
                return State::Nothing;
            }
        }
        let mesh = (*kind == Kind::Tooth)
            .then(|| self.teeth.mesh(&self.body.path, p))
            .flatten();
        if let Some(mesh) = mesh {
            if self.open(p, tangent, Some(mesh.other)) {
                if mesh.behind {
                    State::Meshed
                } else {
                    State::Visible
                }
            } else if self.hidden || (self.bores && *kind == Kind::Bore) {
                State::Hidden
            } else {
                State::Nothing
            }
        } else if self.open(p, tangent, None) {
            State::Visible
        } else if self.hidden || (self.bores && *kind == Kind::Bore) {
            State::Hidden
        } else {
            State::Nothing
        }
    }

    fn bridge(&self, line: &Line, near: &Near<'_>, runs: &mut Vec<(f64, f64, State)>) {
        let side = line.curve.tangent(0.5).cross(self.toward).unit();
        let held = |t: f64| {
            let (p, tangent) = (line.curve.at(t), line.curve.tangent(t));
            let air = ring_near(near, p, tangent, BEND).inside == 0;
            air && self.open(p, tangent, None)
                && [-NOTCH, NOTCH].iter().any(|shift| {
                    let deep = |far: &f64| near.contains(p + side * *shift + self.toward * *far);
                    NOTCH_DEEP.iter().any(|far| deep(far) || deep(&-far))
                })
        };
        let mut index = 1;
        while index + 1 < runs.len() {
            let (Some(before), Some(gap), Some(after)) = (
                runs.get(index - 1).copied(),
                runs.get(index).copied(),
                runs.get(index + 1).copied(),
            ) else {
                return;
            };
            let spots = [0.02, 0.25, 0.5, 0.75, 0.98];
            let small = gap.2 == State::Nothing
                && (before.2, after.2) == (State::Visible, State::Visible)
                && spots.iter().all(|t| held(gap.0 + (gap.1 - gap.0) * t));
            if small {
                runs.splice(index - 1..=index + 1, [(before.0, after.1, State::Visible)]);
            } else {
                index += 1;
            }
        }
    }

    pub(super) fn runs(&self, line: &Line) -> Vec<(f64, f64, State)> {
        let area = line.curve.bounds().map_or(
            Box3 {
                low: V3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
                high: V3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            },
            |mut area| {
                let pad = V3::new(RING_NEAR * 4.0, RING_NEAR * 4.0, RING_NEAR * 4.0);
                area.low = area.low - pad;
                area.high = area.high + pad;
                area
            },
        );
        let near = self.body.near_box(area);
        let mut steps = if line.kind == Kind::Fine { 480 } else { 24 };
        while steps < 240 && f64::from(steps) < line.curve.length() {
            steps += 24;
        }
        let place = |index: i32| (f64::from(index) + 0.5) / f64::from(steps);
        let mouth = mouth(self.body, line, self.toward);
        let state = |t: f64| match &mouth {
            Some(mouth) if mouth.in_floor(line.curve.at(t)) => State::Nothing,
            _ if self.section && fillet_wall(self.body, line.curve.at(t), self.toward) => {
                State::Nothing
            }
            _ => self.state(line, &near, t),
        };
        let mut out = Vec::new();
        let mut start = 0.0;
        let mut now = state(place(0));
        for index in 1..steps {
            let next = state(place(index));
            if next == now {
                continue;
            }
            let (mut low, mut high) = (place(index - 1), place(index));
            for _ in 0..26 {
                let middle = f64::midpoint(low, high);
                if state(middle) == now {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            out.push((start, low, now));
            start = high;
            now = next;
        }
        out.push((start, 1.0, now));
        if line.outline && matches!(line.curve, Curve::Line { .. }) {
            self.bridge(line, &near, &mut out);
        }
        let speck = if self.cast {
            SPECK / line.curve.length().max(SPECK)
        } else {
            1e-7
        };
        out.retain(|(a, b, state)| *state != State::Nothing && b - a > speck);
        out
    }
}
