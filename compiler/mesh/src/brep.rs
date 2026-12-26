use std::collections::{BTreeMap, BTreeSet, HashMap};

use arc_solid::V3;

use crate::refine::settle;
use crate::skin::Skin;
use crate::surface::Surface;

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Straight,
    Circle { at: V3, normal: V3, radius: f64 },
    Free,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub points: Vec<V3>,
    pub ends: (usize, usize),
    pub line: Line,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub surface: Surface,
    pub outward: bool,
    pub loops: Vec<Vec<(usize, bool)>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub faces: Vec<Face>,
    pub volume: f64,
    pub low: V3,
    pub high: V3,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brep {
    pub corners: Vec<V3>,
    pub edges: Vec<Edge>,
    pub shells: Vec<Shell>,
}

const SAME: f64 = 1e-7;

type Side = (usize, usize);

struct Web<'s> {
    skin: &'s Skin,
    home: HashMap<Side, usize>,
    region: Vec<usize>,
    first: HashMap<usize, usize>,
    around: BTreeMap<usize, BTreeSet<usize>>,
}

fn sides([a, b, c]: [usize; 3]) -> [Side; 3] {
    [(a, b), (b, c), (c, a)]
}

fn flood(count: usize, near: impl Fn(usize) -> Vec<usize>) -> (Vec<usize>, usize) {
    let mut out = vec![usize::MAX; count];
    let mut next = 0;
    for start in 0..count {
        if out.get(start) != Some(&usize::MAX) {
            continue;
        }
        let mut open = vec![start];
        while let Some(face) = open.pop() {
            if let Some(slot) = out.get_mut(face)
                && *slot == usize::MAX
            {
                *slot = next;
                open.extend(near(face));
            }
        }
        next += 1;
    }
    (out, next)
}

impl<'s> Web<'s> {
    fn new(skin: &'s Skin) -> Self {
        let mut home = HashMap::new();
        for (face, corners) in skin.faces.iter().enumerate() {
            for side in sides(*corners) {
                home.insert(side, face);
            }
        }
        let (region, _) = flood(skin.faces.len(), |face| {
            let own = skin.on.get(face);
            let corners = skin.faces.get(face).copied().unwrap_or_default();
            sides(corners)
                .iter()
                .filter_map(|(a, b)| home.get(&(*b, *a)).copied())
                .filter(|other| skin.on.get(*other) == own)
                .collect()
        });
        let mut around: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (corners, region) in skin.faces.iter().zip(&region) {
            for corner in corners {
                around.entry(*corner).or_default().insert(*region);
            }
        }
        let mut first = HashMap::new();
        for (face, region) in region.iter().enumerate() {
            first.entry(*region).or_insert(face);
        }
        Self {
            skin,
            home,
            first,
            region,
            around,
        }
    }

    fn of(&self, side: Side) -> Option<usize> {
        self.region.get(*self.home.get(&side)?).copied()
    }

    fn rim(&self, side: Side) -> bool {
        self.of(side) != self.of((side.1, side.0))
    }

    fn after(&self, side: Side) -> Option<Side> {
        let mut side = side;
        for _ in 0..self.skin.faces.len() {
            let corners = self.skin.faces.get(*self.home.get(&side)?)?;
            let next = sides(*corners).into_iter().find(|next| next.0 == side.1)?;
            if self.rim(next) {
                return Some(next);
            }
            side = (next.1, next.0);
        }
        None
    }

    fn knot(&self, corner: usize) -> bool {
        self.around.get(&corner).is_some_and(|set| set.len() > 2)
    }

    fn surface(&self, region: usize) -> Option<Surface> {
        let face = *self.first.get(&region)?;
        self.skin.surfaces.get(*self.skin.on.get(face)?).copied()
    }
}

fn circle(points: &[V3]) -> Option<Line> {
    let first = *points.first()?;
    let third = points.len() / 3;
    let (a, b) = (*points.get(third)?, *points.get(2 * third)?);
    let (u, v) = (a - first, b - first);
    let up = u.cross(v);
    let size = up.dot(up);
    if third == 0 || !size.is_finite() || size.sqrt() < 1e-9 {
        return None;
    }
    let out = (v.cross(up) * u.dot(u) + up.cross(u) * v.dot(v)) * (0.5 / size);
    let (at, normal, radius) = (first + out, up.unit(), out.size());
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let fits = points.iter().all(|p| {
        let from = *p - at;
        let dist = from.size();
        dist.is_finite() && (dist - radius).abs() < 1e-6 && from.dot(normal).abs() < 1e-6
    });
    fits.then_some(Line::Circle { at, normal, radius })
}

