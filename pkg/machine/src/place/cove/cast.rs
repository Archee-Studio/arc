use arc_kernel::solid::{Body, Box3, Leaf, Pose, V3};

use super::super::Placer;
use super::super::helpers::resolve_export_chain;
use super::super::spot::Spot;
use super::super::things::Things;
use super::super::types::{Found, Placed, parse_path};
use super::ball::{Bar, corners};
use super::clip::Lap;
use super::ends::{Metal, Pair, shut, sound};
use super::face::Rim;
use super::fill::{Fill, Site};
use super::made::Made;
use super::{One, faces, laps, part};
use crate::value::Value;

const LADDER: [f64; 8] = [10.0, 8.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
const SHARE: f64 = 0.4;
const PASSES: usize = 4;
const THIN: f64 = 1.25;
const NEAR: f64 = 0.01;
const RISE: f64 = 0.5;
const HIGHS: [f64; 5] = [0.5, 6.0, 12.0, 24.0, 48.0];
const LEAN: f64 = 0.2;
const SPOTS: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
const CELLS: [f64; 7] = [0.02, 0.18, 0.34, 0.5, 0.66, 0.82, 0.98];

pub(super) struct Flat {
    child: usize,
    face: Pose,
}

impl Flat {
    fn same(&self, child: usize, at: V3, out: V3) -> bool {
        self.child == child
            && (self.face.x - out).size() < 1e-6
            && out.dot(self.face.at - at).abs() < 1e-6
    }
}

pub(super) struct Pairs {
    pub(super) said: Vec<(usize, usize)>,
    pub(super) plain: Vec<usize>,
    pub(super) blent: Vec<(usize, usize)>,
    pub(super) on: Vec<(usize, usize)>,
}

impl Pairs {
    fn taken(&self, ones: &[One], one: &One, other: &One) -> bool {
        let named = self.blent.iter().filter_map(|(a, b)| match one.child {
            child if child == *a => Some(*b),
            child if child == *b => Some(*a),
            _ => None,
        });
        let own = faces(other);
        named.into_iter().any(|named| {
            let bodies = ones.iter().filter(|one| one.child == named);
            let mut planes = bodies.flat_map(faces).filter(|plane| crosses(one, plane));
            planes.any(|plane| own.iter().any(|face| level(&plane, face)))
        })
    }
}

fn level(a: &Pose, b: &Pose) -> bool {
    (a.x - b.x).size() < 1e-6 && a.x.dot(b.at - a.at).abs() < 1e-6
}

fn crosses(one: &One, plane: &Pose) -> bool {
    one.body.bounds().is_some_and(|span| {
        let (middle, half) = (span.low.mix(span.high, 0.5), (span.high - span.low) * 0.5);
        let x = plane.x;
        let wide = half
            .x
            .mul_add(x.x.abs(), half.y.mul_add(x.y.abs(), half.z * x.z.abs()));
        x.dot(middle - plane.at).abs() < wide + 1e-6
    })
}

pub(super) struct Cast {
    pub(super) child: usize,
    pub(super) r: f64,
    pub(super) fills: Vec<Fill>,
    pub(super) heels: Vec<Fill>,
    pub(super) bars: Vec<Bar>,
}

fn middle(mut found: Vec<f64>) -> Option<f64> {
    found.sort_by(f64::total_cmp);
    found.get(found.len() / 2).copied()
}

fn deep(one: &One, holes: &[Leaf], (from, way): (V3, V3), slack: f64) -> Option<f64> {
    let near = one.body.bounds()?;
    let mut leaves = one.body.leaves.clone();
    let cuts = holes.iter().filter(|hole| hole.bounds.meets(&near, 1e-6));
    leaves.extend(cuts.cloned());
    let spans = part(leaves).spans(from, way);
    let first = spans.iter().find(|(_, to)| *to > 2.0 * NEAR)?;
    (first.0 < slack).then_some(first.1 - first.0.max(0.0))
}

fn wall((own, host): (&One, &One), holes: &[Leaf], site: &Site<'_>, lap: &Lap) -> Option<f64> {
    let (mut thin, mut under): (Option<f64>, Vec<f64>) = (None, Vec::new());
    for rim in &lap.own {
        let met: Vec<f64> = SPOTS
            .into_iter()
            .filter(|s| site.touches(rim, *s))
            .collect();
        let spots = |s: &f64| (rim.at(*s), rim.out(*s), rim.up());
        for high in HIGHS {
            let sides = met.iter().map(spots).filter_map(|(at, out, up)| {
                let from = at + out * (LEAN * high) + up * high;
                deep(own, holes, (from, -out), high.mul_add(2.0 * LEAN, NEAR))
            });
            let side = middle(sides.collect());
            thin = [thin, side].into_iter().flatten().reduce(f64::min);
        }
        let floors = met.iter().map(spots);
        under.extend(floors.filter_map(|(at, out, up)| {
            deep(host, holes, (at + out * RISE + up * NEAR, -up), 2.0 * NEAR)
        }));
    }
    let under = middle(under)?;
    Some(thin.map_or(under, |thin| thin.min(under)))
}

fn sized(wall: f64) -> Option<f64> {
    let far = |r: &f64| wall.mul_add(-SHARE, *r).abs();
    let found = LADDER.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    found.filter(|_| wall >= THIN)
}

fn shared(a: &Box3, b: &Box3) -> impl Iterator<Item = V3> {
    let low = V3::new(
        a.low.x.max(b.low.x),
        a.low.y.max(b.low.y),
        a.low.z.max(b.low.z),
    );
    let high = V3::new(
        a.high.x.min(b.high.x),
        a.high.y.min(b.high.y),
        a.high.z.min(b.high.z),
    );
    let mix = |low: f64, high: f64, part: f64| (high - low).mul_add(part, low);
    CELLS.into_iter().flat_map(move |x| {
        CELLS.into_iter().flat_map(move |y| {
            CELLS.into_iter().map(move |z| {
                V3::new(
                    mix(low.x, high.x, x),
                    mix(low.y, high.y, y),
                    mix(low.z, high.z, z),
                )
            })
        })
    })
}

fn clear(fills: &[Fill], holes: &[Leaf]) -> bool {
    fills.iter().all(|fill| {
        let leaf = Leaf::new(String::new(), fill.shape.clone(), fill.pose).trimmed(&fill.trims);
        let mut near = holes
            .iter()
            .filter(|hole| hole.bounds.meets(&leaf.bounds, 0.0));
        !near.any(|hole| {
            shared(&hole.bounds, &leaf.bounds).any(|p| hole.contains(p) && leaf.contains(p))
        })
    })
}

fn fitted(
    site: &mut Site<'_>,
    lap: &Lap,
    holes: &[Leaf],
    (most, known, lost): (f64, &Made, &[(usize, f64)]),
) -> Option<(f64, Made)> {
    let mut found: Option<(f64, Made)> = None;
    let less = LADDER.into_iter().filter(|r| *r < most);
    for r in std::iter::once(most).chain(less) {
        site.r = r;
        let mut made = known.next();
        made.lost = lost.to_vec();
        if site.fills(lap, &mut made).is_err() || !made.fits() || !sound(&made) {
            continue;
        }
        if made.fills.is_empty() || clear(&made.fills, holes) {
            return Some((r, made));
        }
        found = found.or(Some((r, made)));
    }
    found
}

fn bared(lap: &Lap, own: usize, flats: &[Flat]) -> Lap {
    let cut = |rim: &Rim| {
        rim.upright()
            && rim.edge.round().is_none()
            && flats
                .iter()
                .any(|flat| flat.same(own, rim.at(0.5), rim.out(0.5)))
    };
    let count = lap.own.len();
    let sharp = |index: usize| {
        let (rim, next) = (lap.own.get(index), lap.own.get((index + 1) % count.max(1)));
        rim.zip(next)
            .is_some_and(|(rim, next)| rim.turn > 1e-6 && !(rim.upright() && next.upright()))
    };
    let own = lap.own.iter().enumerate().map(|(index, rim)| Rim {
        lean: rim.lean.filter(|_| !cut(rim)),
        still: !rim.upright() && (sharp(index) || sharp((index + count - 1) % count)),
        ..*rim
    });
    Lap {
        own: own.collect(),
        ..lap.clone()
    }
}

struct Nest<'o> {
    own: &'o One,
    host: &'o One,
    rest: Body,
    lap: Lap,
    most: f64,
    made: Option<(f64, Made)>,
    lost: Vec<(usize, f64)>,
}

