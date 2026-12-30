use crate::ink::flat::cell_coord;
pub(crate) use crate::ink::flat::{Box2, P2};

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn to_u32(value: f64) -> u32 {
    cell_coord(value, 1.0)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

fn to_usize(value: f64) -> usize {
    cell_coord(value, 1.0)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}
use crate::project::view::detail::flowing;

const PAD: f64 = 4.0;
const WIDE_PAD: f64 = 7.0;
const LEAST: f64 = 2.5;
const LIMIT: f64 = 10.0;
const LONG: f64 = 1e5;
const HALF: f64 = 0.5;
const ROUND_AT: f64 = 0.8;
const TILT: f64 = 0.17;
const CLEAR: f64 = 1.0;
const SCANS: u32 = 9;
const FINE: f64 = 0.25;
const ROUND: u32 = 12;
const PARTS: usize = 96;
const STOPS: usize = 8;
const SMOOTH: f64 = 0.6;
const BOW: f64 = 0.45;
const SOFT: f64 = 0.16;
const GROW: u32 = 8;
const SWAY: f64 = 0.03;
const SWAY_LEAST: f64 = 0.6;
const SWAY_MOST: f64 = 1.6;

fn cross(o: P2, a: P2, b: P2) -> f64 {
    (a.x - o.x).mul_add(b.y - o.y, -((a.y - o.y) * (b.x - o.x)))
}

fn hull(points: &[P2]) -> Vec<P2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup_by(|a, b| a.to(*b) < 1e-6);
    if sorted.len() < 3 {
        return sorted;
    }
    let half = |points: &mut dyn Iterator<Item = &P2>| {
        let mut out: Vec<P2> = Vec::new();
        for p in points {
            while let [.., a, b] = out.as_slice() {
                if cross(*a, *b, *p) > 1e-9 {
                    break;
                }
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut sorted.iter());
    out.extend(half(&mut sorted.iter().rev()));
    out
}

fn level(points: &[P2]) -> bool {
    let around = hull(points);
    let next = around.iter().cycle().skip(1);
    let longest = around
        .iter()
        .zip(next)
        .max_by(|(a, b), (c, d)| a.to(**b).total_cmp(&c.to(**d)));
    longest.is_some_and(|(a, b)| {
        let way = a.way(*b);
        way.x.abs().min(way.y.abs()) < TILT
    })
}

fn grown(points: &[P2], pad: f64) -> Vec<P2> {
    let turn = |step: u32| std::f64::consts::TAU * f64::from(step) / f64::from(ROUND * 4);
    let around = |p: &P2| {
        let p = *p;
        (0..ROUND * 4).map(move |step| p.polar(pad, turn(step)))
    };
    hull(&points.iter().flat_map(around).collect::<Vec<P2>>())
}

const WAYS: [(f64, f64); 4] = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];

fn way(side: usize) -> P2 {
    let (x, y) = WAYS.get(side % 4).copied().unwrap_or_default();
    P2::new(x, y)
}

fn far(area: Box2, side: usize) -> f64 {
    let way = way(side);
    (area.low.dot(way)).max(area.high.dot(way))
}

pub(crate) struct Ground<'a> {
    pub(crate) home: &'a dyn Fn(P2) -> bool,
    pub(crate) solid: &'a dyn Fn(P2) -> bool,
    pub(crate) ends: &'a dyn Fn(P2, P2) -> bool,
}

fn exit(want: Box2, side: usize, ground: &Ground<'_>, paper: f64) -> Option<f64> {
    let Ground { home, solid, ends } = ground;
    let (out, along) = (way(side), way(side + 1));
    let edge = far(want, side);
    let (from, to) = (-far(want, side + 3), far(want, side + 1));
    let step = FINE * paper;
    let (wide, tall) = (want.high.x - want.low.x, want.high.y - want.low.y);
    let round = wide.min(tall) > ROUND_AT * wide.max(tall);
    let reach = if round { LIMIT.max(HALF * wide.max(tall) / paper) } else { LIMIT };
    let count = to_u32(reach / FINE);
    let mut most: f64 = 0.0;
    let mut beside = false;
    for scan in 0..SCANS {
        let t = (f64::from(scan) + 0.5) / f64::from(SCANS);
        let across = (to - from).mul_add(t, from);
        let place = |off: f64| {
            let deep = edge + off;
            P2::new(
                out.x.mul_add(deep, along.x * across),
                out.y.mul_add(deep, along.y * across),
            )
        };
        let middle = |index: u32| (f64::from(index) + 0.5) * step;
        let Some(last) = (0..count).rev().find(|index| home(place(middle(*index)))) else {
            continue;
        };
        if last + 3 > count {
            return None;
        }
        let (mut low, mut high) = (middle(last), middle(last + 1));
        for _ in 0..24 {
            let half = f64::midpoint(low, high);
            if home(place(half)) {
                low = half;
            } else {
                high = half;
            }
        }
        if !ends(place(high), place(high + step)) {
            return None;
        }
        beside |= solid(place(high + step));
        most = most.max(high);
    }
    Some(if beside { most } else { CLEAR.mul_add(paper, most) })
}