fn shape(points: &[V3]) -> Line {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Line::Straight;
    };
    if !points
        .iter()
        .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
    {
        return Line::Free;
    }
    let span = (*last - *first).size();
    let way = (*last - *first).unit();
    let straight = span > 1e-9
        && points
            .iter()
            .all(|p| (*p - *first).cross(way).size() < 1e-6);
    if straight {
        Line::Straight
    } else {
        circle(points).unwrap_or(Line::Free)
    }
}

struct Maker<'w> {
    web: &'w Web<'w>,
    surfaces: BTreeMap<usize, Surface>,
    corners: HashMap<usize, usize>,
    known: HashMap<Side, (usize, bool)>,
    out: Brep,
}

impl Maker<'_> {
    fn point(&self, corner: usize) -> V3 {
        let start = self.web.skin.points.get(corner).copied();
        let regions = self.web.around.get(&corner).into_iter().flatten();
        let on: Vec<Surface> = regions
            .filter_map(|region| self.surfaces.get(region).copied())
            .collect();
        settle(start.unwrap_or_default(), &on)
    }

    fn corner(&mut self, corner: usize) -> usize {
        if let Some(found) = self.corners.get(&corner) {
            return *found;
        }
        self.out.corners.push(self.point(corner));
        let index = self.out.corners.len() - 1;
        self.corners.insert(corner, index);
        index
    }

    fn edge(&mut self, chain: &[Side]) -> Option<(usize, bool)> {
        let first = *chain.first()?;
        if let Some(found) = self.known.get(&first) {
            return Some(*found);
        }
        let last = chain.last()?.1;
        let mut points: Vec<V3> = chain.iter().map(|side| self.point(side.0)).collect();
        points.push(self.point(last));
        let ends = (self.corner(first.0), self.corner(last));
        let line = shape(&points);
        self.out.edges.push(Edge { points, ends, line });
        let index = self.out.edges.len() - 1;
        for (a, b) in chain {
            self.known.insert((*a, *b), (index, true));
            self.known.insert((*b, *a), (index, false));
        }
        Some((index, true))
    }

    fn ring(&mut self, ring: &[Side]) -> Vec<(usize, bool)> {
        let knot = ring.iter().position(|side| self.web.knot(side.0));
        let start = knot.or_else(|| {
            let lowest = ring.iter().map(|side| side.0).min()?;
            ring.iter().position(|side| side.0 == lowest)
        });
        let mut turned = ring.to_vec();
        turned.rotate_left(start.unwrap_or(0));
        let mut out = Vec::new();
        let mut chain: Vec<Side> = Vec::new();
        for side in turned {
            chain.push(side);
            if self.web.knot(side.1) {
                out.extend(self.edge(&chain));
                chain.clear();
            }
        }
        if !chain.is_empty() {
            out.extend(self.edge(&chain));
        }
        out
    }

    fn face(&mut self, region: usize, faces: &[usize]) -> Option<Face> {
        let surface = *self.surfaces.get(&region)?;
        let skin = self.web.skin;
        let mut open: BTreeSet<Side> = BTreeSet::new();
        let mut lean = 0.0;
        for face in faces {
            let corners = skin.faces.get(*face).copied()?;
            let at = corners.map(|corner| skin.points.get(corner).copied().unwrap_or_default());
            let [a, b, c] = at;
            let middle = (a + b + c) * (1.0 / 3.0);
            lean += (b - a).cross(c - a).dot(surface.off(middle).1);
            open.extend(
                sides(corners)
                    .into_iter()
                    .filter(|side| self.web.rim(*side)),
            );
        }
        let mut loops = Vec::new();
        while let Some(start) = open.pop_first() {
            let mut ring = vec![start];
            let mut side = start;
            while let Some(next) = self.web.after(side).filter(|next| *next != start) {
                if !open.remove(&next) {
                    break;
                }
                ring.push(next);
                side = next;
            }
            loops.push(self.ring(&ring));
        }
        Some(Face {
            surface,
            outward: lean > 0.0,
            loops,
        })
    }
}

fn folded(mut brep: Brep) -> Brep {
    for shell in &mut brep.shells {
        let mut same: HashMap<usize, (usize, bool)> = HashMap::new();
        shell.faces.retain(|face| {
            let [ring] = face.loops.as_slice() else {
                return true;
            };
            let [(a, a_along), (b, b_along)] = *ring.as_slice() else {
                return true;
            };
            let flat = [a, b].iter().all(|edge| {
                brep.edges
                    .get(*edge)
                    .is_some_and(|edge| edge.line == Line::Straight)
            });
            if !flat || a == b || same.contains_key(&a) || same.contains_key(&b) {
                return true;
            }
            same.insert(b, (a, a_along != b_along));
            false
        });
        for ring in shell.faces.iter_mut().flat_map(|face| &mut face.loops) {
            for (edge, along) in ring {
                while let Some((other, kept)) = same.get(edge).copied() {
                    *edge = other;
                    *along = *along == kept;
                }
            }
        }
    }
    brep
}

