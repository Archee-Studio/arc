use std::borrow::Cow;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

use arc_solid::{Body, Box3, Leaf, Shape, V3};

use super::Mount;

pub(super) const TOUCH: f64 = 0.2;
pub(super) const PLAY: f64 = 0.5;
pub(super) const FIT: f64 = 0.55;
pub(super) const PROBE: f64 = 0.3;
const STEP: f64 = 0.5;
const LEAST: f64 = 0.05;
const SHORT: f64 = 10.0;
const MARGIN: f64 = 20.0;
const ANGLES: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ring {
    Inner,
    Outer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Below,
    Above,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dir {
    Down,
    Up,
}

impl Dir {
    pub(super) const fn side(self) -> Side {
        match self {
            Self::Up => Side::Below,
            Self::Down => Side::Above,
        }
    }

    pub(super) const fn flip(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
}

pub(super) struct Piece<'b> {
    pub(super) solid: Cow<'b, Body>,
    pub(super) name: &'b str,
    pub(super) ring: Option<(usize, Ring)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub(super) gap: f64,
    pub(super) at: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bore {
    pub(super) r: f64,
    pub(super) u: V3,
    pub(super) low: f64,
    pub(super) high: f64,
}

pub(super) struct Map<'p, 'b> {
    pub(super) pieces: &'p [Piece<'b>],
    pub(super) axle: usize,
    pub(super) axis: V3,
    pub(super) edges: BTreeMap<(usize, usize), Edge>,
    pub(super) bores: BTreeMap<usize, Bore>,
    start: V3,
    turning: Vec<bool>,
    threads: &'p [&'p str],
}

pub(super) fn pieces<'b>(bodies: &'b [Body], mounts: &[Mount<'_>]) -> Vec<Piece<'b>> {
    let mut out = Vec::new();
    for (index, body) in bodies.iter().enumerate() {
        let own = mounts.iter().enumerate().find(|(_, one)| one.body == index);
        let Some((at, mount)) = own else {
            out.push(Piece {
                solid: Cow::Borrowed(body),
                name: &body.path,
                ring: None,
            });
            continue;
        };
        for (path, ring) in [(mount.inner, Ring::Inner), (mount.outer, Ring::Outer)] {
            let leaves = body.leaves.iter().filter(|leaf| leaf.path == path);
            let solid = Body {
                path: body.path.clone(),
                leaves: leaves.cloned().collect(),
            };
            out.push(Piece {
                solid: Cow::Owned(solid),
                name: &body.path,
                ring: Some((at, ring)),
            });
        }
    }
    out
}

pub(super) type Turned<'a> = (&'a Leaf, (f64, f64), (f64, f64));

pub(super) fn turned<'a>(piece: &'a Piece<'_>) -> Option<Turned<'a>> {
    let mut leaves = piece.solid.leaves.iter();
    let leaf = leaves.find(|leaf| !leaf.cut && matches!(leaf.shape, Shape::Turn { .. }))?;
    let (low, high) = leaf.shape.outline().bounds();
    Some((leaf, low, high))
}

