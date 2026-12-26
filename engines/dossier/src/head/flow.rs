use std::cmp::Ordering;

use arc_design::Fact;
use arc_syntax::DIM_STEP;

use super::Head;
use crate::graph::inside;

const RATE: [i16; 4] = [0, 0, -DIM_STEP, 0];
const TORQUE: [i16; 4] = [2 * DIM_STEP, DIM_STEP, -2 * DIM_STEP, 0];

#[derive(Clone, Copy)]
pub(super) struct Flow {
    pub(super) whole: bool,
    pub(super) rate: Option<f64>,
    pub(super) torque: Option<f64>,
    pub(super) index: usize,
}

fn measure<'d>(
    facts: impl Iterator<Item = &'d Fact>,
    dims: [i16; 4],
    choose: fn(f64, f64) -> f64,
) -> Option<f64> {
    facts
        .filter_map(|fact| {
            let number = fact.value.number()?;
            let value = number.base.abs();
            (number.dims[..4] == dims && value.is_finite() && value > 0.0).then_some(value)
        })
        .reduce(choose)
}

pub(super) fn of(head: &Head<'_>, index: usize) -> Flow {
    let pick = |dims: [i16; 4], choose: fn(f64, f64) -> f64| {
        let inputs = head
            .node
            .facts
            .iter()
            .filter(|fact| !fact.hidden && fact.input);
        let all = head.node.facts.iter().filter(|fact| !fact.hidden);
        measure(inputs, dims, choose).or_else(|| measure(all, dims, choose))
    };
    Flow {
        whole: !head.node.path.contains('.'),
        rate: pick(RATE, f64::max),
        torque: pick(TORQUE, f64::min),
        index,
    }
}

fn cmp_opt(a: Option<f64>, b: Option<f64>, cmp: fn(f64, f64) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => cmp(a, b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

pub(super) fn cmp(a: &Flow, b: &Flow) -> Ordering {
    a.whole
        .cmp(&b.whole)
        .then_with(|| cmp_opt(a.rate, b.rate, |x, y| y.total_cmp(&x)))
        .then_with(|| cmp_opt(a.torque, b.torque, |x, y| x.total_cmp(&y)))
        .then(a.index.cmp(&b.index))
}

fn multi_rate(head: &Head<'_>) -> bool {
    let is_rate = |fact: &&Fact| {
        fact.value
            .number()
            .is_some_and(|n| n.dims[..4] == RATE && n.base.is_finite() && n.base.abs() > 0.0)
    };
    let inputs = head
        .node
        .facts
        .iter()
        .filter(|fact| !fact.hidden && fact.input);
    let pick: Vec<&Fact> = if inputs.clone().any(|fact| is_rate(&fact)) {
        inputs.collect()
    } else {
        head.node.facts.iter().filter(|fact| !fact.hidden).collect()
    };
    let mut seen: Vec<f64> = Vec::new();
    for value in pick
        .into_iter()
        .filter(is_rate)
        .filter_map(|fact| fact.value.number().map(|n| n.base.abs()))
    {
        if !seen
            .iter()
            .any(|old| (old - value).abs() <= value.max(*old) * 1e-3)
        {
            seen.push(value);
        }
    }
    seen.len() > 1
}

enum Side {
    Deps,
    Users,
}

fn propagate(
    edges: &[Vec<usize>],
    fixed: &[bool],
    donate: &[bool],
    direct_torque: &[bool],
    flows: &mut [Flow],
    side: Side,
) {
    let count = flows.len();
    for _ in 0..count {
        let mut changed = false;
        for index in 0..count {
            let skip = match side {
                Side::Deps => fixed.get(index).copied().unwrap_or(true),
                Side::Users => flows.get(index).is_none_or(|one| one.rate.is_some()),
            };
            if skip || flows.get(index).is_none_or(|one| one.whole) {
                continue;
            }
            let Some(peers) = edges.get(index) else {
                continue;
            };
            let candidates = peers.iter().filter_map(|peer| {
                let one = flows.get(*peer)?;
                let allowed = donate.get(*peer).copied().unwrap_or(false);
                (allowed && !one.whole).then_some((one.rate?, one.torque))
            });
            let best = match side {
                Side::Deps => candidates.min_by(|(a, _), (b, _)| a.total_cmp(b)),
                Side::Users => candidates.max_by(|(a, _), (b, _)| a.total_cmp(b)),
            };
            if let Some((rate, torque)) = best
                && let Some(dst) = flows.get_mut(index)
                && dst.rate != Some(rate)
            {
                dst.rate = Some(rate);
                if !direct_torque.get(index).copied().unwrap_or(true) && dst.torque.is_none() {
                    dst.torque = torque;
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

pub(super) fn inherit(heads: &[Head<'_>], needs: &[Vec<usize>], flows: &mut [Flow]) {
    let count = flows.len();
    let donate: Vec<bool> = heads
        .iter()
        .map(|head| head.node.path.contains('.') && !multi_rate(head))
        .collect();
    let direct_torque: Vec<bool> = flows.iter().map(|one| one.torque.is_some()).collect();
    let mut fixed_rate: Vec<bool> = flows.iter().map(|one| one.rate.is_some()).collect();
    for index in 0..count {
        if fixed_rate.get(index).copied().unwrap_or(true)
            || flows.get(index).is_none_or(|one| one.whole)
        {
            continue;
        }
        let Some(path) = heads.get(index).map(|head| head.node.path.as_str()) else {
            continue;
        };
        let owner = heads
            .iter()
            .enumerate()
            .filter(|(other, head)| {
                *other != index
                    && donate.get(*other).copied().unwrap_or(false)
                    && flows.get(*other).is_some_and(|one| one.rate.is_some())
                    && inside(path, &head.node.path)
            })
            .max_by_key(|(_, head)| head.node.path.len())
            .map(|(other, _)| other);
        if let Some(owner) = owner
            && let Some(src) = flows.get(owner).copied()
            && let Some(dst) = flows.get_mut(index)
        {
            dst.rate = src.rate;
            if dst.torque.is_none() {
                dst.torque = src.torque;
            }
            if let Some(flag) = fixed_rate.get_mut(index) {
                *flag = true;
            }
        }
    }
    let mut consumers: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (owner, deps) in needs.iter().enumerate() {
        for dep in deps {
            if *dep != owner
                && let Some(list) = consumers.get_mut(*dep)
                && !list.contains(&owner)
            {
                list.push(owner);
            }
        }
    }
    propagate(
        needs,
        &fixed_rate,
        &donate,
        &direct_torque,
        flows,
        Side::Deps,
    );
    let frozen: Vec<bool> = flows.iter().map(|one| one.rate.is_some()).collect();
    propagate(
        &consumers,
        &frozen,
        &donate,
        &direct_torque,
        flows,
        Side::Users,
    );
    let frozen: Vec<bool> = flows.iter().map(|one| one.rate.is_some()).collect();
    propagate(needs, &frozen, &donate, &direct_torque, flows, Side::Deps);
}
