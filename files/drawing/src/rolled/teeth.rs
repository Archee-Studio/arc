use arc_geom::sheet::{Item, Mark};

use super::flat::{Flat, pairs};
use super::mate::{Axis, Drawn, Lie, bridged, meet};
use super::over::mostly;
use super::seam::{beveled, seams, spans};
use super::twin::{bored, parted, straight};

pub(super) const FEWEST: usize = 4;
pub(super) const SLACK: f64 = 0.03;
const TURN: f64 = 0.2;
const CHIP: f64 = 0.06;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Section {
    pub(super) area: [f64; 4],
    pub(super) tops: Vec<usize>,
    pub(super) wider: Vec<usize>,
    pub(super) open: bool,
    pub(super) rims: Vec<[Spot; 2]>,
    pub(super) axis: Option<Axis>,
}

pub(super) type Spot = [f64; 2];

pub(super) struct Cut {
    pub(super) top: usize,
    pub(super) loops: usize,
    pub(super) area: [f64; 4],
    pub(super) rims: Vec<[Spot; 2]>,
    pub(super) lies: Option<Lie>,
    pub(super) pattern: Option<String>,
    pub(super) lean: [f64; 2],
}

impl Cut {
    pub(super) fn drawn(rims: &[[Spot; 2]]) -> Option<Self> {
        let points: Vec<f64> = rims.iter().flat_map(|[from, _]| *from).collect();
        let own = cut(usize::MAX, &points, 2, (None, [0.0; 2]));
        own.lies.is_some().then_some(own)
    }
}