fn at_length(line: &[P2], parts: usize) -> Vec<P2> {
    let lengths: Vec<f64> = std::iter::once(0.0)
        .chain(line.windows(2).scan(0.0, |sum, pair| {
            if let [a, b] = pair {
                *sum += a.to(*b);
            }
            Some(*sum)
        }))
        .collect();
    let total = lengths.last().copied().unwrap_or(0.0);
    let mut index = 0;
    (0..=parts)
        .filter_map(|part| {
            let want = total * as_f64(part) / as_f64(parts);
            while index + 2 < lengths.len() && lengths.get(index + 1)? <= &want {
                index += 1;
            }
            let (a, b) = (line.get(index)?, line.get(index + 1)?);
            let (from, to) = (lengths.get(index)?, lengths.get(index + 1)?);
            Some(a.mix(*b, ((want - from) / (to - from).max(1e-12)).clamp(0.0, 1.0)))
        })
        .collect()
}

fn soft(line: &[P2]) -> Vec<P2> {
    let last = line.len().saturating_sub(1);
    let wide = SOFT * as_f64(last);
    (0..=last)
        .filter_map(|index| {
            let reach = to_usize((3.0 * wide).min(as_f64(index.min(last - index))));
            let (mut x, mut y, mut sum) = (0.0, 0.0, 0.0);
            for other in index - reach..=index + reach {
                let p = line.get(other)?;
                let off = (as_f64(other) - as_f64(index)) / wide;
                let weight = (-off * off / 2.0).exp();
                x += weight * p.x;
                y += weight * p.y;
                sum += weight;
            }
            Some(P2::new(x / sum, y / sum))
        })
        .collect()
}

fn depth(shape: &[P2], p: P2) -> f64 {
    let next = shape.iter().cycle().skip(1);
    let sides = shape.iter().zip(next).filter(|(a, b)| a.to(**b) > 1e-9);
    sides
        .map(|(a, b)| cross(*a, *b, p) / a.to(*b))
        .fold(f64::MAX, f64::min)
}

fn eased(line: &[P2], keep: &[P2]) -> Vec<P2> {
    let mut out = soft(line);
    for _ in 0..40 {
        let deep = |p: &P2| depth(keep, *p).max(0.0);
        let worst = out.iter().map(deep).fold(0.0, f64::max);
        if worst < 1e-3 {
            break;
        }
        let count = out.len();
        let moved: Vec<P2> = (0..count)
            .filter_map(|index| {
                let (a, b) = (out.get(index.saturating_sub(1))?, out.get((index + 1).min(count - 1))?);
                let left = a.way(*b).left();
                let t = as_f64(index) / as_f64(count - 1);
                let bell = (std::f64::consts::PI * t).sin();
                Some(out.get(index)?.along(left, -worst * bell))
            })
            .collect();
        out = moved;
    }
    out
}

fn run(shape: &[P2], (from, to): (P2, P2)) -> Vec<P2> {
    let nearest = |p: P2| {
        let spots = shape.iter().enumerate();
        spots
            .min_by(|(_, a), (_, b)| a.to(p).total_cmp(&b.to(p)))
            .map_or(0, |(index, _)| index)
    };
    let (first, last) = (nearest(from), nearest(to));
    let mut out = vec![from];
    let mut index = first;
    while index != last {
        index = (index + 1) % shape.len();
        out.extend(shape.get(index));
    }
    out.push(to);
    out
}

