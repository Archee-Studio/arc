use super::flat::Flat;
use super::teeth::{Cut, SLACK, Spot, crossing, on};

type Rim = [Spot; 2];

const BESIDE: f64 = 2.0 * SLACK;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= SLACK
}

fn matched(a: Spot, b: Spot) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

pub(super) fn cornered(edges: &[Rim], spot: Spot) -> bool {
    edges.iter().flatten().any(|own| matched(*own, spot))
}

const fn kept(own: Spot) -> Spot {
    own
}

const fn turned([x, y]: Spot) -> Spot {
    [y, x]
}

fn within(rims: &[Rim], [x, y]: Spot) -> bool {
    let crossed = |[[ax, ay], [bx, by]]: &&Rim| {
        (*ax > x) != (*bx > x) && (by - ay).mul_add((x - ax) / (bx - ax), *ay) > y
    };
    rims.iter().filter(crossed).count() % 2 == 1
}

fn clear(rims: &[Rim], [level, from, to]: [f64; 3]) -> bool {
    let blocked = rims.iter().any(|[[ax, ay], [bx, by]]| {
        if close(*ax, level) && close(*bx, level) {
            return ay.min(*by) < to - SLACK && ay.max(*by) > from + SLACK;
        }
        if ax.min(*bx) > level - SLACK || ax.max(*bx) < level + SLACK {
            return false;
        }
        let at = (by - ay).mul_add((level - ax) / (bx - ax), *ay);
        at > from + SLACK && at < to - SLACK
    });
    let middle = f64::midpoint(from, to);
    let filled = [-BESIDE, BESIDE]
        .iter()
        .any(|side| within(rims, [level + side, middle]));
    !blocked && !filled
}

fn leaned(others: &[Rim], [level, from, to]: [f64; 3]) -> bool {
    others.iter().any(|[[ax, ay], [bx, by]]| {
        close(*ax, level)
            && close(*bx, level)
            && ay.min(*by) <= to + SLACK
            && ay.max(*by) >= from - SLACK
    })
}

pub(super) fn seams(parts: &[Rim], others: &[Rim]) -> Vec<Rim> {
    let mut out = Vec::new();
    for way in [kept, turned] {
        let seen = |rims: &[Rim]| -> Vec<Rim> { rims.iter().map(|own| own.map(way)).collect() };
        let (parts, others) = (seen(parts), seen(others));
        let mut spots: Vec<Spot> = parts.iter().map(|[from, _]| *from).collect();
        spots.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut rest = spots.as_slice();
        while let Some(first) = rest.first() {
            let size = rest.partition_point(|own| own[0] - first[0] <= SLACK);
            let (row, more) = rest.split_at(size);
            let mut ends: Vec<f64> = row.iter().map(|own| own[1]).collect();
            ends.sort_by(f64::total_cmp);
            for (from, to) in ends.iter().zip(ends.iter().skip(1)) {
                if to - from > SLACK
                    && clear(&parts, [first[0], *from, *to])
                    && !leaned(&others, [first[0], *from, *to])
                {
                    out.push([way([first[0], *from]), way([first[0], *to])]);
                }
            }
            rest = more;
        }
    }
    out
}

fn drawn(lines: &[Rim], [from, to]: Rim) -> bool {
    lines.iter().any(|[a, b]| {
        let (a, b) = (*a, *b);
        matched(a, from) && matched(b, to) || matched(a, to) && matched(b, from)
    })
}

fn merged(rims: &[Rim]) -> Vec<Rim> {
    let mut out: Vec<Rim> = Vec::new();
    for own in rims {
        match out.last_mut() {
            Some(last) if on(&[last[0], own[1]], own[0][0], own[0][1]) => last[1] = own[1],
            _ => out.push(*own),
        }
    }
    out
}

pub(super) fn beveled(halves: &[&Cut], lines: &[Rim]) -> Vec<Rim> {
    let mut out = Vec::new();
    for rims in halves.iter().map(|own| merged(&own.rims)) {
        let around = rims.iter().chain(rims.iter().take(2)).collect::<Vec<_>>();
        for run in around.windows(3) {
            let [before, _, after] = run else {
                continue;
            };
            let Some(tip) = crossing(**before, **after) else {
                continue;
            };
            let sides = [[before[1], tip], [tip, after[0]]];
            let short = |[a, b]: &Rim| matched(*a, *b);
            if !sides.iter().any(short) && sides.iter().all(|side| drawn(lines, *side)) {
                out.extend(sides);
            }
        }
    }
    out
}

fn backed(own: &Flat, seam: Rim, edges: &[Rim], all: &[Flat]) -> bool {
    let [[ax, _], [bx, _]] = seam;
    let way: fn(Spot) -> Spot = if close(ax, bx) { kept } else { turned };
    let [[level, from], [_, to]] = seam.map(way);
    let middle = f64::midpoint(from, to);
    let (mut before, mut after) = (false, false);
    for other in all.iter().filter(|other| other.top != own.top) {
        let Some((a, b)) = other.ends() else {
            continue;
        };
        let ends = [[a.x, a.y], [b.x, b.y]];
        let held = |[x, y]: Spot| edges.iter().any(|rim| on(rim, x, y));
        let [first, last] = ends.map(|end| close(way(end)[0], level));
        if first == last || ends.iter().all(|end| held(*end)) {
            continue;
        }
        let foot = if first { ends[0] } else { ends[1] };
        if held(foot) || on(&seam, foot[0], foot[1]) {
            let past = way(foot)[1] > middle;
            before |= !past;
            after |= past;
        }
    }
    before && after
}

pub(super) fn spans(own: &Flat, seams: &[Rim], all: &[Flat], edges: &[Rim]) -> bool {
    let Some((a, b)) = own.ends() else {
        return false;
    };
    let ends = [[a.x, a.y], [b.x, b.y]];
    if matched(ends[0], ends[1]) {
        return false;
    }
    let Some(seam) = seams
        .iter()
        .find(|seam| ends.iter().all(|[x, y]| on(seam, *x, *y)))
    else {
        return false;
    };
    if ends.iter().all(|end| cornered(&[*seam], *end)) {
        return !backed(own, *seam, edges, all);
    }
    ends.iter().all(|end| {
        let joined = |other: &Flat| {
            if other.top == own.top || other.filled() || other.round().is_some() {
                return false;
            }
            let (Some(a), Some(b)) = (other.points.first(), other.points.last()) else {
                return false;
            };
            let tips = [[a.x, a.y], [b.x, b.y]];
            let [[ax, ay], [bx, by]] = *seam;
            let along = other.ends().is_some()
                && tips
                    .iter()
                    .all(|[x, y]| close(*x, ax) && close(ax, bx) || close(*y, ay) && close(ay, by));
            !along && tips.iter().any(|tip| matched(*tip, *end))
        };
        cornered(&[*seam], *end) || !all.iter().any(joined)
    })
}