fn length([a, b]: &[Spot; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

pub(super) fn crossing([a, b]: [Spot; 2], [c, d]: [Spot; 2]) -> Option<Spot> {
    let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
    let (vx, vy) = (d[0] - c[0], d[1] - c[1]);
    let turn = ux.mul_add(vy, -(uy * vx));
    let part = (c[0] - a[0]).mul_add(vy, -((c[1] - a[1]) * vx)) / turn;
    part.is_finite()
        .then(|| [ux.mul_add(part, a[0]), uy.mul_add(part, a[1])])
}

fn sharp(rims: &[[Spot; 2]]) -> Vec<[Spot; 2]> {
    let mut out = rims.to_vec();
    let mut chips = Vec::new();
    for at in 0..rims.len() {
        let (before, after) = ((at + rims.len() - 1) % rims.len(), (at + 1) % rims.len());
        let (Some(last), Some(own), Some(next)) = (
            out.get(before).copied(),
            rims.get(at),
            out.get(after).copied(),
        ) else {
            continue;
        };
        let near = CHIP * length(&last).min(length(&next));
        if length(own) > near {
            continue;
        }
        let Some(tip) = crossing(last, next) else {
            continue;
        };
        if length(&[last[1], tip]).max(length(&[next[0], tip])) > near {
            continue;
        }
        if let Some(edge) = out.get_mut(before) {
            edge[1] = tip;
        }
        if let Some(edge) = out.get_mut(after) {
            edge[0] = tip;
        }
        chips.push(at);
    }
    let mut at = 0;
    out.retain(|_| {
        at += 1;
        !chips.contains(&(at - 1))
    });
    out
}

fn zigzag(rims: &[[Spot; 2]]) -> Option<Lie> {
    let around = rims
        .iter()
        .chain(rims.iter().take(FEWEST))
        .collect::<Vec<_>>();
    around.windows(FEWEST).find_map(|run| {
        let first = run.first()?;
        let size = length(first);
        let even = run
            .iter()
            .all(|own| (length(own) - size).abs() <= size * 0.02);
        let way = |own: &[Spot; 2]| [own[1][0] - own[0][0], own[1][1] - own[0][1]];
        let alike = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= size * 0.02;
        let steps: Vec<[f64; 2]> = run.iter().map(|own| way(own)).collect();
        let again = steps
            .iter()
            .zip(steps.iter().skip(2))
            .all(|(a, b)| alike(*a, *b));
        let ([ax, ay], [bx, by]) = (*steps.first()?, *steps.get(1)?);
        let bent = ax.mul_add(by, -(ay * bx)).abs() > size * size * TURN
            && ax.mul_add(bx, ay * by) > -size * size * (1.0 - TURN);
        let (along, up) = ((ax + bx).abs(), (ay + by).abs());
        let straight = along <= size * 0.02 || up <= size * 0.02;
        (size > SLACK && even && again && bent && straight).then_some(if up > along {
            Lie::Upright
        } else {
            Lie::Level
        })
    })
}

fn cut(top: usize, own: &[f64], loops: usize, (pattern, lean): (Option<&str>, [f64; 2])) -> Cut {
    let points = pairs(own);
    let next = points.iter().cycle().skip(1);
    let edges = points.iter().zip(next).map(|(a, b)| [*a, *b]);
    let rims: Vec<[Spot; 2]> = edges.filter(|own| length(own) > 1e-6).collect();
    let lies = zigzag(&sharp(&rims));
    let start = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let area = points.iter().fold(start, |[x0, y0, x1, y1], [x, y]| {
        [x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y)]
    });
    Cut {
        top,
        loops,
        area,
        rims,
        lies,
        pattern: pattern.map(str::to_owned),
        lean,
    }
}

pub(super) fn cuts(items: &[Item]) -> Vec<Cut> {
    let filled = items.iter().enumerate().filter_map(|(top, item)| {
        if let Mark::Hatch(fill) = &item.mark
            && !fill.solid
        {
            let look = (fill.pattern.as_deref(), [fill.angle, fill.scale]);
            Some((top, &fill.loops, look))
        } else {
            None
        }
    });
    filled
        .flat_map(|(top, loops, look)| {
            loops
                .iter()
                .map(move |own| cut(top, own, loops.len(), look))
        })
        .collect()
}

pub(super) fn across(own: &Cut, lies: Lie) -> [f64; 4] {
    let [x0, y0, x1, y1] = own.area;
    if lies == Lie::Upright {
        [y0, y1, x0, x1]
    } else {
        [x0, x1, y0, y1]
    }
}

pub(super) fn facing(a: &Cut, b: &Cut, lies: Lie) -> Option<f64> {
    let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (across(a, lies), across(b, lies));
    let same = (a0 - b0).abs() <= SLACK
        && (a1 - b1).abs() <= SLACK
        && ((a3 - a2) - (b3 - b2)).abs() <= SLACK;
    let gap = (b2 - a3).max(a2 - b3);
    let kin = a.pattern == b.pattern;
    (same && kin && (gap > SLACK || alike(a, b) && gap >= -SLACK)).then_some(gap)
}

pub(super) fn mirrored(a: &Cut, b: &Cut, lies: Lie) -> bool {
    let ([.., a2, a3], [.., b2, b3]) = (across(a, lies), across(b, lies));
    let sum = a2.min(b2) + a3.max(b3);
    a.rims.iter().all(|[[x, y], _]| {
        let (x, y) = if lies == Lie::Upright {
            (sum - x, *y)
        } else {
            (*x, sum - y)
        };
        b.rims.iter().any(|rim| on(rim, x, y))
    })
}

fn mate(cuts: &[Cut], at: usize) -> Option<usize> {
    let own = cuts.get(at)?;
    let others = cuts.iter().enumerate().filter(|(other, _)| *other != at);
    others
        .flat_map(|(other, mate)| [Lie::Upright, Lie::Level].map(|lies| (other, mate, lies)))
        .filter_map(|(other, mate, lies)| {
            let gap = facing(own, mate, lies)?;
            let fits = match (own.lies, mate.lies) {
                (Some(a), Some(b)) => a == lies && b == lies,
                (None, None) => mirrored(own, mate, lies),
                _ => false,
            };
            fits.then_some((other, !alike(own, mate), gap))
        })
        .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
        .map(|(other, ..)| other)
}

pub(super) fn paired(cuts: &[Cut], at: usize) -> Option<usize> {
    mate(cuts, at).filter(|other| mate(cuts, *other) == Some(at))
}

fn off(rim: &[Spot; 2], x: f64, y: f64) -> f64 {
    let [a, b] = rim;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let size = dx.mul_add(dx, dy * dy);
    let part = ((x - a[0]).mul_add(dx, (y - a[1]) * dy) / size).clamp(0.0, 1.0);
    (x - dx.mul_add(part, a[0])).hypot(y - dy.mul_add(part, a[1]))
}

pub(super) fn on(rim: &[Spot; 2], x: f64, y: f64) -> bool {
    off(rim, x, y) <= SLACK
}

fn inside(own: &Flat, [x0, y0, x1, y1]: [f64; 4]) -> bool {
    let (wide, high) = (x0 - SLACK..=x1 + SLACK, y0 - SLACK..=y1 + SLACK);
    let mut spots = own.points.iter();
    spots.all(|p| wide.contains(&p.x) && high.contains(&p.y))
}

pub(super) fn rimmed(own: &Flat, area: [f64; 4], rims: &[[Spot; 2]]) -> bool {
    if !inside(own, area) {
        return false;
    }
    let lies = |x: f64, y: f64| rims.iter().any(|rim| on(rim, x, y));
    let middle = own
        .ends()
        .is_none_or(|(a, b)| lies(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)));
    middle && own.points.iter().all(|p| lies(p.x, p.y))
}