fn filled(named: &[P2], want: Box2, open: &dyn Fn(usize) -> Option<f64>) -> (Vec<P2>, bool) {
    let mut out = named.to_vec();
    let mut bowed = false;
    for side in (0..4).filter(|side| open(*side).is_some()) {
        let (out_way, edge) = (way(side), far(want, side));
        out.extend(named.iter().map(|p| p.along(out_way, edge - p.dot(out_way))));
    }
    for side in 0..4 {
        let next = side + 1;
        let alone = open(side).is_none()
            && open(next).is_none()
            && open(side + 2).is_some()
            && open(side + 3).is_some();
        if alone {
            let (a, b) = (way(side), way(next));
            let corner = P2::default().along(a, far(want, side)).along(b, far(want, next));
            let lean = a.along(b, 1.0);
            let near = out.iter().copied().max_by(|p, q| p.dot(lean).total_cmp(&q.dot(lean)));
            out.extend(near.map(|near| near.mix(corner, BOW)));
            bowed = true;
        }
    }
    (out, bowed)
}

fn within(ring: &[P2], p: P2) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).fold(false, |inside, (a, b)| {
        let crosses = (a.y > p.y) != (b.y > p.y)
            && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
        inside != crosses
    })
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stop {
    pub(crate) side: usize,
    pub(crate) at: f64,
}

impl Stop {
    pub(crate) fn line(self) -> (P2, P2) {
        let (out, along) = (way(self.side), way(self.side + 1));
        let middle = P2::default().along(out, self.at);
        (middle.along(along, -LONG), middle.along(along, LONG))
    }

    pub(crate) fn between(a: &[P2], b: &[P2]) -> Option<(Self, Self)> {
        let (a, b) = (Box2::around(a.iter().copied())?, Box2::around(b.iter().copied())?);
        let gap = |side: usize| -far(b, side + 2) - far(a, side);
        let side = (0..4).max_by(|p, q| gap(*p).total_cmp(&gap(*q)))?;
        let at = far(a, side) + gap(side) / 2.0;
        let own = Self { side, at };
        (gap(side) > 0.0).then_some((own, Self { side: (side + 2) % 4, at: -at }))
    }
}

pub(crate) struct Found {
    pub(crate) ring: Vec<P2>,
    pub(crate) whole: bool,
}

pub(crate) fn border(named: &[P2], ground: &Ground<'_>, stops: &[Stop], scale: f64) -> Option<Found> {
    let paper = 1.0 / scale.max(1e-9);
    let mut found = None;
    for extra in 0..=GROW {
        let (ring, hull) = drawn(named, ground, stops, paper, f64::from(extra))?;
        let curve = flowing(&ring);
        let held = |p: &P2| within(&curve, *p) || !(ground.solid)(*p);
        let whole = !hull || named.iter().all(held);
        found = Some(Found { ring, whole });
        if whole || !hull {
            break;
        }
    }
    found
}

