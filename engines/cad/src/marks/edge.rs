use arc_solid::{Edge, Shape};

use super::Size;
use super::measure::times;
use super::trace::{Pair, round, tidy};

const SAME: f64 = 1e-3;
const MOST: usize = 8;

pub(super) fn halved(found: &mut Vec<f64>) {
    let Some(full) = found.last().copied() else {
        return;
    };
    let known = found.clone();
    let even = known.iter().all(|at| {
        let mirror = full - at;
        mirror < 1e-6 || known.iter().any(|other| (other - mirror).abs() < 1e-6)
    });
    if even {
        found.retain(|at| (2.0 * at - full).abs() > 1e-6);
    }
}

pub(super) fn inner(list: &[f64], at: f64) -> f64 {
    let Some(full) = list.last().copied() else {
        return 0.0;
    };
    let wall = full - at;
    let paired = wall > 1e-6 && wall < at && list.iter().any(|v| (v - wall).abs() < 1e-6);
    if paired { wall } else { 0.0 }
}

pub(super) fn regular(points: &[Pair]) -> bool {
    let next = points.iter().cycle().skip(1);
    let mut sides = points
        .iter()
        .zip(next)
        .map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1));
    let first = sides.next().unwrap_or(0.0);
    let level = points
        .iter()
        .zip(points.iter().skip(1))
        .any(|(a, b)| (a.0 - b.0).abs() < SAME || (a.1 - b.1).abs() < SAME);
    (points.len() > 4 || !level) && sides.all(|side| (side - first).abs() < 0.02)
}

pub(crate) fn corners(points: &[Pair]) -> [Vec<f64>; 2] {
    let least = |pick: fn(&Pair) -> f64| points.iter().map(pick).fold(f64::MAX, f64::min);
    let low = (least(|p| p.0), least(|p| p.1));
    let whole = |axis: usize, low: f64| {
        let reach = points
            .iter()
            .map(|p| if axis == 0 { p.0 } else { p.1 } - low);
        reach.fold(0.0, f64::max)
    };
    if regular(points) {
        let (wide, high) = (whole(0, low.0), whole(1, low.1));
        return if wide < high - SAME {
            [vec![wide], Vec::new()]
        } else {
            [Vec::new(), vec![high]]
        };
    }
    [(0, low.0), (1, low.1)].map(|(axis, low)| {
        let mut found: Vec<f64> = points
            .iter()
            .map(|p| if axis == 0 { p.0 } else { p.1 } - low)
            .collect();
        found.sort_by(f64::total_cmp);
        found.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        found.retain(|v| *v > 1e-6);
        if found.len() > MOST {
            found = found.split_off(found.len() - 1);
            found.retain(|v| tidy(*v / 10.0));
        }
        found.retain(|v| tidy(*v));
        found
    })
}

fn near(a: Pair, b: Pair) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < 0.02
}

pub(crate) fn arcs(shape: &Shape, spot: &dyn Fn(&Edge) -> Option<Pair>) -> Vec<(f64, Vec<Pair>)> {
    let mut seen: Vec<(Pair, f64, f64, Pair)> = Vec::new();
    for edge in shape.outline().edges() {
        let Some(arc) = edge.round() else { continue };
        let (center, radius, sweep) = (arc.center, round(arc.radius), arc.sweep.abs());
        let Some(tip) = spot(&edge) else { continue };
        let known = seen
            .iter_mut()
            .find(|known| near(known.0, center) && (known.1 - radius).abs() < SAME);
        match known {
            Some(known) if known.2 >= sweep => {}
            Some(known) => (known.2, known.3) = (sweep, tip),
            None => seen.push((center, radius, sweep, tip)),
        }
    }
    let mut out: Vec<(f64, Vec<Pair>)> = Vec::new();
    for (_, r, _, tip) in seen {
        match out.iter_mut().find(|known| (known.0 - r).abs() < SAME) {
            Some(known) => known.1.push(tip),
            None => out.push((r, vec![tip])),
        }
    }
    out
}

fn bare(text: &str) -> &str {
    text.split_once("x ").map_or(text, |(_, bare)| bare)
}

pub(crate) fn gathered(sizes: Vec<Size>) -> Vec<Size> {
    let mut out: Vec<Size> = Vec::new();
    for size in sizes {
        let Size::Round {
            from,
            to,
            value,
            hole,
            twins,
            label,
            own,
            ..
        } = &size
        else {
            out.push(size);
            continue;
        };
        let mine = bare(label);
        let same = |known: &&mut Size| {
            matches!(known, Size::Round { value: other, from: a, to: b, hole: other_hole, label: other_label, own: other_own, .. }
                if other_hole == hole
                    && (other - value).abs() < 5e-3
                    && (*b - *a).unit().dot((*to - *from).unit()).abs() > 1.0 - 1e-6
                    && (*from - *a).cross((*b - *a).unit()).size() > 1e-3
                    && bare(other_label) == mine
                    && (!*hole || !*own || !*other_own))
        };
        let Some(Size::Round {
            twins: known,
            label,
            ..
        }) = out.iter_mut().find(same)
        else {
            out.push(size);
            continue;
        };
        known.push(*from);
        known.extend(twins);
        let rest = bare(label).to_owned();
        *label = format!("{}{rest}", times(known.len() + 1));
    }
    out
}
