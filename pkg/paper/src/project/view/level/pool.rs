use arc_kernel::solid::{Body, Box3, V3};

use crate::ink::flat::P2;
use crate::project::view::camera::Camera;
use crate::project::view::sight::Plane;

const BEHIND: f64 = 0.01;
const TURNS: [usize; 3] = [1, 2, 4];
const MOST: f64 = 0.6;
const ROWS: f64 = 1500.0;
const COARSE: f64 = 160.0;
const PLACES: [f64; 3] = [0.3, 0.5, 0.7];
const PROBES: u32 = 8;
const SLACK: f64 = 1.6;
const THIN: f64 = 1e-6;

pub(crate) type Span = (f64, f64);

#[derive(Clone, Copy, Debug)]
struct Slab {
    right: V3,
    up: V3,
    toward: V3,
    deep: f64,
}

impl Slab {
    fn at(&self, p: P2) -> V3 {
        self.right * p.x + self.up * p.y + self.toward * self.deep
    }

    fn cuts(&self, bounds: &Box3) -> bool {
        let (low, high) = ends(bounds, self.toward);
        low <= self.deep && self.deep <= high
    }
}

pub(crate) fn ends(bounds: &Box3, way: V3) -> Span {
    let along = bounds.corners().map(|p| p.dot(way));
    (
        along.into_iter().fold(f64::INFINITY, f64::min),
        along.into_iter().fold(f64::NEG_INFINITY, f64::max),
    )
}

fn joined(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for (low, high) in spans {
        match out.last_mut() {
            Some(last) if low <= last.1 + THIN => last.1 = last.1.max(high),
            _ => out.push((low, high)),
        }
    }
    out
}

fn shared(a: &[Span], b: &[Span]) -> Vec<Span> {
    let mut out = Vec::new();
    for (a_low, a_high) in a {
        for (b_low, b_high) in b {
            let (low, high) = (a_low.max(*b_low), a_high.min(*b_high));
            if high - low > THIN {
                out.push((low, high));
            }
        }
    }
    out
}

fn inside(spans: &[Span], x: f64) -> bool {
    spans.iter().any(|(low, high)| *low <= x && x <= *high)
}

struct Scan<'a> {
    slab: Slab,
    near: Vec<(usize, &'a Body, Span)>,
    wide: Span,
    top: f64,
    step: f64,
    free: Vec<Vec<Span>>,
}

fn air(slab: &Slab, near: &[(usize, &Body, Span)], wide: Span, y: f64) -> Vec<Span> {
    let from = slab.at(P2::new(wide.0, y));
    let mut hits = Vec::new();
    let mut solid = Vec::new();
    for (_, body, tall) in near {
        if y < tall.0 || y > tall.1 {
            continue;
        }
        body.spans_into(from, slab.right, &mut hits);
        solid.extend(hits.iter().map(|(a, b)| (wide.0 + a, wide.0 + b)));
    }
    let mut out = Vec::new();
    let mut start = wide.0;
    for (low, high) in joined(solid) {
        if low > start + THIN {
            out.push((start, low.min(wide.1)));
        }
        start = start.max(high);
    }
    if start < wide.1 {
        out.push((start, wide.1));
    }
    out
}

impl<'a> Scan<'a> {
    fn new(bodies: &'a [Body], slab: Slab, all: &Box3, top: f64, step: f64) -> Self {
        let near: Vec<_> = bodies
            .iter()
            .enumerate()
            .filter_map(|(index, body)| {
                let bounds = body.bounds()?;
                let tall = ends(&bounds, slab.up);
                (slab.cuts(&bounds) && tall.0 < top).then_some((index, body, tall))
            })
            .collect();
        let edge = 12.0 * step;
        let (left, right) = ends(all, slab.right);
        let wide = (left - edge, right + edge);
        let floor = ends(all, slab.up).0 - edge;
        let mut free = Vec::new();
        let mut y = top - step / 2.0;
        while y > floor {
            free.push(air(&slab, &near, wide, y));
            y -= step;
        }
        Self {
            slab,
            near,
            wide,
            top,
            step,
            free,
        }
    }

