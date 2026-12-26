use std::collections::{BTreeMap, BTreeSet};

use arc_geom::SpatialIndex;

use super::flat::Flat;
use super::joined::{Joined, joined};
use super::mate::{Axis, Edge, Lie};
use super::teeth::{Cut, FEWEST, SLACK, Section, on, toothed};

const INTO: f64 = 0.1;
const SHORT: f64 = 1e-6;

fn slanted([a, b]: Edge) -> bool {
    (b[0] - a[0]).abs() > SLACK && (b[1] - a[1]).abs() > SLACK
}

fn length([a, b]: Edge) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn sides(own: &Joined, all: &[Flat]) -> Vec<Edge> {
    let flats = own.flats.iter().filter_map(|at| all.get(*at));
    flats
        .filter(|flat| flat.round().is_none())
        .flat_map(|flat| flat.points.iter().zip(flat.points.iter().skip(1)))
        .map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
        .filter(|side| length(*side) > SHORT)
        .collect()
}

fn teeth(sides: &[Edge]) -> Vec<Edge> {
    let mut alike: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
    for own in sides.iter().filter(|own| slanted(**own)) {
        let key = format!("{:.1}", length(*own));
        alike.entry(key).or_default().push(*own);
    }
    let many = alike.into_values().filter(|own| own.len() >= FEWEST);
    many.flat_map(|own| runs(&own)).collect()
}

fn runs(own: &[Edge]) -> Vec<Edge> {
    let around = |[x, y]: [f64; 2]| [x - SLACK, y - SLACK, x + SLACK, y + SLACK];
    let ends: Vec<[f64; 4]> = own.iter().flatten().map(|end| around(*end)).collect();
    let index = SpatialIndex::bulk_load(&ends);
    let turned = |[a, b]: Edge, [c, d]: Edge| {
        let cross = (b[0] - a[0]).mul_add(d[1] - c[1], -((b[1] - a[1]) * (d[0] - c[0])));
        cross.abs() > SLACK
    };
    let next = |one: Edge| {
        let close = one.into_iter();
        let close = close.flat_map(|end| index.query_point(end[0], end[1], SLACK));
        close
            .map(|at| at / 2)
            .filter(|at| own.get(*at).is_some_and(|other| turned(one, *other)))
            .collect::<Vec<_>>()
    };
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut out = Vec::new();
    for (at, first) in own.iter().enumerate() {
        let mut open = vec![at];
        let mut long = 0;
        while let Some(at) = open.pop() {
            if let Some(edge) = own.get(at)
                && seen.insert(at)
            {
                long += 1;
                open.extend(next(*edge));
            }
        }
        if long > 1 {
            out.push(*first);
        }
    }
    out
}

fn outward(own: &Section) -> bool {
    let Some(Axis { lies, at }) = own.axis else {
        return false;
    };
    let side = |[x, y]: [f64; 2]| if lies == Lie::Upright { x - at } else { y - at };
    let far = own.rims.iter().flatten();
    let far = far.map(|end| side(*end).abs()).fold(0.0, f64::max);
    [-1.0, 1.0].into_iter().all(|way| {
        let tips = own.rims.iter().filter(|rim| {
            slanted(**rim)
                && rim
                    .iter()
                    .any(|end| (side(*end) * way - far).abs() <= SLACK)
        });
        tips.count() >= FEWEST
    })
}

fn same(one: [f64; 4], two: [f64; 4]) -> bool {
    let sides = one.iter().zip(two);
    sides.fold(true, |held, (a, b)| held && (a - b).abs() <= SLACK)
}

fn cuts(all: &[Flat]) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    for own in joined(all, &[]).iter().filter(|own| own.home.is_none()) {
        for [a, b] in teeth(&sides(own, all)) {
            let middle = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
            for way in [-INTO, INTO] {
                let spot = [
                    way.mul_add(a[1] - b[1], middle[0]),
                    way.mul_add(b[0] - a[0], middle[1]),
                ];
                let Some((area, rims)) = own.face(all, spot) else {
                    continue;
                };
                if !out.iter().any(|kept| same(kept.area, area)) {
                    out.extend(Cut::drawn(&rims));
                }
            }
        }
    }
    out
}

pub(super) fn loose(all: &[Flat], filled: &[Cut], known: &[Section]) -> Vec<Section> {
    let mut drawn = cuts(all);
    drawn.retain(|own| !filled.iter().any(|kept| same(kept.area, own.area)));
    let mut found = toothed(&drawn, all);
    found.retain(|own| outward(own) && !known.iter().any(|kept| same(kept.area, own.area)));
    for own in &mut found {
        own.tops.retain(|top| *top != usize::MAX);
        let mine: Vec<&Flat> = all
            .iter()
            .filter(|flat| own.tops.contains(&flat.top))
            .collect();
        let covered = |[a, b]: &Edge| {
            let (x, y) = (f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1]));
            let mut sides = mine
                .iter()
                .flat_map(|flat| flat.points.iter().zip(flat.points.iter().skip(1)));
            sides.any(|(a, b)| on(&[[a.x, a.y], [b.x, b.y]], x, y))
        };
        own.open = !own.rims.iter().all(covered);
    }
    found.retain(|own| !own.tops.is_empty());
    found
}
