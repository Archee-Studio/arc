use std::f64::consts::{FRAC_PI_2, PI};

use arc_kernel::solid::{Body, Outline, Pose, Shape, Trim, V3, Vertex};

use super::ball::Bar;
use super::clip::{Clip, Lap, beyond, dies};
use super::face::Rim;
use super::heel::seam;

const NEAR: f64 = 1e-3;
const PEEK: f64 = 0.05;
const SLIM: f64 = 1e-4;
const STEPS: i32 = 48;
const HALVES: i32 = 44;
const BLUNT: f64 = 2.45;
const DEEP: [f64; 5] = [0.02, 0.25, 0.5, 0.75, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Short {
    Floor,
    Wall,
    Corner,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fill {
    pub(super) shape: Shape,
    pub(super) pose: Pose,
    pub(super) trims: Vec<Trim>,
}

impl Fill {
    pub(super) fn new(shape: Shape, pose: Pose) -> Self {
        Self {
            shape,
            pose,
            trims: Vec::new(),
        }
    }

    fn clipped(mut self, clips: &[Clip], size: f64) -> Self {
        let trims = clips.iter().map(|clip| clip.trim(&self.pose, size));
        self.trims.extend(trims.collect::<Vec<_>>());
        self
    }
}

#[derive(Debug, Default)]
pub(super) struct Made {
    pub(super) fills: Vec<Fill>,
    pub(super) heels: Vec<Fill>,
    pub(super) bars: Vec<Bar>,
    known: Vec<(V3, V3)>,
    left: Vec<(V3, V3)>,
    roomy: bool,
    any: bool,
}

impl Made {
    pub(super) fn next(&self) -> Self {
        Self {
            known: self.known.clone(),
            ..Self::default()
        }
    }

    pub(super) fn learn(&mut self, more: &Self) {
        self.known.clone_from(&more.known);
    }

    pub(super) fn join(&mut self, more: &Self) {
        self.known.extend_from_slice(&more.known);
        self.bars.extend_from_slice(&more.bars);
    }

    pub(super) const fn fits(&self) -> bool {
        self.roomy || !self.any
    }

    pub(super) fn whole(self) -> Result<Self, Short> {
        if self.any && !self.roomy {
            return Err(Short::Floor);
        }
        let met = |(a, b): &(V3, V3)| on(a.mix(*b, 0.5), &self.known);
        if self.left.iter().all(met) {
            Ok(self)
        } else {
            Err(Short::Wall)
        }
    }
}

fn on(p: V3, known: &[(V3, V3)]) -> bool {
    known.iter().any(|(a, b)| {
        let (way, size) = ((*b - *a).unit(), (*b - *a).size());
        let along = (p - *a).dot(way);
        (0.0..=size).contains(&along) && (p - *a - way * along).size() < 1e-5
    })
}

pub(super) struct Site<'b> {
    pub(super) own: &'b Body,
    pub(super) host: &'b Body,
    pub(super) rest: &'b Body,
    pub(super) r: f64,
}

#[derive(Clone, Copy, Debug)]
struct Profile {
    out: f64,
    up: f64,
    bulge: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) from: f64,
    pub(super) to: f64,
}

fn steps(run: Run) -> impl Iterator<Item = f64> {
    (0..=STEPS).map(move |index| {
        let part = (f64::from(index) / f64::from(STEPS)).clamp(SLIM, 1.0 - SLIM);
        (run.to - run.from).mul_add(part, run.from)
    })
}

fn halved(mut held: f64, mut lost: f64, holds: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..HALVES {
        let middle = f64::midpoint(held, lost);
        if holds(middle) {
            held = middle;
        } else {
            lost = middle;
        }
    }
    held
}

