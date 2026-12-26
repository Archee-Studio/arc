use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use arc_design::{Line, Spot};
use num_rational::BigRational as Exact;
use serde::Serialize;

const MOST: usize = 4;
const WIDE: usize = 14;
const ROWS: usize = 400;
const FX_K: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Default)]
struct FxHasher(u64);

impl FxHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(FX_K);
    }
}

impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for &arr in chunks {
            self.mix(u64::from_ne_bytes(arr));
        }
        for &byte in remainder {
            self.mix(u64::from(byte));
        }
    }

    fn write_usize(&mut self, value: usize) {
        self.mix(u64::try_from(value).unwrap_or(0));
    }

    fn write_u64(&mut self, value: u64) {
        self.mix(value);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
type FastSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

fn is_nonzero(value: f64) -> bool {
    (value.to_bits() & 0x7fff_ffff_ffff_ffff) != 0
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Conflict {
    pub(crate) checks: Vec<String>,
    pub(crate) proven: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) smallest_changes: Vec<crate::tune::lever::Remedy>,
}

#[derive(Clone)]
struct Row {
    base: Exact,
    slopes: Vec<(Spot, Exact)>,
}

impl Row {
    fn new(line: &Line, fixed: &BTreeMap<Spot, f64>) -> Option<Self> {
        let mut base = Exact::from_float(line.base)?;
        let mut slopes = Vec::with_capacity(line.slopes.len());
        for (spot, slope) in &line.slopes {
            let factor = Exact::from_float(*slope)?;
            if let Some(value) = fixed.get(spot) {
                base += factor * Exact::from_float(*value)?;
            } else if is_nonzero(*slope) {
                slopes.push((*spot, factor));
            }
        }
        slopes.sort_unstable_by_key(|&(spot, _)| spot);
        Some(Self { base, slopes })
    }
}

#[derive(Clone)]
struct DenseRow {
    weights: Vec<(usize, Exact)>,
    base: Exact,
    slopes: Vec<(usize, Exact)>,
}

fn push_scaled(
    out: &mut Vec<(usize, Exact)>,
    key: usize,
    val: &Exact,
    weight: &Exact,
    zero: &Exact,
    skip: Option<usize>,
) {
    if skip == Some(key) {
        return;
    }
    let prod = val * weight;
    if &prod != zero {
        out.push((key, prod));
    }
}

fn merge_terms(
    left: &[(usize, Exact)],
    w_left: &Exact,
    right: &[(usize, Exact)],
    w_right: &Exact,
    skip: Option<usize>,
) -> Vec<(usize, Exact)> {
    let zero = Exact::default();
    let mut out = Vec::with_capacity(left.len() + right.len());
    let mut i = 0usize;
    let mut j = 0usize;
    while let (Some((kl, vl)), Some((kr, vr))) = (left.get(i), right.get(j)) {
        match kl.cmp(kr) {
            Ordering::Less => {
                push_scaled(&mut out, *kl, vl, w_left, &zero, skip);
                i += 1;
            }
            Ordering::Greater => {
                push_scaled(&mut out, *kr, vr, w_right, &zero, skip);
                j += 1;
            }
            Ordering::Equal => {
                if skip != Some(*kl) {
                    let sum = vl * w_left + vr * w_right;
                    if sum != zero {
                        out.push((*kl, sum));
                    }
                }
                i += 1;
                j += 1;
            }
        }
    }
    while let Some((kl, vl)) = left.get(i) {
        push_scaled(&mut out, *kl, vl, w_left, &zero, skip);
        i += 1;
    }
    while let Some((kr, vr)) = right.get(j) {
        push_scaled(&mut out, *kr, vr, w_right, &zero, skip);
        j += 1;
    }
    out
}

fn slope_at(row: &DenseRow, spot: usize) -> Option<&Exact> {
    row.slopes
        .binary_search_by_key(&spot, |&(key, _)| key)
        .ok()
        .and_then(|idx| row.slopes.get(idx).map(|(_, val)| val))
}

impl DenseRow {
    fn join(&self, other: &Self, spot: usize) -> Option<Self> {
        let zero = Exact::default();
        let up = slope_at(self, spot)?;
        let down = -slope_at(other, spot)?;
        if up <= &zero || down <= zero {
            return None;
        }
        let weights = merge_terms(&self.weights, &down, &other.weights, up, None);
        let slopes = merge_terms(&self.slopes, &down, &other.slopes, up, Some(spot));
        Some(Self {
            weights,
            base: &self.base * &down + &other.base * up,
            slopes,
        })
    }
}

fn certifies_dense(inputs: &[&DenseRow], weights: &[(usize, Exact)], num_spots: usize) -> bool {
    let zero = Exact::default();
    let mut constant = Exact::default();
    let mut terms = vec![Exact::default(); num_spots];
    for (index, weight) in weights {
        let Some(input) = inputs.get(*index) else {
            return false;
        };
        if weight < &zero {
            return false;
        }
        constant += &input.base * weight;
        for (spot, coeff) in &input.slopes {
            if let Some(slot) = terms.get_mut(*spot) {
                *slot += coeff * weight;
            }
        }
    }
    constant < zero && terms.iter().all(|v| v == &zero)
}

#[cfg(test)]
fn certifies(inputs: &[&Row], weights: &BTreeMap<usize, Exact>) -> bool {
    let mut spots: Vec<Spot> = inputs
        .iter()
        .flat_map(|row| row.slopes.iter().map(|&(spot, _)| spot))
        .collect();
    spots.sort_unstable();
    spots.dedup();
    let lookup: FastMap<Spot, usize> = spots
        .iter()
        .enumerate()
        .map(|(id, &spot)| (spot, id))
        .collect();
    let dense: Vec<DenseRow> = inputs
        .iter()
        .map(|row| DenseRow {
            weights: Vec::new(),
            base: row.base.clone(),
            slopes: row
                .slopes
                .iter()
                .filter_map(|(spot, val)| Some((*lookup.get(spot)?, val.clone())))
                .collect(),
        })
        .collect();
    let refs: Vec<&DenseRow> = dense.iter().collect();
    let flat_weights: Vec<(usize, Exact)> = weights
        .iter()
        .map(|(&idx, val)| (idx, val.clone()))
        .collect();
    certifies_dense(&refs, &flat_weights, spots.len())
}

fn slack_dense(row: &DenseRow, values: &[Option<Exact>]) -> Exact {
    let mut total = row.base.clone();
    for (spot, k) in &row.slopes {
        if let Some(Some(value)) = values.get(*spot) {
            total += k * value;
        }
    }
    total
}

fn witness_dense(rows: &[&DenseRow], num_spots: usize) -> bool {
    let zero = Exact::default();
    if rows.iter().all(|r| r.base >= zero) {
        return true;
    }
    let mut values: Vec<Option<Exact>> = vec![None; num_spots];
    for row in rows {
        let residual = slack_dense(row, &values);
        if residual >= zero {
            continue;
        }
        let Some((spot, slope)) = row
            .slopes
            .iter()
            .find(|(s, _)| values.get(*s).is_some_and(Option::is_none))
        else {
            return false;
        };
        if let Some(slot) = values.get_mut(*spot) {
            *slot = Some(-residual / slope);
        }
    }
    rows.iter().all(|r| slack_dense(r, &values) >= zero)
}

fn clash(inputs: &[&DenseRow], num_spots: usize) -> bool {
    let zero = Exact::default();
    if inputs.iter().all(|r| r.base >= zero) {
        return false;
    }
    let mut rows: Vec<DenseRow> = inputs
        .iter()
        .enumerate()
        .map(|(index, row)| DenseRow {
            weights: vec![(index, Exact::from_integer(1.into()))],
            base: row.base.clone(),
            slopes: row.slopes.clone(),
        })
        .collect();
    loop {
        if let Some(witness) = rows.iter().find(|r| r.slopes.is_empty() && r.base < zero) {
            return certifies_dense(inputs, &witness.weights, num_spots);
        }
        let Some(spot) = rows
            .iter()
            .find_map(|row| row.slopes.first().map(|&(key, _)| key))
        else {
            return false;
        };
        let mut rest = Vec::with_capacity(rows.len());
        let mut up = Vec::new();
        let mut down = Vec::new();
        for row in rows {
            match slope_at(&row, spot) {
                Some(val) if val > &zero => up.push(row),
                Some(val) if val < &zero => down.push(row),
                _ => rest.push(row),
            }
        }
        if up.len().saturating_mul(down.len()) > ROWS.saturating_sub(rest.len()) {
            return false;
        }
        rows = rest;
        for one in &up {
            for other in &down {
                let Some(joined) = one.join(other, spot) else {
                    continue;
                };
                if joined.slopes.is_empty()
                    && joined.base < zero
                    && certifies_dense(inputs, &joined.weights, num_spots)
                {
                    return true;
                }
                rows.push(joined);
            }
        }
        if rows.len() > ROWS {
            return false;
        }
    }
}

fn grow<'a>(
    rows: &'a [(usize, Vec<DenseRow>)],
    from: usize,
    (chosen, size): (&mut Vec<usize>, usize),
    held: &mut Vec<&'a DenseRow>,
    num_spots: usize,
) -> bool {
    if chosen.len() == size {
        return clash(held, num_spots);
    }
    let remaining = size - chosen.len();
    if rows.len().saturating_sub(from) < remaining {
        return false;
    }
    for (at, (index, more)) in rows
        .iter()
        .enumerate()
        .take(rows.len() + 1 - remaining)
        .skip(from)
    {
        chosen.push(*index);
        let previous = held.len();
        held.extend(more);
        if grow(rows, at + 1, (chosen, size), held, num_spots) {
            return true;
        }
        held.truncate(previous);
        chosen.pop();
    }
    false
}

