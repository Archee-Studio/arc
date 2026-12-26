use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::rc::Rc;

use arc_geom::Point;

use super::face::{Web, face};
use super::flat::Flat;
use super::mate::Edge;

const JOIN: f64 = 0.01;
const RAYS: u8 = 24;
const FEWEST_RAYS: usize = 16;
const MIDDLE: f64 = 0.05;
const WIDER: f64 = 1.5;

type Area = [f64; 4];

pub(super) struct Joined {
    pub(super) home: Option<usize>,
    pub(super) handles: Vec<Rc<str>>,
    pub(super) area: Area,
    pub(super) flats: Vec<usize>,
    web: OnceCell<Web>,
}

struct Roots(Vec<usize>);

impl Roots {
    fn root(&mut self, at: usize) -> usize {
        let mut own = at;
        while let Some(&up) = self.0.get(own).filter(|up| **up != own) {
            let above = self.0.get(up).copied().unwrap_or(up);
            if let Some(slot) = self.0.get_mut(own) {
                *slot = above;
            }
            own = above;
        }
        own
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if let Some(slot) = self.0.get_mut(a.max(b)) {
            *slot = a.min(b);
        }
    }
}

fn home(own: &Flat) -> Option<usize> {
    own.nested.then_some(own.top)
}

pub(super) type Cell = [u64; 2];

pub(super) fn cell(spot: [f64; 2], step: f64, [dx, dy]: [i8; 2]) -> Cell {
    let [x, y] = spot.map(|own| (own / step).round());
    [x + f64::from(dx), y + f64::from(dy)].map(|own| (own + 0.0).to_bits())
}

pub(super) fn around() -> impl Iterator<Item = [i8; 2]> {
    (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| [dx, dy]))
}

type Ends = BTreeMap<(Option<usize>, Cell), Vec<(usize, Point)>>;

fn grown([a0, b0, a1, b1]: Area, [c0, d0, c1, d1]: Area) -> Area {
    [a0.min(c0), b0.min(d0), a1.max(c1), b1.max(d1)]
}

pub(super) fn within([a0, b0, a1, b1]: Area, [c0, d0, c1, d1]: Area) -> bool {
    a0 >= c0 - JOIN && b0 >= d0 - JOIN && a1 <= c1 + JOIN && b1 <= d1 + JOIN
}

pub(super) fn holds([x0, y0, x1, y1]: Area, [x, y]: [f64; 2]) -> bool {
    x >= x0 && x <= x1 && y >= y0 && y <= y1
}

pub(super) fn size([x0, y0, x1, y1]: Area) -> f64 {
    (x1 - x0) * (y1 - y0)
}

pub(super) fn joined(all: &[Flat], skip: &[&str]) -> Vec<Joined> {
    let kept: Vec<(usize, &Flat)> = all
        .iter()
        .enumerate()
        .filter(|(_, own)| !own.filled() && !skip.contains(&own.handle.as_ref()))
        .collect();
    let mut roots = Roots((0..all.len()).collect());
    let mut ends = Ends::new();
    for pair in kept.windows(2) {
        if let [(a, own), (b, next)] = pair
            && Rc::ptr_eq(&own.handle, &next.handle)
        {
            roots.join(*a, *b);
        }
    }
    for (at, own) in &kept {
        if own.round().is_some() {
            continue;
        }
        for end in [own.points.first(), own.points.last()]
            .into_iter()
            .flatten()
        {
            let spot = [end.x, end.y];
            for side in around() {
                let near = ends.get(&(home(own), cell(spot, JOIN, side)));
                for (other, near) in near.into_iter().flatten() {
                    if (near.x - end.x).hypot(near.y - end.y) <= JOIN {
                        roots.join(*at, *other);
                    }
                }
            }
            ends.entry((home(own), cell(spot, JOIN, [0, 0])))
                .or_default()
                .push((*at, *end));
        }
    }
    let mut out: BTreeMap<usize, Joined> = BTreeMap::new();
    for (at, own) in kept {
        let held = out.entry(roots.root(at)).or_insert_with(|| Joined {
            home: home(own),
            handles: Vec::new(),
            area: own.area(),
            flats: Vec::new(),
            web: OnceCell::new(),
        });
        held.area = grown(held.area, own.area());
        held.flats.push(at);
        if !held.handles.contains(&own.handle) {
            held.handles.push(Rc::clone(&own.handle));
        }
    }
    out.into_values().collect()
}