fn runs(rim: &Rim, holds: impl Fn(f64) -> bool) -> Vec<Run> {
    let mut count = STEPS;
    while f64::from(count) < rim.length() && count < 2000 {
        count *= 2;
    }
    let spots: Vec<f64> = (0..=count)
        .map(|index| (f64::from(index) / f64::from(count)).clamp(1e-7, 1.0 - 1e-7))
        .collect();
    let mut out: Vec<Run> = Vec::new();
    let mut before: Option<f64> = None;
    let mut start = None;
    for s in spots {
        match (start, holds(s)) {
            (None, true) => {
                start = Some(before.map_or(0.0, |lost| halved(s, lost, &holds)));
            }
            (Some(from), false) => {
                let to = before.map_or(s, |held| halved(held, s, &holds));
                out.push(Run { from, to });
                start = None;
            }
            _ => {}
        }
        before = Some(s);
    }
    out.extend(start.map(|from| Run { from, to: 1.0 }));
    out
}

fn filled(rim: &Rim, run: Run, known: &[(V3, V3)]) -> bool {
    rim.edge.round().is_none() && on(rim.at(f64::midpoint(run.from, run.to)), known)
}

fn corner(x: f64, y: f64, bulge: f64) -> Vertex {
    Vertex { x, y, bulge }
}