fn drawn(
    named: &[P2],
    ground: &Ground<'_>,
    stops: &[Stop],
    paper: f64,
    extra: f64,
) -> Option<(Vec<P2>, bool)> {
    let want = Box2::around(named.iter().copied())?;
    let exits: Vec<Option<f64>> = (0..4)
        .map(|side| {
            let stop = stops.iter().filter(|stop| stop.side == side).map(|stop| stop.at);
            stop.reduce(f64::min)
                .map(|at| at - far(want, side))
                .or_else(|| exit(want, side, ground, paper))
        })
        .collect();
    let open = |side: usize| exits.get(side % 4).copied().flatten();
    let reach = |side: usize| {
        let gone = open(side).unwrap_or(0.0);
        far(want, side) + gone
    };
    let corner = |a: (usize, f64), b: (usize, f64)| {
        let (u, v) = (way(a.0), way(b.0));
        P2::new(u.x.mul_add(a.1, v.x * b.1), u.y.mul_add(a.1, v.y * b.1))
    };
    if !stops.is_empty() && (0..4).all(|side| open(side).is_some()) {
        let ring = (0..4).map(|side| corner((side, reach(side)), (side + 1, reach(side + 1))));
        return Some((ring.collect(), false));
    }
    let keep = grown(named, (LEAST + extra) * paper);
    let Some(first) = (0..4).find(|side| open(*side).is_some() && open(side + 1).is_none()) else {
        let shape = grown(named, PAD * paper);
        let ring = if open(0).is_some() {
            grown(named, LIMIT * paper / 2.0)
        } else {
            at_length(&[shape.clone(), shape.first().copied().into_iter().collect()].concat(), 12)
                .into_iter()
                .take(12)
                .collect()
        };
        return Some((ring, false));
    };
    let (filled, bowed) = filled(named, want, &open);
    let shape = grown(&filled, (if bowed { WIDE_PAD } else { PAD } + extra) * paper);
    let wide = Box2::around(shape.iter().copied())?;
    let mut out: Vec<P2> = Vec::new();
    let mut side = first;
    let mut hull = false;
    let square = level(named);
    while side < first + 4 {
        let mut stop = side + 1;
        if open(side).is_some() {
            if open(side + 1).is_some() {
                out.push(corner((side, reach(side)), (side + 1, reach(side + 1))));
            }
            side = stop;
            continue;
        }
        while open(stop).is_none() {
            stop += 1;
        }
        let from = corner((side + 3, reach(side + 3)), (side, far(wide, side)));
        let to = corner((stop, reach(stop)), (stop - 1, far(wide, stop - 1)));
        if stop - side == 1 {
            let sway = (SWAY * from.to(to)).clamp(SWAY_LEAST * paper, SWAY_MOST * paper);
            let place = |step: usize| {
                let t = as_f64(step) / as_f64(STOPS);
                let wave = (std::f64::consts::TAU * t).sin();
                from.mix(to, t).along(way(side), sway * (1.0 + wave))
            };
            out.extend((0..=STOPS).map(place));
        } else {
            let path = at_length(&run(&shape, (from, to)), PARTS);
            hull |= stop - side >= 3 && square;
            let line = if hull { path } else { eased(&path, &keep) };
            let bends = |parts: usize| {
                let stops = at_length(&line, parts);
                stops.windows(3).any(|run| {
                    matches!(run, [a, b, c] if a.way(*b).dot(b.way(*c)) < SMOOTH)
                })
            };
            let parts = [STOPS, 2 * STOPS, 4 * STOPS].into_iter().find(|parts| !bends(*parts));
            out.extend(at_length(&line, parts.unwrap_or(4 * STOPS)));
        }
        side = stop;
    }
    Some((out, hull))
}

#[cfg(test)]
mod tests {
    use super::{Ground, P2, Stop, border, depth, flowing, grown, within};