fn convert_rows(lines: &[Line], fixed: &BTreeMap<Spot, f64>) -> Option<Vec<Row>> {
    lines.iter().map(|line| Row::new(line, fixed)).collect()
}

fn collect_near(
    target: usize,
    own: &[Row],
    lines: &[(usize, &[Line])],
    fixed: &BTreeMap<Spot, f64>,
) -> Vec<(usize, Vec<Row>)> {
    let frontier: FastSet<Spot> = own
        .iter()
        .flat_map(|r| r.slopes.iter().map(|&(spot, _)| spot))
        .collect();
    if frontier.is_empty() {
        return Vec::new();
    }
    let mut selected = vec![false; lines.len()];
    let mut near = Vec::with_capacity(WIDE);
    let mut next: FastSet<Spot> = FastSet::default();
    for (pos, (index, group)) in lines.iter().enumerate() {
        if *index == target {
            if let Some(sel) = selected.get_mut(pos) {
                *sel = true;
            }
            continue;
        }
        let touches = group
            .iter()
            .flat_map(|line| &line.slopes)
            .any(|(spot, slope)| is_nonzero(*slope) && frontier.contains(spot));
        if !touches {
            continue;
        }
        let Some(rows) = convert_rows(group, fixed) else {
            if let Some(sel) = selected.get_mut(pos) {
                *sel = true;
            }
            continue;
        };
        for row in &rows {
            for &(spot, _) in &row.slopes {
                next.insert(spot);
            }
        }
        near.push((*index, rows));
        if let Some(sel) = selected.get_mut(pos) {
            *sel = true;
        }
        if near.len() == WIDE {
            return near;
        }
    }
    if next.is_empty() {
        return near;
    }
    expand_near_arena(&mut near, &mut selected, next, lines, fixed);
    near
}