pub(super) fn axle(pieces: &[Piece<'_>], inner: usize) -> Option<usize> {
    let (leaf, (x0, r), (x1, _)) = turned(pieces.get(inner)?)?;
    let x = f64::midpoint(x0, x1);
    (0..8).find_map(|step| {
        let (sin, cos) = (TAU * (f64::from(step) + 0.5) / 8.0).sin_cos();
        let point = leaf
            .pose
            .apply(V3::new(x, (r - PROBE) * cos, (r - PROBE) * sin));
        let mut all = pieces.iter();
        all.position(|piece| piece.ring.is_none() && piece.solid.contains(point))
    })
}

pub(super) fn seated(pieces: &[Piece<'_>], outer: usize) -> bool {
    let Some((leaf, (x0, _), (x1, r))) = pieces.get(outer).and_then(turned) else {
        return false;
    };
    let x = f64::midpoint(x0, x1);
    (0..8).any(|step| {
        let (sin, cos) = (TAU * (f64::from(step) + 0.5) / 8.0).sin_cos();
        let point = V3::new(x, (r + PROBE) * cos, (r + PROBE) * sin);
        let point = leaf.pose.apply(point);
        let mut all = pieces.iter();
        all.any(|piece| piece.ring.is_none() && piece.solid.contains(point))
    })
}

fn corners(span: &Box3) -> [V3; 8] {
    let (a, b) = (span.low, span.high);
    [
        V3::new(a.x, a.y, a.z),
        V3::new(b.x, a.y, a.z),
        V3::new(a.x, b.y, a.z),
        V3::new(b.x, b.y, a.z),
        V3::new(a.x, a.y, b.z),
        V3::new(b.x, a.y, b.z),
        V3::new(a.x, b.y, b.z),
        V3::new(b.x, b.y, b.z),
    ]
}

type Span = (usize, f64, f64);

fn link(spans: &[Span], edges: &mut BTreeMap<(usize, usize), Edge>) {
    for &(low, _, end) in spans {
        for &(high, start, _) in spans {
            if low == high || start < end - TOUCH || start > end + PLAY {
                continue;
            }
            let between = start - end > LEAST
                && spans
                    .iter()
                    .any(|&(_, a, b)| a < start - LEAST / 2.0 && b > end + LEAST / 2.0);
            if between {
                continue;
            }
            let edge = Edge {
                gap: (start - end).max(0.0),
                at: f64::midpoint(start, end),
            };
            let slot = edges.entry((low, high)).or_insert(edge);
            if edge.gap < slot.gap {
                *slot = edge;
            }
        }
    }
}

impl<'p, 'b> Map<'p, 'b> {
    pub(super) fn new(
        pieces: &'p [Piece<'b>],
        axle: usize,
        rings: &[(usize, usize)],
        threads: &'p [&'p str],
    ) -> Option<Self> {
        let &(first, _) = rings.first()?;
        let (leaf, _, _) = turned(pieces.get(first)?)?;
        let (at, axis, y, z) = (leaf.pose.at, leaf.pose.x, leaf.pose.y, leaf.pose.z);
        let along = corners(&pieces.get(axle)?.solid.bounds()?).map(|p| (p - at).dot(axis));
        let low = along.iter().copied().fold(f64::INFINITY, f64::min);
        let high = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let start = at + axis * (low - MARGIN);
        let end = at + axis * (high + MARGIN);
        let outers = rings
            .iter()
            .filter_map(|(_, outer)| turned(pieces.get(*outer)?));
        let reach = outers.map(|(_, _, top)| top.1).fold(0.0, f64::max) + 2.0 * STEP;
        let ends = [start, end].into_iter().flat_map(|p| {
            [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
                .map(|(a, b)| p + y * (a * reach) + z * (b * reach))
        });
        let zone = Box3::around(ends)?;
        let near: Vec<usize> = (0..pieces.len())
            .filter(|index| {
                let bounds = pieces.get(*index).and_then(|piece| piece.solid.bounds());
                bounds.is_some_and(|bounds| bounds.meets(&zone, 0.0))
            })
            .collect();
        let mut map = Self {
            pieces,
            axle,
            axis,
            edges: BTreeMap::new(),
            bores: BTreeMap::new(),
            start,
            turning: vec![false; pieces.len()],
            threads,
        };
        let mut lows: BTreeMap<usize, (V3, f64, f64)> = BTreeMap::new();
        let mut step = 0_u32;
        loop {
            let r = STEP * (f64::from(step) + 0.5);
            if r > reach {
                break;
            }
            step += 1;
            for turn in 0..ANGLES {
                let angle = TAU * (f64::from(turn) + 0.5) / f64::from(ANGLES);
                let (sin, cos) = angle.sin_cos();
                let u = y * cos + z * sin;
                let from = start + u * r;
                let mut spans: Vec<Span> = Vec::new();
                for &index in &near {
                    let Some(piece) = pieces.get(index) else {
                        continue;
                    };
                    let found = piece.solid.spans(from, axis).into_iter();
                    spans.extend(
                        found
                            .filter(|(a, b)| b - a > LEAST)
                            .map(|(a, b)| (index, a, b)),
                    );
                }
                for &(index, a, b) in &spans {
                    lows.entry(index).or_insert((u, a, b));
                }
                link(&spans, &mut map.edges);
            }
        }
        if let Some(slot) = map.turning.get_mut(axle) {
            *slot = true;
        }
        for (index, (u, a, b)) in lows {
            let piece = pieces.get(index)?;
            let inner = matches!(piece.ring, Some((_, Ring::Inner)));
            if index == axle || matches!(piece.ring, Some((_, Ring::Outer))) {
                continue;
            }
            let s = f64::midpoint(a, b);
            let from = start + axis * s;
            let mut best = (f64::INFINITY, u, f64::INFINITY, f64::NEG_INFINITY);
            for probe in 0..17_u32 {
                let angle = TAU * (f64::from(probe) + 0.5) / 17.0;
                let (sin, cos) = angle.sin_cos();
                let dir = y * cos + z * sin;
                let below = pieces.get(axle)?.solid.spans(from, dir);
                let floor = below
                    .iter()
                    .filter(|(a, b)| *a <= LEAST && *b > 0.0)
                    .map(|(_, b)| *b)
                    .fold(f64::NEG_INFINITY, f64::max);
                let own = piece.solid.spans(from, dir);
                let bore = own
                    .iter()
                    .map(|(a, _)| *a)
                    .filter(|a| *a > 0.0)
                    .fold(f64::INFINITY, f64::min);
                let diff = (bore - floor).abs();
                if diff < best.0 {
                    best = (diff, dir, bore, floor);
                }
            }
            let (diff, u, bore, floor) = best;
            let rides = diff <= FIT;
            let ours = rings.iter().any(|(ring, _)| *ring == index);
            if rides || inner && ours {
                if let Some(slot) = map.turning.get_mut(index) {
                    *slot = true;
                }
                let r = if bore.is_finite() { bore } else { floor };
                map.bores.insert(
                    index,
                    Bore {
                        r,
                        u,
                        low: a,
                        high: b,
                    },
                );
            }
        }
        Some(map)
    }

    pub(super) fn turns(&self, piece: usize) -> bool {
        self.turning.get(piece).copied().unwrap_or(false)
    }

    pub(super) fn touch(&self, low: usize, high: usize, within: f64) -> bool {
        self.edges
            .get(&(low, high))
            .is_some_and(|edge| edge.gap <= within)
    }

    pub(super) fn side(&self, piece: usize, side: Side, within: f64) -> Vec<usize> {
        let near = self.edges.iter().filter(|(_, edge)| edge.gap <= within);
        let found = near.filter_map(|(&(low, high), _)| match side {
            Side::Below => (high == piece).then_some(low),
            Side::Above => (low == piece).then_some(high),
        });
        found.collect()
    }

    pub(super) fn point(&self, s: f64, u: V3, r: f64) -> V3 {
        self.start + self.axis * s + u * r
    }

    pub(super) fn solid(&self, piece: usize, point: V3) -> bool {
        self.pieces
            .get(piece)
            .is_some_and(|one| one.solid.contains(point))
    }

    fn screwed(&self, piece: usize) -> bool {
        let Some(one) = self.pieces.get(piece) else {
            return false;
        };
        let threaded = |leaf: &Leaf| !leaf.cut && self.threads.contains(&leaf.path.as_str());
        if one.solid.leaves.iter().any(threaded) {
            return true;
        }
        let Some(bore) = self.bores.get(&piece) else {
            return false;
        };
        let s = f64::midpoint(bore.low, bore.high);
        let point = self.point(s, bore.u, bore.r - PROBE);
        self.pieces.get(self.axle).is_some_and(|axle| {
            let mut leaves = axle.solid.leaves.iter();
            leaves.any(|leaf| threaded(leaf) && leaf.contains(point))
        })
    }

    pub(super) fn fixed(&self, piece: usize) -> bool {
        let both = self.touch(self.axle, piece, TOUCH) && self.touch(piece, self.axle, TOUCH);
        piece != self.axle && self.turns(piece) && (both || self.screwed(piece))
    }

    pub(super) fn short(&self, piece: usize, dir: Dir) -> Option<(usize, usize, f64)> {
        let mut last = piece;
        let mut seen = vec![false; self.pieces.len()];
        loop {
            *seen.get_mut(last)? = true;
            let stops = self.side(last, dir.side(), TOUCH).into_iter();
            let Some(stop) = stops
                .filter(|stop| self.turns(*stop))
                .find(|stop| !seen.get(*stop).copied().unwrap_or(true))
            else {
                break;
            };
            if stop == self.axle || self.fixed(stop) {
                return None;
            }
            last = stop;
        }
        let from = self.bores.get(&last)?;
        let beyond = self.bores.iter().filter_map(|(&next, bore)| {
            let gap = match dir {
                Dir::Up => from.low - bore.high,
                Dir::Down => bore.low - from.high,
            };
            (next != last && gap > TOUCH && gap <= SHORT).then_some((last, next, gap))
        });
        beyond.min_by(|a, b| a.2.total_cmp(&b.2))
    }

    pub(super) fn pushed(&self, piece: usize, dir: Dir, play: f64) -> bool {
        let mut seen = vec![false; self.pieces.len()];
        self.push(piece, dir, play, &mut seen)
    }

    fn push(&self, piece: usize, dir: Dir, play: f64, seen: &mut [bool]) -> bool {
        match seen.get_mut(piece) {
            Some(slot) if !*slot => *slot = true,
            _ => return false,
        }
        let stops = self.side(piece, dir.side(), play).into_iter();
        let mut turning = stops.filter(|stop| self.turns(*stop));
        turning
            .any(|stop| stop == self.axle || self.fixed(stop) || self.push(stop, dir, TOUCH, seen))
    }

    pub(super) fn leans(&self, piece: usize, dir: Dir, play: f64) -> bool {
        let mut seen = vec![false; self.pieces.len()];
        self.lean(piece, dir, play, &mut seen)
    }

    fn lean(&self, piece: usize, dir: Dir, play: f64, seen: &mut [bool]) -> bool {
        match seen.get_mut(piece) {
            Some(slot) if !*slot => *slot = true,
            _ => return false,
        }
        let stops = self.side(piece, dir.flip().side(), play).into_iter();
        let mut still = stops.filter(|stop| !self.turns(*stop));
        still.any(|stop| {
            let ring = self.pieces.get(stop).and_then(|one| one.ring);
            !matches!(ring, Some((_, Ring::Outer))) || self.lean(stop, dir, play, seen)
        })
    }
}