fn nests<'o>(ones: &'o [One], holes: &[Leaf], flats: &[Flat], pairs: &Pairs) -> Vec<Nest<'o>> {
    let mut out = Vec::new();
    let solid: Vec<(&One, Box3)> = ones
        .iter()
        .filter(|one| !one.cut)
        .filter_map(|one| Some((one, one.body.bounds()?)))
        .collect();
    let reach = 2.0 * LADDER.into_iter().fold(0.0, f64::max);
    for (index, (one, near)) in solid.iter().enumerate() {
        for (other, (two, far)) in solid.iter().enumerate().skip(index + 1) {
            let pair = (one.child.min(two.child), one.child.max(two.child));
            if pair.0 == pair.1
                || pairs.plain.iter().any(|at| *at == pair.0 || *at == pair.1)
                || pairs.said.contains(&pair)
                || pairs.blent.contains(&pair)
                || !near.meets(far, 1e-6)
                || pairs.taken(ones, one, two)
                || pairs.taken(ones, two, one)
            {
                continue;
            }
            let mut ways = [(other, two, one), (index, one, two)];
            if pairs.on.contains(&(one.child, two.child)) {
                ways.reverse();
            }
            for (at, own, host) in ways {
                let rest = solid.iter().enumerate().filter(|(step, _)| *step != at);
                let rest = rest.flat_map(|(_, (one, _))| &one.body.leaves);
                let rest = rest
                    .filter(|leaf| leaf.bounds.meets(near, reach) && leaf.bounds.meets(far, reach));
                let rest = part(rest.cloned().collect());
                for lap in laps(&own.body, host) {
                    let flat = lap.own.first().is_none_or(|rim| {
                        let mut flats = flats.iter();
                        flats.any(|flat| flat.same(host.child, rim.at(0.5), rim.up()))
                    });
                    if flat || !lap.brim.is_empty() {
                        continue;
                    }
                    let site = Site {
                        own: &own.body,
                        host: &host.body,
                        rest: &rest,
                        r: 0.0,
                    };
                    let lap = bared(&lap, own.child, flats);
                    if let Some(most) = wall((own, host), holes, &site, &lap).and_then(sized) {
                        out.push(Nest {
                            own,
                            host,
                            rest: rest.clone(),
                            lap,
                            most,
                            made: None,
                            lost: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    out
}

fn fill(nests: &mut [Nest<'_>], holes: &[Leaf], typed: &Made) {
    let mut known = typed.next();
    for nest in nests {
        let mut site = Site {
            own: &nest.own.body,
            host: &nest.host.body,
            rest: &nest.rest,
            r: 0.0,
        };
        nest.made = fitted(&mut site, &nest.lap, holes, (nest.most, &known, &nest.lost));
        if let Some((_, made)) = &nest.made {
            known.learn(made);
        }
    }
}

fn evened(nests: &mut [Nest<'_>], typed: &[Bar]) -> bool {
    let mut bars: Vec<(Option<usize>, Bar)> = typed.iter().map(|bar| (None, *bar)).collect();
    for (index, nest) in nests.iter().enumerate() {
        let made = nest.made.iter().flat_map(|(_, made)| &made.bars);
        bars.extend(made.map(|bar| (Some(index), *bar)));
    }
    let only: Vec<Bar> = bars.iter().map(|(_, bar)| *bar).collect();
    let mut wants: Vec<(usize, f64)> = Vec::new();
    for corner in corners(&only) {
        let met = corner.into_iter().filter_map(|at| bars.get(at));
        let met: Vec<&(Option<usize>, Bar)> = met.collect();
        let given = met
            .iter()
            .filter(|(nest, _)| nest.is_none())
            .map(|(_, bar)| bar.r);
        let least = met.iter().map(|(_, bar)| bar.r).reduce(f64::min);
        let Some(r) = given.reduce(f64::min).or(least) else {
            continue;
        };
        let uneven = met.iter().filter(|(_, bar)| (bar.r - r).abs() > 1e-9);
        wants.extend(uneven.filter_map(|(nest, _)| Some(((*nest)?, r))));
    }
    for (at, r) in &wants {
        if let Some(nest) = nests.get_mut(*at) {
            nest.most = *r;
        }
    }
    !wants.is_empty()
}

pub(super) fn casts(
    ones: &[One],
    holes: &[Leaf],
    flats: &[Flat],
    pairs: &Pairs,
    typed: &Made,
) -> Vec<Cast> {
    let mut nests = nests(ones, holes, flats, pairs);
    let solid = ones.iter().filter(|one| !one.cut);
    let metal = Metal {
        bodies: solid.map(|one| &one.body).collect(),
        fills: typed.leaves(),
        holes,
    };
    loop {
        fill(&mut nests, holes, typed);
        for _ in 0..PASSES {
            if !evened(&mut nests, &typed.bars) {
                break;
            }
            fill(&mut nests, holes, typed);
        }
        let mades = nests.iter_mut().filter_map(|nest| {
            let (own, host) = (nest.own.child, nest.host.child);
            let made = &mut nest.made.as_mut()?.1;
            Some(((own.min(host), own.max(host)), made))
        });
        let mut mades: Vec<(Pair, &mut Made)> = mades.collect();
        if shut(&mut mades, &typed.bars, &metal) {
            break;
        }
        for nest in &mut nests {
            if let Some((_, made)) = &nest.made {
                nest.lost.clone_from(&made.lost);
            }
        }
    }
    let found = nests.into_iter().filter_map(|nest| {
        let (r, made) = nest.made.filter(|(_, made)| !made.fills.is_empty())?;
        Some(Cast {
            child: nest.own.child,
            r,
            fills: made.fills,
            heels: made.heels,
            bars: made.bars,
        })
    });
    found.collect()
}

impl Placer<'_> {
    pub(in crate::place) fn cast(&self, id: usize) -> Found<bool> {
        let mut at = id;
        loop {
            let entry = self.entry(at)?;
            let kind = match entry.fact("cad") {
                Some(Value::Record(fields)) => fields.iter().find(|(name, _)| name == "kind"),
                _ => None,
            };
            if let Some(kind) = kind.and_then(|(_, value)| value.text()) {
                return Ok(kind == "cast");
            }
            match entry.home.filter(|_| entry.fused) {
                Some(home) => at = home,
                None => return Ok(false),
            }
        }
    }

    pub(super) fn standing(&self, id: usize, placed: &Placed) -> Found<Vec<(usize, usize)>> {
        let scope = &self.entry(id)?.path;
        let each = placed.children.iter().enumerate();
        let found = each.filter_map(|(index, child)| {
            let host = child.host.as_ref()?.strip_prefix(scope.as_str())?;
            let host = parse_path(host);
            Some((index, *placed.positions.get(host.first()?)?))
        });
        Ok(found.collect())
    }

    fn follow(&self, mut at: usize, raw: &str) -> Found<Vec<String>> {
        let (mut path, mut out) = (parse_path(raw), Vec::new());
        for _ in 0..64 {
            let Some((first, rest)) = path.split_first() else {
                break;
            };
            let entry = self.entry(at)?;
            if let Some(target) = resolve_export_chain(&entry.exports, first) {
                path = parse_path(&target)
                    .into_iter()
                    .chain(rest.iter().cloned())
                    .collect();
                continue;
            }
            let mut next = None;
            for &child in &entry.children {
                if self.entry(child)?.name == *first {
                    next = Some(child);
                }
            }
            out.push(first.clone());
            let Some(next) = next else {
                out.extend(rest.iter().cloned());
                break;
            };
            (at, path) = (next, rest.to_vec());
        }
        Ok(out)
    }

    fn metal(&self, home: usize, path: &[String]) -> Found<bool> {
        for &child in &self.entry(home)?.children {
            let entry = self.entry(child)?;
            if path.first() == Some(&entry.name) {
                return Ok(entry.solid || entry.fused);
            }
        }
        Ok(true)
    }

    pub(super) fn flats(&self, id: usize, placed: &Placed, things: &Things) -> Found<Vec<Flat>> {
        let (mut out, mut names): (Vec<Flat>, Vec<String>) = (Vec::new(), Vec::new());
        let mut at = Some(id);
        while let Some(home) = at {
            for join in &self.entry(home)?.joins {
                let mut ends = Vec::new();
                for raw in join.hosts.iter().chain(&join.targets) {
                    let path = self.follow(home, raw)?;
                    let metal = self.metal(home, &path)?;
                    ends.push((path, metal));
                }
                if ends.iter().all(|(_, metal)| *metal) {
                    continue;
                }
                for (path, _) in &ends {
                    let Some(inner) = path.strip_prefix(names.as_slice()) else {
                        continue;
                    };
                    if let Ok(spot) = self.spot(id, inner, things) {
                        out.extend(self.seat(&spot, placed)?);
                    }
                }
            }
            let entry = self.entry(home)?;
            names.insert(0, entry.name.clone());
            at = entry.home;
        }
        Ok(out)
    }

    fn seat(&self, spot: &Spot, placed: &Placed) -> Found<Vec<Flat>> {
        let Some(child) = placed.children.get(spot.child).filter(|_| spot.face) else {
            return Ok(Vec::new());
        };
        if self.cuts(child.id)? == Some(true) {
            return Ok(Vec::new());
        }
        let flats = child.poses.iter().map(|pose| Flat {
            child: spot.child,
            face: pose.then(&spot.pose),
        });
        Ok(flats.collect())
    }

    pub(super) fn holes(&self, placed: &Placed) -> Found<Vec<Leaf>> {
        let mut out = Vec::new();
        for (index, child) in placed.children.iter().enumerate() {
            if self.cuts(child.id)? != Some(true) {
                continue;
            }
            for pose in &child.poses {
                let mut lumps = Vec::new();
                self.lumps(child.id, index, pose, 0, &mut lumps)?;
                out.extend(
                    lumps
                        .into_iter()
                        .map(|lump| lump.leaf)
                        .filter(|leaf| leaf.cut),
                );
            }
        }
        Ok(out)
    }
}