fn meets([a0, b0, a1, b1]: [f64; 4], [c0, d0, c1, d1]: [f64; 4]) -> bool {
    let over = 2.0 * SLACK;
    a0 <= c1 + over && c0 <= a1 + over && b0 <= d1 + over && d0 <= b1 + over
}

pub(super) fn section(cuts: &[Cut], all: &[Flat], halves: &[&Cut]) -> Option<Section> {
    let mut fills: Vec<usize> = halves.iter().map(|own| own.top).collect();
    fills.sort_unstable();
    fills.dedup();
    let whole = |top: &usize| {
        let used = halves.iter().filter(|own| own.top == *top).count();
        halves
            .iter()
            .any(|own| own.top == *top && own.loops == used)
    };
    let (mut tops, wider): (Vec<usize>, Vec<usize>) = fills.iter().partition(|top| whole(top));
    let area = halves
        .iter()
        .map(|own| own.area)
        .reduce(|[a0, b0, a1, b1], [c0, d0, c1, d1]| {
            [a0.min(c0), b0.min(d0), a1.max(c1), b1.max(d1)]
        })?;
    let edges: Vec<[Spot; 2]> = halves.iter().flat_map(|own| own.rims.clone()).collect();
    let ours = |flat: &Flat| !flat.nested && !fills.contains(&flat.top);
    let (rims, rest): (Vec<&[Flat]>, Vec<&[Flat]>) = all
        .chunk_by(|a, b| a.top == b.top)
        .filter(|own| own.first().is_some_and(ours) && own.iter().all(|flat| inside(flat, area)))
        .partition(|own| {
            let held = |flat: &Flat| {
                let mut halves = halves.iter();
                halves.any(|half| rimmed(flat, half.area, &half.rims))
            };
            own.iter().all(held)
        });
    let taken: Vec<[Spot; 2]> = rims
        .iter()
        .flat_map(|own| own.iter())
        .filter_map(Flat::ends)
        .map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
        .collect();
    let close = all.iter().filter(|flat| !flat.nested && inside(flat, area));
    let lines: Vec<[Spot; 2]> = close
        .filter_map(Flat::ends)
        .map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
        .collect();
    let seams = if halves.iter().any(|own| own.lies.is_some()) {
        Vec::new()
    } else {
        let free = |own: &&Cut| !halves.iter().any(|half| std::ptr::eq(*half, *own));
        let others: Vec<[Spot; 2]> = cuts
            .iter()
            .filter(free)
            .filter(|own| meets(own.area, area))
            .flat_map(|own| own.rims.clone())
            .collect();
        [seams(&edges, &others), beveled(halves, &lines)].concat()
    };
    let loose = rest.into_iter().filter(|own| {
        let mut drawn = own.iter().filter(|flat| !flat.filled()).peekable();
        drawn.peek().is_some()
            && drawn.all(|flat| mostly(flat, &edges, &taken) || spans(flat, &seams, all, &edges))
    });
    let held = rims.into_iter().chain(loose);
    tops.extend(held.filter_map(|own| own.first().map(|flat| flat.top)));
    let axis = match halves {
        [a, b, ..] => [Lie::Upright, Lie::Level].into_iter().find_map(|lies| {
            facing(a, b, lies)?;
            let ([a0, b0, a1, b1], [c0, d0, c1, d1]) = (a.area, b.area);
            let (x0, y0, x1, y1) = (a0.min(c0), b0.min(d0), a1.max(c1), b1.max(d1));
            let at = if lies == Lie::Upright {
                f64::midpoint(x0, x1)
            } else {
                f64::midpoint(y0, y1)
            };
            Some(Axis { lies, at })
        }),
        _ => None,
    };
    Some(Section {
        area,
        tops,
        wider,
        open: false,
        rims: edges,
        axis,
    })
}

