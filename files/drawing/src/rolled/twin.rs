use super::flat::Flat;
use super::mate::Lie;
use super::teeth::{Cut, SLACK, Section, Spot, across, alike, facing, mirrored, paired, section};

const HALF: f64 = 0.5;

fn through(own: &Cut, lies: Lie, [a, b]: [Spot; 2]) -> f64 {
    let [low, high, from, to] = across(own, lies);
    let middle = f64::midpoint(low, high);
    let seen = |[x, y]: Spot| if lies == Lie::Upright { [y, x] } else { [x, y] };
    let ([a0, a1], [b0, b1]) = (seen(a), seen(b));
    let level = [a0, b0].iter().all(|at| (at - middle).abs() <= SLACK);
    let held = a1.max(b1).min(to) - a1.min(b1).max(from);
    if level && to > from {
        held.max(0.0) / (to - from)
    } else {
        0.0
    }
}

fn threaded(own: &Cut, lies: Lie, line: [Spot; 2]) -> bool {
    through(own, lies, line) >= HALF && mirrored(own, own, lies.turned())
}

fn crossed(own: &Cut, lines: &[[Spot; 2]]) -> bool {
    [Lie::Upright, Lie::Level].into_iter().all(|lies| {
        mirrored(own, own, lies.turned())
            && lines
                .iter()
                .map(|line| through(own, lies, *line))
                .sum::<f64>()
                >= HALF
    })
}

pub(super) fn parted(a: &Cut, b: &Cut, lines: &[[Spot; 2]]) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= SLACK;
    a.top != b.top
        && [Lie::Upright, Lie::Level].into_iter().any(|lies| {
            if facing(a, b, lies).is_none() || !mirrored(a, b, lies) {
                return false;
            }
            if crossed(a, lines) && crossed(b, lines) {
                return true;
            }
            let ([low, high, a0, a1], [.., b0, b1]) = (across(a, lies), across(b, lies));
            let middle = f64::midpoint(a0.min(b0), a1.max(b1));
            let (left, right) = (a1.min(b1), a0.max(b0));
            let joined = lines.iter().any(|[from, to]| {
                let seen = |[x, y]: &Spot| {
                    if lies == Lie::Upright {
                        [*x, *y]
                    } else {
                        [*y, *x]
                    }
                };
                let ([p, from], [q, to]) = (seen(from), seen(to));
                let beside = from.max(to) > low + SLACK && from.min(to) < high - SLACK;
                let between = near(p, middle) && near(q, middle);
                let across = near(from, to) && near(p.min(q), left) && near(p.max(q), right);
                beside && (between || across)
            });
            let whole = |own: &Cut| lines.iter().any(|line| threaded(own, lies, *line));
            !joined && whole(a) && whole(b)
        })
}

pub(super) fn straight(all: &[Flat]) -> Vec<[Spot; 2]> {
    let ends = all.iter().filter_map(Flat::ends);
    ends.map(|(a, b)| [[a.x, a.y], [b.x, b.y]]).collect()
}

fn turned(gap: &Cut, way: Lie, lines: &[[Spot; 2]]) -> bool {
    let [low, high, from, to] = across(gap, way);
    let sum = low + high;
    let seen = |[x, y]: &Spot| {
        if way == Lie::Upright {
            [*y, *x]
        } else {
            [*x, *y]
        }
    };
    let runs: Vec<[f64; 3]> = lines
        .iter()
        .map(|[a, b]| (seen(a), seen(b)))
        .filter(|([a, _], [b, _])| (a - b).abs() <= SLACK && *a > low + SLACK && *a < high - SLACK)
        .map(|([level, a], [_, b])| [level, a.min(b).max(from), a.max(b).min(to)])
        .filter(|[_, start, end]| end - start > SLACK)
        .collect();
    let same = |a: &[f64; 3], b: &[f64; 3]| {
        let ends = (a[1] - b[1]).abs() <= SLACK && (a[2] - b[2]).abs() <= SLACK;
        ends && (a[0] + b[0] - sum).abs() <= SLACK
    };
    let mut pairs: Vec<[f64; 2]> = runs
        .iter()
        .filter(|own| own[0] < sum / 2.0 - SLACK && runs.iter().any(|other| same(own, other)))
        .map(|[_, start, end]| [*start, *end])
        .collect();
    pairs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut last = from;
    let mut held = 0.0;
    for [start, end] in pairs {
        held += (end - start.max(last)).max(0.0);
        last = last.max(end);
    }
    held >= (to - from) * HALF
}

fn between(a: &Cut, b: &Cut, lies: Lie, lines: &[[Spot; 2]]) -> bool {
    let ([low, high, a0, a1], [.., b0, b1]) = (across(a, lies), across(b, lies));
    let gap = [a1.min(b1), a0.max(b0)];
    let area = if lies == Lie::Upright {
        [gap[0], low, gap[1], high]
    } else {
        [low, gap[0], high, gap[1]]
    };
    let gap = Cut {
        top: usize::MAX,
        loops: 0,
        area,
        rims: Vec::new(),
        lies: None,
        pattern: None,
        lean: [0.0; 2],
    };
    let way = lies.turned();
    let held: f64 = lines.iter().map(|line| through(&gap, way, *line)).sum();
    held >= HALF || turned(&gap, way, lines)
}

pub(super) fn halves(cuts: &[Cut], all: &[Flat]) -> Vec<([Section; 2], Lie)> {
    let lines = straight(all);
    let pairs = cuts.iter().enumerate().filter_map(|(at, own)| {
        let other = cuts.get(paired(cuts, at).filter(|other| *other > at)?)?;
        if own.lies.is_some() || !alike(own, other) || parted(own, other, &lines) {
            return None;
        }
        let lies = [Lie::Upright, Lie::Level].into_iter().find(|lies| {
            facing(own, other, *lies).is_some_and(|gap| gap > SLACK)
                && mirrored(own, other, *lies)
                && between(own, other, *lies, &lines)
        })?;
        let (first, last) = if across(own, lies)[2] < across(other, lies)[2] {
            (own, other)
        } else {
            (other, own)
        };
        Some((
            [section(cuts, all, &[first])?, section(cuts, all, &[last])?],
            lies,
        ))
    });
    pairs.collect()
}

pub(super) fn bored(cuts: &[Cut], at: usize, lines: &[[Spot; 2]]) -> Option<usize> {
    let own = cuts.get(at)?;
    if own.lies.is_some() {
        return None;
    }
    let others = cuts.iter().enumerate().filter(|(other, _)| *other != at);
    others
        .flat_map(|(other, mate)| [Lie::Upright, Lie::Level].map(|lies| (other, mate, lies)))
        .filter_map(|(other, mate, lies)| {
            let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (across(own, lies), across(mate, lies));
            let gap = (b2 - a3).max(a2 - b3);
            let level = (a0 - b0).abs() <= SLACK && (a1 - b1).abs() <= SLACK && gap > SLACK;
            let fits = level && mate.lies.is_none() && alike(own, mate);
            let split = || crossed(own, lines) && crossed(mate, lines);
            (fits && !split() && between(own, mate, lies, lines)).then_some((other, gap))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(other, _)| other)
}