fn joined(mut brep: Brep) -> Brep {
    let tiny: Vec<bool> = brep
        .edges
        .iter()
        .map(|edge| {
            let first = edge.points.first().copied().unwrap_or_default();
            edge.points.iter().all(|p| (*p - first).size() < SAME)
        })
        .collect();
    if !tiny.contains(&true) {
        return brep;
    }
    let mut home: Vec<usize> = (0..brep.corners.len()).collect();
    for (edge, _) in brep.edges.iter().zip(&tiny).filter(|(_, tiny)| **tiny) {
        let of = |corner: usize| home.get(corner).copied().unwrap_or(corner);
        let (a, b) = (of(edge.ends.0), of(edge.ends.1));
        let (low, high) = (a.min(b), a.max(b));
        for slot in &mut home {
            if *slot == high {
                *slot = low;
            }
        }
    }
    let of = |corner: usize| home.get(corner).copied().unwrap_or(corner);
    let mut kept = Vec::new();
    let mut new = Vec::with_capacity(tiny.len());
    for (mut edge, tiny) in std::mem::take(&mut brep.edges).into_iter().zip(&tiny) {
        new.push((!tiny).then_some(kept.len()));
        if *tiny {
            continue;
        }
        edge.ends = (of(edge.ends.0), of(edge.ends.1));
        let at = |corner: usize| brep.corners.get(corner).copied();
        if let (Some(slot), Some(at)) = (edge.points.first_mut(), at(edge.ends.0)) {
            *slot = at;
        }
        if let (Some(slot), Some(at)) = (edge.points.last_mut(), at(edge.ends.1)) {
            *slot = at;
        }
        kept.push(edge);
    }
    brep.edges = kept;
    for shell in &mut brep.shells {
        shell.faces.retain_mut(|face| {
            let whole = face.loops.is_empty();
            for ring in &mut face.loops {
                *ring = ring
                    .iter()
                    .filter_map(|(edge, along)| Some(((*new.get(*edge)?)?, *along)))
                    .collect();
            }
            face.loops.retain(|ring| !ring.is_empty());
            whole || !face.loops.is_empty()
        });
    }
    brep
}

#[must_use]
pub fn brep(skin: &Skin) -> Brep {
    let web = Web::new(skin);
    let regions: BTreeSet<usize> = web.region.iter().copied().collect();
    let surfaces = regions
        .iter()
        .filter_map(|region| Some((*region, web.surface(*region)?)))
        .collect();
    let mut maker = Maker {
        web: &web,
        surfaces,
        corners: HashMap::new(),
        known: HashMap::new(),
        out: Brep::default(),
    };
    let (lump, count) = flood(skin.faces.len(), |face| {
        let corners = skin.faces.get(face).copied().unwrap_or_default();
        sides(corners)
            .iter()
            .filter_map(|(a, b)| web.home.get(&(*b, *a)).copied())
            .collect()
    });
    for index in 0..count {
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (face, (own, region)) in lump.iter().zip(&web.region).enumerate() {
            if *own == index {
                groups.entry(*region).or_default().push(face);
            }
        }
        let mut shell = Shell {
            faces: Vec::new(),
            volume: 0.0,
            low: V3::new(f64::MAX, f64::MAX, f64::MAX),
            high: V3::new(f64::MIN, f64::MIN, f64::MIN),
        };
        let mut vol_base: Option<V3> = None;
        for (region, faces) in &groups {
            for face in faces {
                let corners = skin.faces.get(*face).copied().unwrap_or_default();
                let [a, b, c] =
                    corners.map(|corner| skin.points.get(corner).copied().unwrap_or_default());
                let base = *vol_base.get_or_insert(a);
                let (qa, qb, qc) = (a - base, b - base, c - base);
                shell.volume += qa.dot(qb.cross(qc)) / 6.0;
                for p in [a, b, c] {
                    let (low, high) = (shell.low, shell.high);
                    shell.low = V3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
                    shell.high = V3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
                }
            }
            shell.faces.extend(maker.face(*region, faces));
        }
        maker.out.shells.push(shell);
    }
    folded(joined(maker.out))
}