    fn pools(&self, turn: usize) -> Vec<Pool> {
        let shrink = self.step * f64::from(u32::try_from(turn).unwrap_or(1));
        let last = self.free.len().saturating_sub(1);
        let core: Vec<Vec<Span>> = (0..self.free.len())
            .map(|row| {
                let rows = row.saturating_sub(turn)..=(row + turn).min(last);
                let mut near = self.free.get(rows).unwrap_or(&[]).iter();
                let first = near.next().cloned().unwrap_or_default();
                let held = near.fold(first, |held, next| shared(&held, next));
                held.into_iter()
                    .map(|(low, high)| (low + shrink, high - shrink))
                    .filter(|(low, high)| high > low)
                    .collect()
            })
            .collect();
        let mut group: Vec<usize> = Vec::new();
        let mut names: Vec<Vec<usize>> = Vec::with_capacity(core.len());
        for (row, spans) in core.iter().enumerate() {
            let above = row
                .checked_sub(1)
                .and_then(|row| Some((core.get(row)?, names.get(row)?)));
            let mut own = Vec::with_capacity(spans.len());
            for (low, high) in spans {
                let mine = group.len();
                group.push(mine);
                if let Some((spans, names)) = above {
                    for ((a, b), name) in spans.iter().zip(names) {
                        if low.max(*a) < high.min(*b) {
                            tie(&mut group, mine, *name);
                        }
                    }
                }
                own.push(mine);
            }
            names.push(own);
        }
        let mut out: Vec<(usize, bool, Pool)> = Vec::new();
        for (row, (spans, names)) in core.iter().zip(&names).enumerate() {
            for (span, name) in spans.iter().zip(names) {
                let head = root(&mut group, *name);
                let loose = row == last
                    || span.0 <= self.wide.0 + shrink + THIN
                    || span.1 >= self.wide.1 - shrink - THIN;
                let known = out.iter().position(|(known, ..)| *known == head);
                let at = known.unwrap_or_else(|| {
                    out.push((head, false, self.pool(shrink)));
                    out.len() - 1
                });
                if let Some((_, open, pool)) = out.get_mut(at) {
                    *open |= loose;
                    pool.put(row, *span);
                }
            }
        }
        out.into_iter()
            .filter(|(_, open, _)| !open)
            .map(|(_, _, pool)| pool)
            .collect()
    }

    fn pool(&self, shrink: f64) -> Pool {
        Pool {
            slab: self.slab,
            near: self.near.iter().map(|(index, ..)| *index).collect(),
            wide: self.wide,
            top: self.top,
            step: self.step,
            shrink,
            core: vec![Vec::new(); self.free.len()],
            area: 0.0,
        }
    }

    fn best(&self, pick: impl Fn(Vec<Pool>) -> Vec<Pool>) -> Vec<Pool> {
        let tries = TURNS.map(|turn| pick(self.pools(turn)));
        let area = |pools: &[Pool]| pools.iter().map(|pool| pool.area).sum::<f64>();
        let most = tries.iter().map(|pools| area(pools)).fold(0.0, f64::max);
        tries
            .into_iter()
            .find(|pools| !pools.is_empty() && area(pools) >= MOST * most)
            .unwrap_or_default()
    }
}

fn root(group: &mut [usize], mut name: usize) -> usize {
    while let Some(up) = group.get(name).copied().filter(|up| *up != name) {
        let next = group.get(up).copied().unwrap_or(up);
        if let Some(own) = group.get_mut(name) {
            *own = next;
        }
        name = next;
    }
    name
}

