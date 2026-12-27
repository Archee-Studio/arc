mod sight;
mod tell;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use arc_design::{Design, Value};
use arc_solid::{Body, Shape, V3};
use serde::Serialize;

use sight::{Room, rooms, table};
pub(crate) use tell::{show, told, whole};

const MOST: usize = 240;
const WAYS: usize = 7;
const MORE_WAYS: usize = 16;
const SAME: f64 = 1e-3;
const GRIP: f64 = 0.5;
const MOVE: f64 = 0.5;
const TRIES: [f64; 4] = [1.0, 0.75, 0.5, 0.25];

pub(crate) type Set = BTreeSet<usize>;
type Rank = (usize, bool, usize);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Way(pub(crate) [f64; 3]);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Step {
    pub(crate) put: Vec<String>,
    pub(crate) along: Vec<Way>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) first: Vec<Self>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Stuck {
    pub(crate) bodies: Vec<String>,
    pub(crate) nearest: String,
    pub(crate) along: Way,
    pub(crate) stopped_by: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Order {
    pub(crate) steps: Vec<Step>,
    pub(crate) stuck: Vec<Stuck>,
    pub(crate) skipped: bool,
}

struct Maze<'b> {
    bodies: &'b [Body],
    ways: Vec<V3>,
    rooms: Vec<Vec<Room>>,
    size: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Turned {
    way: usize,
    ahead: bool,
}

struct Exit {
    groups: Vec<Set>,
    path: Vec<V3>,
}

fn ways(bodies: &[Body], most: usize) -> Vec<V3> {
    let mut counts: Vec<(V3, usize)> = Vec::new();
    let axes = bodies.iter().flat_map(|body| &body.leaves);
    for axis in axes
        .filter(|leaf| matches!(leaf.shape, Shape::Turn { .. }))
        .map(|leaf| leaf.pose.x)
    {
        match counts
            .iter_mut()
            .find(|(known, _)| known.cross(axis).size() < SAME)
        {
            Some((_, count)) => *count += 1,
            None => counts.push((axis, 1)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let mut out = vec![V3::X, V3::Y, V3::Z];
    for (axis, _) in counts {
        if out.len() < most && out.iter().all(|known| known.cross(axis).size() >= SAME) {
            out.push(axis);
        }
    }
    out
}

fn soft(design: &Design, body: &Body) -> bool {
    design
        .root
        .walk()
        .find(|node| node.path == body.path)
        .and_then(|node| node.fact("bends"))
        .is_some_and(|value| matches!(value, Value::Flag(true)))
}

impl<'b> Maze<'b> {
    fn new(design: &Design, bodies: &'b [Body], most: usize) -> Self {
        let ways = ways(bodies, most);
        let mut rooms = table(bodies, &ways);
        let count = bodies.len();
        for (i, body) in bodies.iter().enumerate() {
            if !soft(design, body) {
                continue;
            }
            for grid in &mut rooms {
                for j in 0..count {
                    if let Some(room) = grid.get_mut(i * count + j)
                        && room.ahead.max(room.behind) < GRIP
                    {
                        *room = Room::default();
                    }
                }
            }
        }
        let size = bodies
            .iter()
            .map(|body| {
                body.bounds().map_or(0.0, |span| {
                    let size = span.size();
                    size.x * size.y * size.z
                })
            })
            .collect();
        Self {
            bodies,
            ways,
            rooms,
            size,
        }
    }

    fn room(&self, turned: Turned, i: usize, j: usize) -> f64 {
        let room = self
            .rooms
            .get(turned.way)
            .and_then(|grid| grid.get(i * self.bodies.len() + j));
        room.map_or(f64::INFINITY, |room| {
            if turned.ahead {
                room.ahead
            } else {
                room.behind
            }
        })
    }

    fn turns(&self) -> impl Iterator<Item = Turned> + use<'_, 'b> {
        (0..self.ways.len()).flat_map(|way| {
            [true, false]
                .into_iter()
                .map(move |ahead| Turned { way, ahead })
        })
    }

    fn vector(&self, turned: Turned) -> V3 {
        let way = self.ways.get(turned.way).copied().unwrap_or(V3::X);
        if turned.ahead { way } else { -way }
    }

    fn stops(&self, turned: Turned, i: usize, set: &Set) -> Vec<usize> {
        set.iter()
            .copied()
            .filter(|j| *j != i && self.room(turned, i, *j).is_finite())
            .collect()
    }

    fn pulled(&self, turned: Turned, i: usize, set: &Set, most: usize) -> Option<Set> {
        let mut found = Set::from([i]);
        let mut open = vec![i];
        while let Some(one) = open.pop() {
            for next in self.stops(turned, one, set) {
                if found.insert(next) {
                    open.push(next);
                }
            }
            if found.len() > most {
                return None;
            }
        }
        Some(found)
    }

    fn largest(&self, set: &Set) -> Option<usize> {
        let size = |i: &usize| self.size.get(*i).copied().unwrap_or(0.0);
        set.iter()
            .copied()
            .max_by(|a, b| size(a).total_cmp(&size(b)))
    }

    fn straight(&self, set: &Set) -> Option<Exit> {
        let base = self.largest(set);
        let mut best: Option<(Rank, Turned, Vec<Set>)> = None;
        for turned in self.turns() {
            let mut most = set.len() - 1;
            let mut groups: Vec<Set> = Vec::new();
            for i in set {
                let Some(found) = self.pulled(turned, *i, set, most) else {
                    continue;
                };
                if found.len() < most || groups.is_empty() {
                    most = found.len();
                    groups.retain(|group| group.len() <= most);
                }
                if !groups.contains(&found) {
                    groups.push(found);
                }
            }
            let holds = |group: &Set| base.is_some_and(|base| group.contains(&base));
            if groups.len() > 1 || groups.iter().any(|group| !holds(group)) {
                groups.retain(|group| !holds(group));
            }
            let Some(first) = groups.first() else {
                continue;
            };
            let rank = (first.len(), holds(first), set.len() - groups.len());
            if best.as_ref().is_none_or(|(known, ..)| rank < *known) {
                best = Some((rank, turned, groups));
            }
        }
        best.map(|(_, turned, groups)| Exit {
            groups,
            path: vec![self.vector(turned)],
        })
    }

    fn bent(&self, set: &Set) -> Option<Exit> {
        for i in set {
            let body = self.bodies.get(*i)?;
            for turned in self.turns() {
                let gap = set
                    .iter()
                    .filter(|j| *j != i)
                    .map(|j| self.room(turned, *i, *j))
                    .fold(f64::INFINITY, f64::min);
                if !gap.is_finite() || gap < MOVE {
                    continue;
                }
                let first = self.vector(turned);
                for part in TRIES {
                    let moved = body.shifted(first * (gap * part));
                    let free = self.free(&moved, *i, set);
                    let found = free.into_iter().find(|way| way.cross(first).size() >= SAME);
                    if let Some(second) = found {
                        return Some(Exit {
                            groups: vec![Set::from([*i])],
                            path: vec![first, second],
                        });
                    }
                }
            }
        }
        None
    }

    fn free(&self, moved: &Body, i: usize, set: &Set) -> Vec<V3> {
        let mut open = vec![(true, true); self.ways.len()];
        for j in set.iter().filter(|j| **j != i) {
            let Some(other) = self.bodies.get(*j) else {
                continue;
            };
            for (slot, room) in open.iter_mut().zip(rooms(moved, other, &self.ways)) {
                slot.0 &= !room.ahead.is_finite();
                slot.1 &= !room.behind.is_finite();
            }
            if open.iter().all(|(ahead, behind)| !ahead && !behind) {
                return Vec::new();
            }
        }
        let both = self.ways.iter().zip(open);
        both.flat_map(|(way, (ahead, behind))| {
            [ahead.then_some(*way), behind.then_some(-*way)]
                .into_iter()
                .flatten()
        })
        .collect()
    }

    fn names(&self, set: impl IntoIterator<Item = usize>) -> Vec<String> {
        set.into_iter()
            .filter_map(|i| self.bodies.get(i))
            .map(|body| body.path.clone())
            .collect()
    }

    fn clearance(&self, turned: Turned, i: usize, stops: &[usize]) -> f64 {
        stops
            .iter()
            .map(|j| self.room(turned, i, *j))
            .fold(f64::INFINITY, f64::min)
    }

    fn jammed(&self, set: &Set) -> Option<Stuck> {
        let base = self.largest(set);
        let tries = set.iter().filter(|i| Some(**i) != base).flat_map(|i| {
            self.turns().map(move |turned| {
                let stops = self.stops(turned, *i, set);
                let gap = self.clearance(turned, *i, &stops);
                (stops, gap, *i, turned)
            })
        });
        let (stops, _, i, turned) =
            tries.min_by(|(a_stops, a_gap, ..), (b_stops, b_gap, ..)| {
                a_stops
                    .len()
                    .cmp(&b_stops.len())
                    .then_with(|| b_gap.total_cmp(a_gap))
            })?;
        Some(Stuck {
            bodies: self.names(set.iter().copied()),
            nearest: self.names([i]).pop()?,
            along: Way::of(self.vector(turned)),
            stopped_by: self.names(stops),
        })
    }

    fn apart(&self, mut set: Set, stuck: &mut Vec<Stuck>) -> Vec<Step> {
        let mut out = Vec::new();
        while set.len() > 1 {
            let Some(exit) = self.straight(&set).or_else(|| self.bent(&set)) else {
                stuck.extend(self.jammed(&set));
                out.push(Step {
                    put: self.names(set.iter().copied()),
                    along: Vec::new(),
                    first: Vec::new(),
                });
                out.reverse();
                return out;
            };
            let along: Vec<Way> = exit.path.iter().rev().map(|way| Way::of(-*way)).collect();
            let mut single = Vec::new();
            for group in exit.groups {
                set.retain(|i| !group.contains(i));
                if group.len() == 1 {
                    single.extend(self.names(group));
                } else {
                    out.push(Step {
                        put: self.names(group.iter().copied()),
                        along: along.clone(),
                        first: self.apart(group, stuck),
                    });
                }
            }
            if !single.is_empty() {
                out.push(Step {
                    put: single,
                    along,
                    first: Vec::new(),
                });
            }
        }
        out.push(Step {
            put: self.names(set),
            along: Vec::new(),
            first: Vec::new(),
        });
        out.reverse();
        out
    }
}

impl Way {
    fn of(way: V3) -> Self {
        let neat = |x: f64| (x * 1000.0).round() / 1000.0 + 0.0;
        Self([neat(way.x), neat(way.y), neat(way.z)])
    }
}

pub(crate) struct Yard<'b> {
    design: &'b Design,
    bodies: &'b [Body],
    maze: OnceLock<Maze<'b>>,
}

impl<'b> Yard<'b> {
    pub(crate) const fn new(design: &'b Design, bodies: &'b [Body]) -> Self {
        Self {
            design,
            bodies,
            maze: OnceLock::new(),
        }
    }

    fn maze(&self) -> Option<&Maze<'b>> {
        if self.bodies.len() > MOST {
            return None;
        }
        if let Some(maze) = self.maze.get() {
            return Some(maze);
        }
        let built = Maze::new(self.design, self.bodies, WAYS);
        if let Err(_lost) = self.maze.set(built) {
            return self.maze.get();
        }
        self.maze.get()
    }

    pub(crate) fn order(&self) -> Order {
        let Some(maze) = self.maze() else {
            return Order {
                skipped: true,
                ..Order::default()
            };
        };
        let all = || (0..self.bodies.len()).collect();
        let mut stuck = Vec::new();
        let mut steps = maze.apart(all(), &mut stuck);
        if !stuck.is_empty() && ways(self.bodies, MORE_WAYS).len() > maze.ways.len() {
            let wide = Maze::new(self.design, self.bodies, MORE_WAYS);
            stuck.clear();
            steps = wide.apart(all(), &mut stuck);
        }
        Order {
            steps,
            stuck,
            skipped: false,
        }
    }

    pub(crate) fn left(&self, keep: &Set) -> Option<Set> {
        let maze = self.maze()?;
        let mut set: Set = (0..maze.bodies.len()).collect();
        loop {
            let most = set.len() - 1;
            let free = maze.turns().find_map(|turned| {
                let loose = set.iter().filter(|i| !keep.contains(i));
                loose
                    .filter_map(|i| maze.pulled(turned, *i, &set, most))
                    .find(|group| group.is_disjoint(keep))
            });
            let Some(group) = free else {
                return Some(set);
            };
            set.retain(|i| !group.contains(i));
        }
    }
}

pub(crate) fn order(design: &Design, bodies: &[Body]) -> Order {
    Yard::new(design, bodies).order()
}

pub(crate) fn labels(design: &Design) -> BTreeMap<&str, String> {
    let named = design.root.walk().filter_map(|node| {
        let name = node.fact("name")?.text()?;
        Some((node.path.as_str(), name.to_owned()))
    });
    named.collect()
}
