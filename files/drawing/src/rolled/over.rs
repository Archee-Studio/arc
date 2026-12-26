use std::collections::BTreeMap;

use arc_geom::sheet::Item;

use super::flat::Flat;
use super::seam::cornered;
use super::teeth::on;

const STEPS: u8 = 16;

type Edge = [[f64; 2]; 2];

fn spots(own: &Flat) -> Vec<[f64; 2]> {
    let Some((a, b)) = own.ends() else {
        return own.points.iter().map(|p| [p.x, p.y]).collect();
    };
    (0..STEPS)
        .map(|step| (f64::from(step) + 0.5) / f64::from(STEPS))
        .map(|part| {
            [
                (b.x - a.x).mul_add(part, a.x),
                (b.y - a.y).mul_add(part, a.y),
            ]
        })
        .collect()
}

fn lies(edges: &[Edge], [x, y]: [f64; 2]) -> bool {
    edges.iter().any(|edge| on(edge, x, y))
}

pub(super) fn mostly(own: &Flat, edges: &[Edge], taken: &[Edge]) -> bool {
    let all = spots(own);
    let mut held = all.clone();
    held.retain(|spot| lies(edges, *spot));
    let again = held.iter().filter(|spot| lies(taken, **spot)).count();
    let ends = own.ends().map(|(a, b)| [[a.x, a.y], [b.x, b.y]]);
    let ended = ends.is_some_and(|ends| ends.iter().all(|end| lies(edges, *end)));
    let tied = held.len() == all.len()
        || ends.is_none_or(|ends| ends.iter().any(|end| cornered(edges, *end)));
    let enough = held.len() * 4 >= all.len() * 3 || ended && held.len() * 3 >= all.len();
    let enough = enough && tied;
    enough && again * 2 < held.len()
}

fn covered(own: &Flat, edges: &[Edge]) -> bool {
    let all = spots(own);
    let held = all.iter().filter(|spot| lies(edges, **spot)).count();
    own.ends().is_some() && held * 2 >= all.len()
}

pub(super) fn parted(items: &[Item], all: &[Flat], tops: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let layer = |top: usize| items.get(top).map(|item| item.look.layer);
    let mut lines: BTreeMap<usize, Vec<&Flat>> = BTreeMap::new();
    for flat in all.iter().filter(|own| !own.nested && !own.filled()) {
        if tops.contains(&flat.top) {
            lines.entry(flat.top).or_default().push(flat);
        }
    }
    let mut layers: BTreeMap<u32, usize> = BTreeMap::new();
    for own in lines.keys().filter_map(|top| layer(*top)) {
        *layers.entry(own).or_default() += 1;
    }
    let Some((main, count)) = layers.iter().max_by_key(|own| *own.1) else {
        return (tops.to_vec(), Vec::new());
    };
    if layers.values().filter(|own| *own == count).count() > 1 {
        return (tops.to_vec(), Vec::new());
    }
    let edges: Vec<Edge> = lines
        .iter()
        .filter(|(top, _)| layer(**top) == Some(*main))
        .flat_map(|(_, flats)| flats.iter().filter_map(|own| own.ends()))
        .map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
        .collect();
    let under = |top: &usize| {
        layer(*top) != Some(*main)
            && lines
                .get(top)
                .is_some_and(|flats| flats.iter().all(|own| covered(own, &edges)))
    };
    let (over, own) = tops.iter().partition(|top| under(top));
    (own, over)
}

pub(super) fn said(over: &[String], name: &str) -> String {
    if over.is_empty() {
        return String::new();
    }
    format!(
        "; not part of {name}: {}, lines on another layer lying on its edges, likely of the part next to it",
        over.join(" ")
    )
}