fn expand_near_arena(
    near: &mut Vec<(usize, Vec<Row>)>,
    selected: &mut [bool],
    mut frontier: FastSet<Spot>,
    lines: &[(usize, &[Line])],
    fixed: &BTreeMap<Spot, f64>,
) {
    let mut head: FastMap<Spot, u32> =
        FastMap::with_capacity_and_hasher(lines.len() * 2, BuildHasherDefault::default());
    let mut edge_pos: Vec<u32> = Vec::with_capacity(lines.len() * 2);
    let mut edge_next: Vec<u32> = Vec::with_capacity(lines.len() * 2);
    let none = u32::MAX;
    for (pos, (_, group)) in lines.iter().enumerate() {
        if selected.get(pos).copied().unwrap_or(true) {
            continue;
        }
        let Ok(p32) = u32::try_from(pos) else {
            continue;
        };
        for line in *group {
            for (spot, slope) in &line.slopes {
                if !is_nonzero(*slope) {
                    continue;
                }
                let Ok(eid) = u32::try_from(edge_pos.len()) else {
                    break;
                };
                let prev = head.insert(*spot, eid).unwrap_or(none);
                edge_pos.push(p32);
                edge_next.push(prev);
            }
        }
    }
    let mut seen_stamp = vec![0u32; lines.len()];
    let mut stamp = 1u32;
    let mut cands = Vec::with_capacity(64);
    let mut next_spots = Vec::with_capacity(32);
    while !frontier.is_empty() && near.len() < WIDE {
        cands.clear();
        for spot in &frontier {
            let mut cur = head.get(spot).copied().unwrap_or(none);
            while cur != none {
                let ci = usize::try_from(cur).unwrap_or(0);
                let pos = usize::try_from(edge_pos.get(ci).copied().unwrap_or(0)).unwrap_or(0);
                if !selected.get(pos).copied().unwrap_or(true)
                    && seen_stamp.get(pos).copied().unwrap_or(stamp) != stamp
                {
                    if let Some(st) = seen_stamp.get_mut(pos) {
                        *st = stamp;
                    }
                    cands.push(pos);
                }
                cur = edge_next.get(ci).copied().unwrap_or(none);
            }
        }
        cands.sort_unstable();
        next_spots.clear();
        for &pos in &cands {
            let Some((index, group)) = lines.get(pos) else {
                continue;
            };
            if let Some(sel) = selected.get_mut(pos) {
                *sel = true;
            }
            let Some(rows) = convert_rows(group, fixed) else {
                continue;
            };
            for row in &rows {
                for &(spot, _) in &row.slopes {
                    next_spots.push(spot);
                }
            }
            near.push((*index, rows));
            if near.len() == WIDE {
                return;
            }
        }
        frontier.clear();
        for spot in next_spots.drain(..) {
            frontier.insert(spot);
        }
        stamp = stamp.wrapping_add(1).max(1);
    }
}