    fn block(low: P2, high: P2) -> Vec<P2> {
        vec![low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)]
    }

    fn inside(low: P2, high: P2, p: P2) -> bool {
        p.x > low.x && p.x < high.x && p.y > low.y && p.y < high.y
    }

    #[test]
    fn a_pin_through_a_flange_gets_two_calm_sides_and_its_ends_stand_in_the_air() -> Result<(), String> {
        let flange = |p: P2| inside(P2::new(-200.0, -12.0), P2::new(200.0, 12.0), p);
        let ground = Ground { home: &flange, solid: &flange, ends: &|_, _| true };
        let pin = block(P2::new(-3.0, -18.0), P2::new(3.0, 18.0));
        let ring = border(&pin, &ground, &[], 1.0).ok_or("no border")?.ring;
        let across = |low: f64, high: f64| ring.iter().filter(move |p| p.x > low && p.x < high).count();
        if across(-6.9, 6.9) > 0 || ring.iter().any(|p| p.x.abs() > 11.0) {
            return Err(format!("the sides stand too near or too far: {ring:?}"));
        }
        let high = ring.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        if high < 18.0 {
            return Err(format!("the top of the window ends in the metal at {high}"));
        }
        Ok(())
    }

    #[test]
    fn a_screw_in_the_upper_flange_opens_that_flange_only() -> Result<(), String> {
        let upper = |p: P2| inside(P2::new(-200.0, 0.0), P2::new(200.0, 12.0), p);
        let both = |p: P2| inside(P2::new(-200.0, -12.0), P2::new(200.0, 12.0), p);
        let ground = Ground { home: &upper, solid: &both, ends: &|_, _| true };
        let screw = block(P2::new(-4.0, 1.0), P2::new(4.0, 30.0));
        let ring = border(&screw, &ground, &[], 1.0).ok_or("no border")?.ring;
        let low = ring.iter().map(|p| p.y).fold(f64::MAX, f64::min);
        if low.abs() > 1e-4 {
            return Err(format!("the window ends at {low}, the joint is at 0"));
        }
        Ok(())
    }

    #[test]
    fn a_plug_in_a_corner_gets_one_bow_from_wall_to_ground() -> Result<(), String> {
        let wall = |p: P2| inside(P2::new(0.0, 0.0), P2::new(400.0, 300.0), p);
        let ground = Ground { home: &wall, solid: &wall, ends: &|_, _| true };
        let plug = block(P2::new(-10.0, 8.0), P2::new(20.0, 30.0));
        let ring = border(&plug, &ground, &[], 1.0).ok_or("no border")?.ring;
        let keep = grown(&plug, 2.0);
        let bow: Vec<&P2> = ring.iter().filter(|p| wall(**p)).collect();
        if bow.len() < 5 || bow.iter().any(|p| depth(&keep, **p) > 0.0) {
            return Err(format!("the bow cuts the plug: {bow:?}"));
        }
        let turns = bow.windows(3).filter(|run| {
            matches!(run, [a, b, c] if a.way(**b).left().dot(b.way(**c)) < -0.02)
        });
        if turns.count() > 0 {
            return Err(format!("the bow bends back: {bow:?}"));
        }
        Ok(())
    }

    #[test]
    fn a_cover_with_three_closed_sides_holds_every_named_solid_and_hangs_just_below_it() -> Result<(), String> {
        let lid = |p: P2| inside(P2::new(-300.0, -40.0), P2::new(300.0, 0.0), p)
            || inside(P2::new(-105.0, 0.0), P2::new(105.0, 8.0), p);
        let ground = Ground { home: &lid, solid: &lid, ends: &|_, _| true };
        let mut named = block(P2::new(-105.0, 0.0), P2::new(105.0, 8.0));
        named.extend(block(P2::new(-92.0, -22.0), P2::new(-82.0, 22.0)));
        named.extend(block(P2::new(82.0, -22.0), P2::new(92.0, 22.0)));
        let found = border(&named, &ground, &[], 0.6667).ok_or("no border")?;
        let ring = found.ring;
        if !found.whole {
            return Err(format!("the border says it misses a solid: {ring:?}"));
        }
        let low = ring.iter().map(|p| p.y).fold(f64::MAX, f64::min);
        for p in &named {
            if !within(&flowing(&ring), *p) {
                return Err(format!("{p:?} lies outside {ring:?}"));
            }
        }
        if low < -22.0 - 12.0 {
            return Err(format!("the window hangs too low: {low}"));
        }
        Ok(())
    }

    #[test]
    fn a_round_hole_a_little_below_the_end_of_its_plate_runs_the_window_to_that_end() -> Result<(), String> {
        let plate = |p: P2| inside(P2::new(-30.0, -300.0), P2::new(30.0, 34.0), p);
        let ground = Ground { home: &plate, solid: &plate, ends: &|_, _| true };
        let hole = block(P2::new(-18.0, -18.0), P2::new(18.0, 18.0));
        let found = border(&hole, &ground, &[], 0.6667).ok_or("no border")?;
        let high = found.ring.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        if high < 34.0 {
            return Err(format!("the window stops at {high}, the plate ends at 34"));
        }
        Ok(())
    }

    #[test]
    fn two_windows_side_by_side_share_one_straight_line() -> Result<(), String> {
        let flange = |p: P2| inside(P2::new(-200.0, -12.0), P2::new(200.0, 12.0), p);
        let ground = Ground { home: &flange, solid: &flange, ends: &|_, _| true };
        let one = block(P2::new(-3.0, -18.0), P2::new(3.0, 18.0));
        let two = block(P2::new(9.0, -18.0), P2::new(15.0, 18.0));
        let (left, right) = Stop::between(&one, &two).ok_or("no line")?;
        let side = |own: &[P2], stop| border(own, &ground, &[stop], 1.0).map(|found| found.ring);
        let (one, two) = (side(&one, left).ok_or("no left")?, side(&two, right).ok_or("no right")?);
        let far = one.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        let near = two.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        if (far - 6.0).abs() > 0.1 || (near - 6.0).abs() > 0.1 {
            return Err(format!("the windows meet at {far} and {near}, not at 6"));
        }
        Ok(())
    }
}