impl Site<'_> {
    fn reach(&self, lean: f64) -> f64 {
        self.r / (lean / 2.0).tan()
    }

    pub(super) fn touches(&self, rim: &Rim, s: f64) -> bool {
        let p = rim.at(s) + rim.out(s) * NEAR;
        self.host.contains(p - rim.up() * NEAR) && !self.rest.contains(p + rim.up() * NEAR)
    }

    fn buried(&self, rim: &Rim, s: f64) -> bool {
        let p = rim.at(s) + rim.out(s) * NEAR;
        self.host.contains(p - rim.up() * NEAR) && !self.host.contains(p + rim.up() * NEAR)
    }

    fn through(&self, rim: &Rim, found: Vec<Run>) -> Vec<Run> {
        let covered = |run: Run| steps(run).all(|s| self.buried(rim, s));
        let mut out: Vec<Run> = Vec::new();
        for run in found {
            let gap = out.last().map(|last| Run {
                from: last.to,
                to: run.from,
            });
            match (out.last_mut(), gap.filter(|gap| covered(*gap))) {
                (Some(last), Some(_)) => last.to = run.to,
                _ => out.push(run),
            }
        }
        out
    }

    fn capped(&self, rim: &Rim, run: Run) -> bool {
        let (from, to) = (rim.at(run.from), rim.at(run.to));
        let way = (to - from).unit();
        let ends = [(run.from, -way), (run.to, way)];
        rim.edge.round().is_none()
            && ends.into_iter().any(|(s, way)| {
                let p = rim.at(s) + (way + rim.out(s)) * PEEK;
                let (low, high) = (p - rim.up() * PEEK, p + rim.up() * PEEK);
                self.rest.contains(low) && !self.host.contains(low) && !self.rest.contains(high)
            })
    }

    fn stands(&self, rim: &Rim, s: f64) -> bool {
        let p = rim.at(s) - rim.out(s) * NEAR;
        !rim.upright() || self.own.contains(p + rim.up() * NEAR)
    }

    fn sinks(&self, rim: &Rim, run: Run) -> bool {
        let ends = [SLIM, 1.0 - SLIM].map(|part| (run.to - run.from).mul_add(part, run.from));
        rim.edge.round().is_none() && !ends.into_iter().all(|s| self.stands(rim, s))
    }

    fn bare(&self, at: V3, out: V3, up: V3, reach: f64) -> impl Iterator<Item = V3> {
        let spots = DEEP
            .iter()
            .map(move |part| at + out * reach.mul_add(*part, -NEAR).max(NEAR));
        spots.filter(move |p| {
            let (low, high) = (*p - up * NEAR, *p + up * NEAR);
            ![low, high]
                .into_iter()
                .any(|p| self.rest.contains(p) || self.own.contains(p))
        })
    }

    fn open(&self, rim: &Rim, s: f64, lean: f64) -> impl Iterator<Item = V3> {
        let reach = self.reach(lean);
        let (sin, cos) = lean.sin_cos();
        let (out, up) = (rim.out(s), rim.up());
        let way = out * cos + up * sin;
        let inner = out * -sin + up * cos;
        let from = rim.at(s) + inner * NEAR;
        let spots = DEEP
            .iter()
            .map(move |part| from + way * reach.mul_add(*part, -2.0 * NEAR).max(NEAR));
        spots.filter(|p| !self.own.contains(*p))
    }

    fn wall(&self, rim: &Rim, s: f64, lean: f64) -> bool {
        self.open(rim, s, lean).next().is_none()
    }

    fn clips(
        &self,
        lap: &Lap,
        (index, rim): (usize, &Rim),
        run: Run,
        lean: f64,
    ) -> (Vec<Clip>, bool) {
        let (reach, mut out, mut roomy) = (self.reach(lean), Vec::new(), false);
        for s in steps(run) {
            let (at, up) = (rim.at(s), rim.up());
            let floor = self.bare(at, rim.out(s), up, reach);
            let short = floor.map(|p| (p, true));
            let short = short.chain(self.open(rim, s, lean).map(|p| (p, false)));
            let mut full = true;
            for (p, floor) in short {
                full = false;
                if beyond(&out, p) {
                    continue;
                }
                out.extend(if floor {
                    lap.border(at, p)
                } else {
                    lap.slope(index, at, p)
                });
            }
            roomy = roomy || full;
        }
        (out, roomy)
    }

    fn dies(&self, rim: &Rim, s: f64, way: V3) -> bool {
        let r = self.r;
        let from = rim.at(s) - rim.out(s) * NEAR;
        DEEP.iter().all(|part| {
            let along = r * part.min(0.98);
            let high = r - r.mul_add(r, -(r - along).powi(2)).sqrt();
            let p = from + way * along + rim.up() * high.mul_add(0.99, 1e-6).max(1e-6);
            high < NEAR || self.own.contains(p)
        })
    }

    fn profile(&self, lean: f64) -> [Profile; 3] {
        let reach = self.reach(lean);
        let (sin, cos) = lean.sin_cos();
        let spot = |out: f64, up: f64, bulge: f64| Profile { out, up, bulge };
        [
            spot(0.0, 0.0, 0.0),
            spot(reach, 0.0, ((PI - lean) / 4.0).tan()),
            spot(reach * cos, reach * sin, 0.0),
        ]
    }

    fn straight(&self, rim: &Rim, run: Run, lean: f64) -> Fill {
        let (out, up) = (rim.out(0.5), rim.up());
        let x = out.cross(up);
        let (a, b) = (rim.at(run.from), rim.at(run.to));
        let at = if (b - a).dot(x) > 0.0 { a } else { b };
        let vertices = self.profile(lean).map(|p| corner(p.out, p.up, -p.bulge));
        let shape = Shape::Extrude {
            outline: Outline {
                vertices: vertices.to_vec(),
            },
            length: (b - a).size(),
        };
        Fill::new(shape, Pose::new(at, x, out))
    }

    fn spun(&self, pose: Pose, base: f64, (hand, lean): (f64, f64), sweep: f64) -> Fill {
        let spot = |p: Profile| corner(p.up, hand.mul_add(p.out, base), hand * p.bulge);
        let vertices = self.profile(lean).map(spot).to_vec();
        let outline = Outline { vertices };
        Fill::new(Shape::Turn { outline, sweep }, pose)
    }

    fn swept(&self, rim: &Rim, run: Run, lean: f64) -> Option<Fill> {
        let round = rim.edge.round()?;
        let center = rim.face.apply(V3::new(0.0, round.center.0, round.center.1));
        let part = round.sweep.abs() * (run.to - run.from);
        let (s, hand) = if round.sweep > 0.0 {
            (run.to, 1.0)
        } else {
            (run.from, -1.0)
        };
        let pose = Pose::new(center, rim.up(), (rim.at(s) - center).unit());
        Some(self.spun(pose, round.radius, (hand, lean), part))
    }

    fn fan(&self, at: V3, (one, two): (V3, V3), up: V3, clips: &[Clip]) -> Result<Fill, Short> {
        let sweep = one.cross(two).dot(up).atan2(one.dot(two));
        let (from, sweep) = if sweep < 0.0 {
            (two, -sweep)
        } else {
            (one, sweep)
        };
        let side = up.cross(from);
        for step in 0..=8 {
            let (sin, cos) = (sweep * (f64::from(step) / 8.0).clamp(0.01, 0.99)).sin_cos();
            let mut bare = self.bare(at, from * cos + side * sin, up, self.r);
            if bare.any(|p| !beyond(clips, p)) {
                return Err(Short::Floor);
            }
        }
        let pose = Pose::new(at, up, from);
        let fan = self.spun(pose, 0.0, (1.0, FRAC_PI_2), sweep);
        Ok(fan.clipped(clips, 8.0 * self.r))
    }

    fn inner(&self, rim: &Rim, turn: f64) -> f64 {
        if turn < -1e-6 {
            self.r * (-turn / 2.0).tan() / rim.length()
        } else {
            0.0
        }
    }

    fn ended(&self, rim: &Rim, run: &mut Run, end: f64) -> Result<Option<Fill>, Short> {
        let other = if end > 0.5 { run.from } else { run.to };
        let s = |part: f64| (other - end).mul_add(part, end);
        let way = (rim.at(end) - rim.at(other)).unit();
        let holds = |part: f64| self.wall(rim, s(part), FRAC_PI_2) && self.dies(rim, s(part), way);
        if self.wall(rim, s(SLIM), FRAC_PI_2) {
            return Ok(None);
        }
        let count = f64::from(STEPS);
        let mut first = (1..STEPS).map(|step| f64::from(step) / count);
        let part = first.find(|part| holds(*part)).ok_or(Short::Wall)?;
        let part = halved(part, part - 1.0 / count, holds);
        if end > 0.5 {
            run.to = s(part);
        } else {
            run.from = s(part);
        }
        let ways = (rim.out(0.5), way);
        self.fan(rim.at(s(part)), ways, rim.up(), &[]).map(Some)
    }

    fn checked(
        &self,
        rim: &Rim,
        run: Run,
        (lean, clips): (f64, &[Clip]),
        inner: (f64, f64),
    ) -> Result<(), Short> {
        let reach = self.reach(lean);
        let tight = rim.edge.round().is_some_and(|round| {
            let hollow = round.sweep < 0.0;
            hollow && reach > round.radius - NEAR
        });
        if tight || inner.0 + inner.1 > 1.0 + SLIM {
            return Err(Short::Corner);
        }
        for s in steps(run) {
            let (at, out, up) = (rim.at(s), rim.out(s), rim.up());
            if self.open(rim, s, lean).any(|p| !beyond(clips, p)) {
                return Err(Short::Wall);
            }
            if self.bare(at, out, up, reach).any(|p| !beyond(clips, p)) {
                return Err(Short::Floor);
            }
            let clear = s > inner.0 && s < 1.0 - inner.1;
            let met = |part: &f64| {
                let p = at + out * (2.0 * reach).mul_add(*part, -NEAR).max(NEAR);
                self.own.contains(p + up * NEAR)
            };
            if clear && DEEP.iter().any(met) {
                return Err(Short::Corner);
            }
        }
        Ok(())
    }

    fn settled(&self, rim: &Rim, run: Run, (lean, clips): (f64, &[Clip])) -> Option<Run> {
        let reach = self.reach(lean);
        let firm = |s: f64| {
            let mut bare = self.bare(rim.at(s), rim.out(s), rim.up(), reach);
            (run.from..=run.to).contains(&s) && bare.all(|p| beyond(clips, p))
        };
        let long = |run: &Run| run.to - run.from;
        let found = runs(rim, firm).into_iter();
        let most = found.max_by(|a, b| long(a).total_cmp(&long(b)))?;
        (rim.edge.round().is_none() && long(&most) * rim.length() > reach).then_some(most)
    }

    pub(super) fn fills(&self, lap: &Lap, made: &mut Made) -> Result<(), Short> {
        let rims = lap.own.as_slice();
        let count = rims.len();
        let found: Vec<Vec<Run>> = rims
            .iter()
            .map(|rim| match rim.lean.filter(|lean| *lean < BLUNT) {
                Some(_) => {
                    let found = runs(rim, |s| {
                        (rim.edge.round().is_some() || !lap.over(rim.at(s))) && self.touches(rim, s)
                    });
                    let mut found = self.through(rim, found);
                    found.retain(|run| !filled(rim, *run, &made.known));
                    found.retain(|run| !self.capped(rim, *run));
                    found.retain(|run| self.stands(rim, f64::midpoint(run.from, run.to)));
                    found
                }
                None => Vec::new(),
            })
            .collect();
        let starts = |index: usize| {
            let runs = found.get(index).and_then(|runs| runs.first());
            runs.is_some_and(|run| run.from <= 0.0)
        };
        for rim in rims.iter().filter(|rim| rim.edge.round().is_none()) {
            let met = |s: f64| lap.brimmed(rim.at(s)) && self.stands(rim, s);
            let met = runs(rim, met)
                .into_iter()
                .filter(|run| run.to - run.from > SLIM);
            made.heels.extend(met.map(|run| seam(rim, run)));
        }
        for (index, (rim, own)) in rims.iter().zip(&found).enumerate() {
            let (before, next) = ((index + count - 1) % count, (index + 1) % count);
            let (Some(lean), Some(prior), Some(after)) =
                (rim.lean, rims.get(before), rims.get(next))
            else {
                continue;
            };
            let inner = (self.inner(rim, prior.turn), self.inner(rim, rim.turn));
            for run in own {
                let mut run = *run;
                for (end, beside, met) in
                    [(0.0, prior, run.from <= 0.0), (1.0, after, run.to >= 1.0)]
                {
                    if met && rim.upright() && !beside.upright() {
                        let mut cut = run;
                        if let Ok(fill) = self.ended(rim, &mut cut, end) {
                            made.fills.extend(fill);
                            run = cut;
                        }
                    }
                }
                let (clips, full) = self.clips(lap, (index, rim), run, lean);
                made.roomy = made.roomy || full;
                if dies(&clips, rim.at(0.0)) && run.from < run.to / 2.0 {
                    run.from = 0.0;
                }
                if dies(&clips, rim.at(1.0)) && run.to > f64::midpoint(run.from, 1.0) {
                    run.to = 1.0;
                }
                let mut fits = self.checked(rim, run, (lean, &clips), inner);
                if let Some(inside) = self
                    .settled(rim, run, (lean, &clips))
                    .filter(|_| fits == Err(Short::Floor))
                {
                    run = inside;
                    fits = self.checked(rim, run, (lean, &clips), inner);
                }
                let line = (rim.at(run.from), rim.at(run.to));
                if fits == Err(Short::Wall) && self.sinks(rim, run) {
                    made.left.push(line);
                    continue;
                }
                fits?;
                if rim.edge.round().is_none() {
                    made.known.push(line);
                }
                made.any = true;
                for (end, beside) in [(0.0, prior), (1.0, after)] {
                    if let Some(heel) = self.heel(rim, run, (end, beside.length())) {
                        if end > 0.5 {
                            run.to = heel.to;
                        } else {
                            run.from = heel.to;
                        }
                        made.heels.push(heel.fill);
                    }
                }
                let round = rim.edge.round().map_or(0.0, |round| round.radius);
                let chord = (rim.at(run.from) - rim.at(run.to)).size();
                let size = 8.0_f64.mul_add(self.reach(lean), chord + round);
                match self.swept(rim, run, lean) {
                    Some(fill) => made.fills.push(fill.clipped(&clips, size)),
                    None => {
                        made.fills
                            .push(self.straight(rim, run, lean).clipped(&clips, size));
                        if rim.upright() && clips.is_empty() {
                            made.bars.push(Bar {
                                from: rim.at(run.from),
                                to: rim.at(run.to),
                                sides: [rim.out(0.5), rim.up()],
                                r: self.r,
                            });
                        }
                    }
                }
                let sharp = rim.turn > 1e-6 && rim.upright() && after.upright();
                if run.to >= 1.0 && sharp && starts(next) {
                    let ways = (rim.out(1.0), after.out(0.0));
                    made.fills
                        .push(self.fan(rim.at(1.0), ways, rim.up(), &clips)?);
                }
            }
        }
        Ok(())
    }
}