type DenseGroup = (usize, Vec<DenseRow>);
type InternedRows = (Vec<DenseRow>, Vec<DenseGroup>, usize);

fn intern_rows(own: &[Row], near: &[(usize, Vec<Row>)]) -> InternedRows {
    let mut spots: Vec<Spot> = own
        .iter()
        .chain(near.iter().flat_map(|(_, group)| group.iter()))
        .flat_map(|row| row.slopes.iter().map(|&(spot, _)| spot))
        .collect();
    spots.sort_unstable();
    spots.dedup();
    let lookup: FastMap<Spot, usize> = spots
        .iter()
        .enumerate()
        .map(|(id, &spot)| (spot, id))
        .collect();
    let to_dense = |row: &Row| DenseRow {
        weights: Vec::new(),
        base: row.base.clone(),
        slopes: row
            .slopes
            .iter()
            .filter_map(|(spot, val)| Some((*lookup.get(spot)?, val.clone())))
            .collect(),
    };
    let dense_own: Vec<DenseRow> = own.iter().map(to_dense).collect();
    let dense_near: Vec<(usize, Vec<DenseRow>)> = near
        .iter()
        .map(|(idx, group)| (*idx, group.iter().map(to_dense).collect()))
        .collect();
    (dense_own, dense_near, spots.len())
}

pub(crate) fn proven(
    target: usize,
    lines: &[(usize, &[Line])],
    fixed: &BTreeMap<Spot, f64>,
) -> Option<Vec<usize>> {
    let (_, own_lines) = lines.iter().find(|(index, _)| *index == target)?;
    let own = convert_rows(own_lines, fixed)?;
    let near = collect_near(target, &own, lines, fixed);
    let (dense_own, dense_near, num_spots) = intern_rows(&own, &near);
    if !dense_near.is_empty() {
        let all_refs: Vec<&DenseRow> = dense_own
            .iter()
            .chain(dense_near.iter().flat_map(|(_, group)| group.iter()))
            .collect();
        if witness_dense(&all_refs, num_spots) {
            return None;
        }
    }
    let mut held: Vec<&DenseRow> = dense_own.iter().collect();
    let mut chosen = vec![target];
    for size in 1..=MOST.min(dense_near.len() + 1) {
        if grow(&dense_near, 0, (&mut chosen, size), &mut held, num_spots) {
            return Some(chosen);
        }
    }
    None
}

#[cfg(test)]
#[path = "../benches/solver/cases.rs"]
mod cases;

#[cfg(test)]
#[path = "conflict.test.rs"]
mod tests;
