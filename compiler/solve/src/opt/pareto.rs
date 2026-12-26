use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ParetoError {
    #[error("empty objective vector at candidate {index}")]
    EmptyObjectives { index: usize },
    #[error("inconsistent objective count: expected {expected}, got {got} at candidate {index}")]
    InconsistentObjectives {
        expected: usize,
        got: usize,
        index: usize,
    },
    #[error("non-finite objective value at candidate {index}, objective {objective}")]
    NonFiniteObjective { index: usize, objective: usize },
}

pub fn dominates(a: &[f64], b: &[f64]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut strictly_better = false;
    for (&av, &bv) in a.iter().zip(b.iter()) {
        if av > bv {
            return false;
        }
        if av < bv {
            strictly_better = true;
        }
    }
    strictly_better
}

#[derive(Clone, Copy, PartialEq)]
struct OrdF64(f64);

impl Eq for OrdF64 {}

impl PartialOrd for OrdF64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrdF64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

fn canonical(value: f64) -> f64 {
    value + 0.0
}

fn row_slice(flat: &[f64], index: usize, dims: usize) -> &[f64] {
    let start = index.saturating_mul(dims);
    let end = start.saturating_add(dims);
    flat.get(start..end).unwrap_or(&[])
}

fn row_eq(a: &[f64], b: &[f64]) -> bool {
    a.iter()
        .zip(b.iter())
        .all(|(&av, &bv)| av.to_bits() == bv.to_bits())
}