pub(super) fn toothed(cuts: &[Cut], all: &[Flat]) -> Vec<Section> {
    let pairs = cuts.iter().enumerate().filter_map(|(at, own)| {
        own.lies?;
        let other = paired(cuts, at).filter(|other| *other > at)?;
        section(cuts, all, &[own, cuts.get(other)?])
    });
    pairs.collect()
}

fn holds(own: &Cut, [x, y]: Spot) -> bool {
    let [x0, y0, x1, y1] = own.area;
    let near = x >= x0 && x <= x1 && y >= y0 && y <= y1;
    let crossed = |[a, b]: &&[Spot; 2]| {
        (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]).mul_add((y - a[1]) / (b[1] - a[1]), a[0])
    };
    near && own.rims.iter().filter(crossed).count() % 2 == 1
}

pub(super) fn section_at(
    cuts: &[Cut],
    all: &[Flat],
    spot: Spot,
    tips: &[Spot],
) -> Option<(f64, Section)> {
    let size = |own: &Cut| {
        let [x0, y0, x1, y1] = own.area;
        (x1 - x0) * (y1 - y0)
    };
    let held = cuts.iter().enumerate().filter(|(_, own)| holds(own, spot));
    let (at, own) = held.min_by(|a, b| size(a.1).total_cmp(&size(b.1)))?;
    whole(cuts, all, at, tips).map(|found| (size(own), found))
}

pub(super) fn section_near(
    cuts: &[Cut],
    all: &[Flat],
    (spot, most): (Spot, f64),
    tips: &[Spot],
) -> Option<Section> {
    let gaps = cuts.iter().enumerate().filter_map(|(at, own)| {
        let gaps = own.rims.iter().map(|rim| off(rim, spot[0], spot[1]));
        gaps.min_by(f64::total_cmp).map(|gap| (gap, at))
    });
    let (gap, at) = gaps.min_by(|a, b| a.0.total_cmp(&b.0))?;
    if gap > most {
        return None;
    }
    whole(cuts, all, at, tips)
}

pub(super) fn alike(a: &Cut, b: &Cut) -> bool {
    let pairs = a.lean.iter().zip(b.lean);
    a.pattern == b.pattern && pairs.fold(true, |held, (a, b)| held && (a - b).abs() <= SLACK)
}

fn whole(cuts: &[Cut], all: &[Flat], at: usize, tips: &[Spot]) -> Option<Section> {
    let first = cuts.get(at)?;
    let drawn = straight(all);
    let half = paired(cuts, at)
        .filter(|to| {
            first.lies.is_some() || !cuts.get(*to).is_some_and(|own| parted(first, own, &drawn))
        })
        .or_else(|| bored(cuts, at, &drawn).filter(|to| bored(cuts, *to, &drawn) == Some(at)));
    let mut held = vec![at];
    held.extend(half);
    let drawn = Drawn::of(&drawn);
    let mut next = 0;
    while let Some(own) = held.get(next).and_then(|at| cuts.get(*at)) {
        next += 1;
        if first.lies.is_some() {
            break;
        }
        for (to, other) in cuts.iter().enumerate() {
            let free = !held.contains(&to)
                && other.lies.is_none()
                && alike(own, other)
                && !tips.iter().any(|tip| holds(other, *tip));
            if free
                && (own.top == other.top && meet(&own.rims, &other.rims, &Drawn::of(&[]))
                    || meet(&own.rims, &other.rims, &drawn)
                    || bridged(&own.rims, &other.rims, &drawn))
            {
                held.push(to);
            }
        }
    }
    let parts: Vec<&Cut> = held.iter().filter_map(|at| cuts.get(*at)).collect();
    section(cuts, all, &parts)
}

pub(super) fn edged(cuts: &[Cut], flats: &[&Flat]) -> usize {
    let held = cuts.iter().filter(|cut| {
        let on = |own: &&&Flat| rimmed(own, cut.area, &cut.rims);
        flats.iter().filter(on).count() >= FEWEST - 1
    });
    held.count()
}