fn tie(group: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(group, a), root(group, b));
    if let Some(own) = group.get_mut(a.max(b)) {
        *own = a.min(b);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Pool {
    slab: Slab,
    near: Vec<usize>,
    wide: Span,
    top: f64,
    step: f64,
    shrink: f64,
    core: Vec<Vec<Span>>,
    area: f64,
}

impl Pool {
    fn put(&mut self, row: usize, span: Span) {
        self.area += (span.1 - span.0) * self.step;
        if let Some(own) = self.core.get_mut(row) {
            own.push(span);
        }
    }

    fn rows(&self) -> impl Iterator<Item = (f64, &Vec<Span>)> {
        let heights = std::iter::successors(Some(self.top - self.step / 2.0), |y| Some(y - self.step));
        heights.zip(&self.core)
    }

    fn deep_in(&self, p: P2) -> bool {
        self.rows()
            .any(|(y, spans)| (y - p.y).abs() <= self.step / 2.0 + THIN && inside(spans, p.x))
    }

    fn around(&self, y: f64) -> Vec<Span> {
        let tall = self.shrink + 0.6 * self.step;
        let wide = SLACK * self.shrink;
        let rows = self.rows().filter(|(own, _)| (own - y).abs() <= tall);
        joined(
            rows.flat_map(|(_, spans)| spans)
                .map(|(low, high)| (low - wide, high + wide))
                .collect(),
        )
    }

    pub(crate) fn spans(&self, bodies: &[Body], y: f64) -> Vec<Span> {
        let near: Vec<_> = self
            .near
            .iter()
            .filter_map(|index| {
                let body = bodies.get(*index)?;
                Some((*index, body, ends(&body.bounds()?, self.slab.up)))
            })
            .collect();
        shared(&air(&self.slab, &near, self.wide, y), &self.around(y))
    }

    pub(crate) fn dry(&self, bodies: &[Body], p: P2) -> bool {
        let at = self.slab.at(p);
        !bodies.iter().any(|body| body.contains(at))
    }

    pub(crate) fn holds(&self, bodies: &[Body], p: P2) -> bool {
        let at = self.slab.at(p);
        let mut near = self.near.iter().filter_map(|index| bodies.get(*index));
        inside(&self.around(p.y), p.x) && !near.any(|body| body.contains(at))
    }

    pub(crate) fn reach(&self) -> Option<(P2, P2)> {
        let mut rows = self.rows().filter(|(_, spans)| !spans.is_empty());
        let (high, _) = rows.next()?;
        let low = rows.last().map_or(high, |(y, _)| y);
        let spans = self.core.iter().flatten();
        let (left, right) = spans.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), span| {
            (low.min(span.0), high.max(span.1))
        });
        let by = SLACK * self.shrink;
        let high = (high + by).min(self.top);
        Some((P2::new(left - by, low - by), P2::new(right + by, high)))
    }

    fn lies(&self, within: &Box3) -> bool {
        self.reach().is_some_and(|(low, high)| {
            within.holds(self.slab.at(low.mix(high, 0.5)), self.shrink)
        })
    }

    fn joins(&self, other: &Self, bodies: &[Body]) -> bool {
        let (own, far) = (&self.slab, &other.slab);
        let slope = own.right.dot(far.toward);
        if slope.abs() > 1e-3 {
            let x = far.toward.dot(own.toward).mul_add(-own.deep, far.deep) / slope;
            return self.rows().any(|(y, spans)| {
                inside(spans, x) && other.deep_in(P2::new(own.at(P2::new(x, y)).dot(far.right), y))
            });
        }
        let gap = far.deep - own.toward.dot(far.toward) * own.deep;
        let way = if gap < 0.0 { -far.toward } else { far.toward };
        let clear = |from: V3| {
            !bodies.iter().any(|body| {
                body.bounds().is_some_and(|b| b.hit(from, way))
                    && body.spans(from, way).iter().any(|(a, b)| *b > 0.0 && *a < gap.abs())
            })
        };
        let full = self.core.iter().filter(|spans| !spans.is_empty()).count();
        let stride = (full / usize::try_from(PROBES).unwrap_or(1)).max(1);
        let rows = self.rows().filter(|(_, spans)| !spans.is_empty());
        rows.step_by(stride).any(|(y, spans)| {
            spans.iter().any(|(low, high)| {
                (0..PROBES).any(|probe| {
                    let t = (f64::from(probe) + 0.5) / f64::from(PROBES);
                    let from = own.at(P2::new((high - low).mul_add(t, *low), y));
                    other.deep_in(P2::new(from.dot(far.right), y)) && clear(from)
                })
            })
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    all: Option<Box3>,
    known: Vec<Pool>,
}

impl Room {
    pub(crate) fn find(bodies: &[Body], own: Option<Box3>, up: V3, top: f64) -> Self {
        let bounds = bodies.iter().filter_map(Body::bounds);
        let Some(all) = bounds.reduce(|a, b| a.joined(&b)) else {
            return Self::default();
        };
        let within = own.unwrap_or(all);
        let step = (top - ends(&all, up).0) / COARSE;
        if step <= 0.0 {
            return Self::default();
        }
        let seed = if up.x.abs() < 0.9 { V3::X } else { V3::Y };
        let u = up.cross(seed).unit();
        let v = up.cross(u).unit();
        let mut found: Vec<Pool> = Vec::new();
        for (right, toward) in [(u, v), (v, u)] {
            let (low, high) = ends(&within, toward);
            for place in PLACES {
                let slab = Slab {
                    right,
                    up,
                    toward,
                    deep: (high - low).mul_add(place, low),
                };
                let scan = Scan::new(bodies, slab, &all, top, step);
                found.extend(scan.best(|mut pools| {
                    pools.retain(|pool| pool.lies(&within));
                    pools
                }));
            }
        }
        let Some(first) = (0..found.len()).max_by(|a, b| {
            let area = |at: &usize| found.get(*at).map_or(0.0, |pool| pool.area);
            area(a).total_cmp(&area(b))
        }) else {
            return Self::default();
        };
        let mut known = vec![found.swap_remove(first)];
        while let Some(at) = found
            .iter()
            .position(|pool| known.iter().any(|own| pool.joins(own, bodies)))
        {
            known.push(found.swap_remove(at));
        }
        Self {
            all: Some(all),
            known,
        }
    }

    pub(crate) fn pools(
        &self,
        bodies: &[Body],
        (camera, plane): (&Camera, Plane),
        top: f64,
        fine: f64,
    ) -> Vec<Pool> {
        let Some(all) = self.all.as_ref().filter(|_| !self.known.is_empty()) else {
            return Vec::new();
        };
        let slab = Slab {
            right: camera.right,
            up: camera.up,
            toward: camera.toward,
            deep: camera.toward.dot(plane.at) - BEHIND,
        };
        let step = fine.max(all.size().size() / ROWS);
        Scan::new(bodies, slab, all, top, step).best(|mut pools| {
            pools.retain(|pool| self.known.iter().any(|own| pool.joins(own, bodies)));
            pools
        })
    }
}

#[cfg(test)]
mod tests {
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

    use super::Room;
    use crate::project::view::camera::Camera;
    use crate::project::view::sight::Plane;

    fn rounded_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Outline {
        let bulge = (std::f64::consts::FRAC_PI_4 / 2.0).tan();
        let v = |x, y, bulge| Vertex { x, y, bulge };
        Outline {
            vertices: vec![
                v(x0 + r, y0, 0.0),
                v(x1 - r, y0, bulge),
                v(x1, y0 + r, 0.0),
                v(x1, y1 - r, bulge),
                v(x1 - r, y1, 0.0),
                v(x0 + r, y1, bulge),
                v(x0, y1 - r, 0.0),
                v(x0, y0 + r, bulge),
            ],
        }
    }

    fn hollow_walls(outer: Leaf) -> Body {
        let cavity = Leaf::new(
            "housing.room",
            Shape::Extrude {
                outline: Outline::polygon(&[(10.0, 10.0), (90.0, 10.0), (90.0, 70.0), (10.0, 70.0)]),
                length: 55.0,
            },
            Pose::new(V3::new(0.0, 0.0, -50.0), V3::Z, V3::X),
        )
        .hole();
        Body {
            path: "housing.base".to_owned(),
            leaves: vec![outer, cavity],
        }
    }

    #[test]
    fn finds_cavity_for_walls_extruded_along_any_axis() {
        let cases = [
            Leaf::new(
                "housing.walls_x",
                Shape::Extrude {
                    outline: Outline::polygon(&[(0.0, 0.0), (80.0, 0.0), (80.0, 60.0), (0.0, 60.0)]),
                    length: 100.0,
                },
                Pose::new(V3::new(0.0, 0.0, -60.0), V3::X, V3::Y),
            ),
            Leaf::new(
                "housing.walls_y",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (0.0, -60.0),
                        (100.0, -60.0),
                        (100.0, 0.0),
                        (0.0, 0.0),
                    ]),
                    length: 80.0,
                },
                Pose::new(V3::new(0.0, 80.0, 0.0), -V3::Y, V3::X),
            ),
            Leaf::new(
                "housing.walls_z_up",
                Shape::Extrude {
                    outline: rounded_rect(0.0, 0.0, 100.0, 80.0, 15.0),
                    length: 60.0,
                },
                Pose::new(V3::new(0.0, 0.0, -60.0), V3::Z, V3::X),
            ),
            Leaf::new(
                "housing.walls_z_down",
                Shape::Extrude {
                    outline: rounded_rect(0.0, -80.0, 100.0, 0.0, 15.0),
                    length: 60.0,
                },
                Pose::new(V3::new(0.0, 0.0, 0.0), -V3::Z, V3::X),
            ),
        ];
        let Some(camera) = Camera::named("front") else {
            return;
        };
        let plane = Plane {
            at: V3::new(0.0, 40.0, 0.0),
            toward: camera.toward,
        };
        for outer in cases {
            let bodies = [hollow_walls(outer)];
            let room = Room::find(&bodies, None, V3::Z, -20.0);
            assert!(!room.known.is_empty());
            let pools = room.pools(&bodies, (&camera, plane), -20.0, 0.5);
            assert_eq!(pools.len(), 1);
            let spans = pools.first().map(|p| p.spans(&bodies, -35.0)).unwrap_or_default();
            assert_eq!(spans.len(), 1);
            let (low, high) = spans.first().copied().unwrap_or((0.0, 0.0));
            assert!((low - 10.0).abs() < 0.5 && (high - 90.0).abs() < 0.5);
        }
    }
}