fn row_cmp_lex(a: &[f64], b: &[f64]) -> Ordering {
    for (&av, &bv) in a.iter().zip(b.iter()) {
        let ord = av.total_cmp(&bv);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

fn prefilter_candidates(flat: &[f64], count: usize, dims: usize) -> Vec<usize> {
    if count <= 1 {
        return (0..count).collect();
    }
    let first = row_slice(flat, 0, dims);
    let mut min_v = first.to_vec();
    let mut max_v = first.to_vec();
    for i in 1..count {
        let row = row_slice(flat, i, dims);
        for ((lo, hi), &val) in min_v.iter_mut().zip(max_v.iter_mut()).zip(row.iter()) {
            if val < *lo {
                *lo = val;
            }
            if val > *hi {
                *hi = val;
            }
        }
    }
    let mut inv_span = Vec::with_capacity(dims);
    for (&lo, &hi) in min_v.iter().zip(max_v.iter()) {
        let span = hi - lo;
        if span.is_finite() && span > 0.0 {
            inv_span.push(1.0 / span);
        } else {
            inv_span.push(0.0);
        }
    }
    let mut best_idx = 0usize;
    let mut best_score = f64::INFINITY;
    for i in 0..count {
        let row = row_slice(flat, i, dims);
        let mut score = 0.0;
        for ((&val, &lo), &inv) in row.iter().zip(min_v.iter()).zip(inv_span.iter()) {
            if inv > 0.0 {
                score += (val - lo) * inv;
            }
        }
        if score < best_score {
            best_score = score;
            best_idx = i;
        }
    }
    let pivot = row_slice(flat, best_idx, dims);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        if i == best_idx || !dominates(pivot, row_slice(flat, i, dims)) {
            out.push(i);
        }
    }
    out
}

fn mark_1d(flat: &[f64], keep: &mut [u8]) {
    let Some(&first) = flat.first() else {
        return;
    };
    let min_val = flat.iter().copied().fold(first, f64::min);
    for (flag, &val) in keep.iter_mut().zip(flat.iter()) {
        if val <= min_val {
            *flag = 1;
        }
    }
}

fn mark_2d(flat: &[f64], count: usize, keep: &mut [u8]) {
    let mut order = prefilter_candidates(flat, count, 2);
    order.sort_unstable_by(|&a, &b| {
        let (ax, ay) = match row_slice(flat, a, 2) {
            &[x, y] => (x, y),
            _ => (0.0, 0.0),
        };
        let (bx, by) = match row_slice(flat, b, 2) {
            &[x, y] => (x, y),
            _ => (0.0, 0.0),
        };
        ax.total_cmp(&bx).then_with(|| ay.total_cmp(&by))
    });
    let mut best_y = f64::INFINITY;
    let mut has_best = false;
    let mut pos = 0usize;
    while let Some(&first) = order.get(pos) {
        let (gx, gy) = match row_slice(flat, first, 2) {
            &[x, y] => (x, y),
            _ => break,
        };
        let mut end = pos + 1;
        while let Some(&next_idx) = order.get(end) {
            let nx = match row_slice(flat, next_idx, 2) {
                &[x, _] => x,
                _ => break,
            };
            if nx.to_bits() != gx.to_bits() {
                break;
            }
            end += 1;
        }
        if !has_best || gy < best_y {
            if let Some(group) = order.get(pos..end) {
                for &idx in group {
                    let y = match row_slice(flat, idx, 2) {
                        &[_, y] => y,
                        _ => break,
                    };
                    if y <= gy {
                        if let Some(flag) = keep.get_mut(idx) {
                            *flag = 1;
                        }
                    } else {
                        break;
                    }
                }
            }
            best_y = gy;
            has_best = true;
        }
        pos = end;
    }
}

fn mark_3d(flat: &[f64], count: usize, keep: &mut [u8]) {
    let mut order = prefilter_candidates(flat, count, 3);
    order.sort_unstable_by(|&a, &b| row_cmp_lex(row_slice(flat, a, 3), row_slice(flat, b, 3)));
    let mut frontier: BTreeMap<OrdF64, f64> = BTreeMap::new();
    let mut stale: Vec<OrdF64> = Vec::new();
    let mut pos = 0usize;
    while let Some(&first) = order.get(pos) {
        let first_row = row_slice(flat, first, 3);
        let (py, pz) = match first_row {
            &[_, y, z] => (y, z),
            _ => break,
        };
        let mut end = pos + 1;
        while let Some(&next_idx) = order.get(end) {
            if !row_eq(first_row, row_slice(flat, next_idx, 3)) {
                break;
            }
            end += 1;
        }
        let key = OrdF64(py);
        let dominated = frontier
            .range(..=key)
            .next_back()
            .is_some_and(|(_, &best_z)| best_z <= pz);
        if !dominated {
            if let Some(group) = order.get(pos..end) {
                for &idx in group {
                    if let Some(flag) = keep.get_mut(idx) {
                        *flag = 1;
                    }
                }
            }
            stale.clear();
            for (&sy, &sz) in frontier.range(key..) {
                if sz >= pz {
                    stale.push(sy);
                } else {
                    break;
                }
            }
            for sy in &stale {
                frontier.remove(sy);
            }
            frontier.insert(key, pz);
        }
        pos = end;
    }
}

fn mark_nd(flat: &[f64], count: usize, dims: usize, keep: &mut [u8]) {
    let mut order = prefilter_candidates(flat, count, dims);
    order
        .sort_unstable_by(|&a, &b| row_cmp_lex(row_slice(flat, a, dims), row_slice(flat, b, dims)));
    let mut skyline: Vec<f64> = Vec::with_capacity(order.len().saturating_mul(dims));
    let mut pos = 0usize;
    while let Some(&first) = order.get(pos) {
        let first_row = row_slice(flat, first, dims);
        let mut end = pos + 1;
        while let Some(&next_idx) = order.get(end) {
            if !row_eq(first_row, row_slice(flat, next_idx, dims)) {
                break;
            }
            end += 1;
        }
        let tail = first_row.get(1..).unwrap_or(&[]);
        let dominated = skyline.chunks_exact(dims).any(|prior| {
            prior
                .get(1..)
                .unwrap_or(&[])
                .iter()
                .zip(tail.iter())
                .all(|(&pv, &cv)| pv <= cv)
        });
        if !dominated {
            if let Some(group) = order.get(pos..end) {
                for &idx in group {
                    if let Some(flag) = keep.get_mut(idx) {
                        *flag = 1;
                    }
                }
            }
            skyline.extend_from_slice(first_row);
        }
        pos = end;
    }
}

pub fn pareto_front<T, F>(candidates: &[T], mut objectives: F) -> Result<Vec<&T>, ParetoError>
where
    F: FnMut(&T) -> Vec<f64>,
{
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let count = candidates.len();
    let mut expected_dims: Option<usize> = None;
    let mut flat = Vec::new();

    for (index, candidate) in candidates.iter().enumerate() {
        let obj = objectives(candidate);
        if obj.is_empty() {
            return Err(ParetoError::EmptyObjectives { index });
        }
        if let Some(expected) = expected_dims {
            if obj.len() != expected {
                return Err(ParetoError::InconsistentObjectives {
                    expected,
                    got: obj.len(),
                    index,
                });
            }
        } else {
            let len = obj.len();
            expected_dims = Some(len);
            flat.reserve(count.saturating_mul(len));
        }
        for (objective, &val) in obj.iter().enumerate() {
            if !val.is_finite() {
                return Err(ParetoError::NonFiniteObjective { index, objective });
            }
            flat.push(canonical(val));
        }
    }

    let dims = expected_dims.unwrap_or(0);
    let mut keep = vec![0_u8; count];
    match dims {
        1 => mark_1d(&flat, &mut keep),
        2 => mark_2d(&flat, count, &mut keep),
        3 => mark_3d(&flat, count, &mut keep),
        _ => mark_nd(&flat, count, dims, &mut keep),
    }

    let mut front = Vec::new();
    for (candidate, &flag) in candidates.iter().zip(keep.iter()) {
        if flag != 0 {
            front.push(candidate);
        }
    }
    Ok(front)
}