fn struck([x, y]: [f64; 2], [dx, dy]: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let (ax, ay, bx, by) = (a[0] - x, a[1] - y, b[0] - x, b[1] - y);
    let (left, right) = (dx.mul_add(ay, -(dy * ax)), dx.mul_add(by, -(dy * bx)));
    if (left > 0.0) == (right > 0.0) {
        return false;
    }
    let part = left / (left - right);
    let (hx, hy) = ((bx - ax).mul_add(part, ax), (by - ay).mul_add(part, ay));
    hx.mul_add(dx, hy * dy) > 0.0
}

pub(super) fn ringed(sides: &[Edge], spot: [f64; 2]) -> bool {
    let hit = |ray: &u8| {
        let (sin, cos) = (TAU * (f64::from(*ray) + 0.37) / f64::from(RAYS)).sin_cos();
        let mut sides = sides.iter();
        sides.any(|[a, b]| struck(spot, [cos, sin], *a, *b))
    };
    (0..RAYS).filter(hit).count() >= FEWEST_RAYS
}

impl Joined {
    fn sides(&self, all: &[Flat]) -> Vec<Edge> {
        let flats = self.flats.iter().filter_map(|at| all.get(*at));
        let sides = flats.flat_map(|own| own.points.iter().zip(own.points.iter().skip(1)));
        sides.map(|(a, b)| [[a.x, a.y], [b.x, b.y]]).collect()
    }

    pub(super) fn face(&self, all: &[Flat], spot: [f64; 2]) -> Option<(Area, Vec<Edge>)> {
        let flats = || self.flats.iter().filter_map(|at| all.get(*at));
        face(self.web.get_or_init(|| Web::of(flats())), spot)
    }

    pub(super) fn around(&self, all: &[Flat], spot: [f64; 2]) -> bool {
        let [x0, y0, x1, y1] = self.area;
        let flat = (x1 - x0).min(y1 - y0) <= JOIN;
        !flat && holds(self.area, spot) && ringed(&self.sides(all), spot)
    }

    fn dot(&self, [x, y]: [f64; 2], height: f64) -> bool {
        let [x0, y0, x1, y1] = self.area;
        (x1 - x0).max(y1 - y0) <= height
            && (f64::midpoint(x0, x1) - x).abs() <= MIDDLE
            && (f64::midpoint(y0, y1) - y).abs() <= MIDDLE
    }

    pub(super) fn axis(&self, all: &[Flat]) -> Option<Area> {
        let [only] = self.flats.as_slice() else {
            return None;
        };
        all.get(*only)?.ends()?;
        let [x0, y0, x1, y1] = self.area;
        ((x1 - x0) <= JOIN || (y1 - y0) <= JOIN).then_some(self.area)
    }

    pub(super) fn centred(&self, [x0, y0, x1, y1]: Area) -> bool {
        let [a0, b0, a1, b1] = self.area;
        if x1 - x0 <= JOIN {
            (f64::midpoint(a0, a1) - x0).abs() <= MIDDLE && y0 < b0 && y1 > b1 && a1 - a0 > JOIN
        } else {
            (f64::midpoint(b0, b1) - y0).abs() <= MIDDLE && x0 < a0 && x1 > a1 && b1 - b0 > JOIN
        }
    }

    fn breadth(&self, [x0, _, x1, _]: Area) -> f64 {
        let [a0, b0, a1, b1] = self.area;
        if x1 - x0 <= JOIN { a1 - a0 } else { b1 - b0 }
    }
}

pub(super) fn smallest<'a>(
    sets: &'a [Joined],
    all: &[Flat],
    (home, height): (Option<usize>, f64),
    spot: [f64; 2],
) -> Option<&'a Joined> {
    sets.iter()
        .filter(|own| own.home == home && !own.dot(spot, height) && own.around(all, spot))
        .min_by(|a, b| size(a.area).total_cmp(&size(b.area)))
}

pub(super) struct Line<'a> {
    pub(super) own: &'a Joined,
    pub(super) along: Vec<&'a Joined>,
}

pub(super) fn centre<'a>(sets: &'a [Joined], all: &[Flat], own: &Joined) -> Option<Line<'a>> {
    let mut lines = sets.iter().filter(|line| line.home == own.home);
    let (line, area) = lines.find_map(|line| {
        let area = line.axis(all)?;
        own.centred(area).then_some((line, area))
    })?;
    let along = sets.iter().filter(|other| {
        other.home == own.home
            && other.handles != own.handles
            && other.centred(area)
            && other.breadth(area) <= own.breadth(area) * WIDER
    });
    Some(Line {
        own: line,
        along: along.collect(),
    })
}

#[cfg(test)]
#[path = "joined.test.rs"]
mod tests;
