use super::block_solver::{BlockCsr, add3, dot3, mul3, sub3};

const MODES: usize = 6;

fn rigid_mode([ax, ay, az]: [f64; 3], fr: [bool; 3], idx: usize) -> [f64; 3] {
    let raw = match idx {
        0 => [1.0, 0.0, 0.0],
        1 => [0.0, 1.0, 0.0],
        2 => [0.0, 0.0, 1.0],
        3 => [0.0, -az, ay],
        4 => [az, 0.0, -ax],
        _ => [-ay, ax, 0.0],
    };
    [
        if fr[0] { 0.0 } else { raw[0] },
        if fr[1] { 0.0 } else { raw[1] },
        if fr[2] { 0.0 } else { raw[2] },
    ]
}

fn floor_bin(val: f64, limit: u32) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let (mut lo, mut hi) = (0_u32, limit.saturating_sub(1));
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if f64::from(mid) <= val {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

fn cholesky_in_place(size: usize, a: &mut [f64]) {
    for row in 0..size {
        let (above, rest) = a.split_at_mut(row * size);
        let Some(own) = rest.get_mut(..size) else { return };
        let was = own.get(row).copied().unwrap_or(0.0);
        for (col, before) in above.chunks_exact(size).enumerate() {
            let sum: f64 = own.iter().zip(before).take(col).map(|(x, y)| x * y).sum();
            let piv = before.get(col).copied().unwrap_or(0.0);
            if let Some(slot) = own.get_mut(col) {
                *slot = if piv > 0.0 { (*slot - sum) / piv } else { 0.0 };
            }
        }
        let left = was - own.iter().take(row).map(|x| x * x).sum::<f64>();
        if let Some(slot) = own.get_mut(row) {
            *slot = if left > was * 1e-9 && left.is_finite() { left.sqrt() } else { 0.0 };
        }
    }
}

pub(crate) struct CoarseSpace {
    node_box: Vec<Option<usize>>,
    arms: Vec<[f64; 3]>,
    pub(crate) size: usize,
    lower: Vec<f64>,
}

impl CoarseSpace {
    pub(crate) fn build(k: &BlockCsr, nodes: &[[f64; 3]], fixed: &[[bool; 3]]) -> Option<Self> {
        let first = nodes.first().copied()?;
        let (mut min_p, mut max_p) = (first, first);
        for &p in nodes.iter().skip(1) {
            min_p = [min_p[0].min(p[0]), min_p[1].min(p[1]), min_p[2].min(p[2])];
            max_p = [max_p[0].max(p[0]), max_p[1].max(p[1]), max_p[2].max(p[2])];
        }
        let span = sub3(max_p, min_p);
        let max_span = span[0].max(span[1]).max(span[2]);
        if max_span <= 1e-12 {
            return None;
        }
        let target_boxes = if nodes.len() > 2000 { 64.0 } else { 24.0 };
        let floor_s = 1e-6 * max_span;
        let vol = span[0].max(floor_s) * span[1].max(floor_s) * span[2].max(floor_s);
        let side = (vol / target_boxes).cbrt().max(max_span / 32.0);
        let dims = [
            floor_bin(span[0] / side, 32) + 1,
            floor_bin(span[1] / side, 32) + 1,
            floor_bin(span[2] / side, 32) + 1,
        ];
        let cell_of = |p: [f64; 3]| {
            (
                floor_bin((p[0] - min_p[0]) / span[0].max(1e-12) * f64::from(dims[0]), dims[0]),
                floor_bin((p[1] - min_p[1]) / span[1].max(1e-12) * f64::from(dims[1]), dims[1]),
                floor_bin((p[2] - min_p[2]) / span[2].max(1e-12) * f64::from(dims[2]), dims[2]),
            )
        };
        let cells: Vec<(u32, u32, u32)> = nodes.iter().map(|&p| cell_of(p)).collect();
        let mut names = Vec::new();
        for (&c, &fr) in cells.iter().zip(fixed.iter()) {
            if !(fr[0] && fr[1] && fr[2]) {
                names.push(c);
            }
        }
        if names.is_empty() {
            return None;
        }
        names.sort_unstable();
        names.dedup();
        if names.len() > 80 {
            return None;
        }
        let mut sums = vec![([0.0_f64; 3], 0.0_f64); names.len()];
        let mut node_box = Vec::with_capacity(nodes.len());
        for (&p, (&c, &fr)) in nodes.iter().zip(cells.iter().zip(fixed.iter())) {
            if fr[0] && fr[1] && fr[2] {
                node_box.push(None);
                continue;
            }
            let bid = names.binary_search(&c).ok();
            if let Some(id) = bid
                && let Some((sum, cnt)) = sums.get_mut(id)
            {
                *sum = add3(*sum, p);
                *cnt += 1.0;
            }
            node_box.push(bid);
        }
        let inv_side = 1.0 / side;
        let arms: Vec<[f64; 3]> = nodes
            .iter()
            .zip(node_box.iter())
            .map(|(&p, &bid)| {
                bid.and_then(|id| sums.get(id)).map_or([0.0; 3], |&(sum, cnt)| {
                    let c = [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt];
                    [(p[0] - c[0]) * inv_side, (p[1] - c[1]) * inv_side, (p[2] - c[2]) * inv_side]
                })
            })
            .collect();
        let size = names.len() * MODES;
        let mut lower = vec![0.0_f64; size * size];
        k.for_each_upper(|ri, cj, blk| {
            let (Some(bi), Some(&ai), Some(&fri)) =
                (node_box.get(ri).copied().flatten(), arms.get(ri), fixed.get(ri))
            else {
                return;
            };
            let (Some(bj), Some(&aj), Some(&frj)) =
                (node_box.get(cj).copied().flatten(), arms.get(cj), fixed.get(cj))
            else {
                return;
            };
            let (row0, col0) = (bi * MODES, bj * MODES);
            for mj in 0..MODES {
                let pull = mul3(blk, rigid_mode(aj, frj, mj));
                for mi in 0..MODES {
                    let v = dot3(rigid_mode(ai, fri, mi), pull);
                    if let Some(slot) = lower.get_mut((row0 + mi) * size + col0 + mj) {
                        *slot += v;
                    }
                    if cj > ri
                        && let Some(slot) = lower.get_mut((col0 + mj) * size + row0 + mi)
                    {
                        *slot += v;
                    }
                }
            }
        });
        cholesky_in_place(size, &mut lower);
        Some(Self { node_box, arms, size, lower })
    }

    pub(crate) fn add_correction(
        &self,
        fixed: &[[bool; 3]],
        r: &[[f64; 3]],
        z: &mut [[f64; 3]],
        buf: &mut [f64],
    ) {
        buf.fill(0.0);
        for ((&ri, &bid), (&arm, &fr)) in
            r.iter().zip(self.node_box.iter()).zip(self.arms.iter().zip(fixed.iter()))
        {
            let Some(bi) = bid else { continue };
            for (m, slot) in buf.iter_mut().skip(bi * MODES).take(MODES).enumerate() {
                *slot += dot3(rigid_mode(arm, fr, m), ri);
            }
        }
        for (row, own) in self.lower.chunks_exact(self.size).enumerate() {
            let (done, rest) = buf.split_at_mut(row);
            let known: f64 = own.iter().zip(done.iter()).map(|(x, y)| x * y).sum();
            let piv = own.get(row).copied().unwrap_or(0.0);
            if let Some(slot) = rest.first_mut() {
                *slot = if piv > 0.0 { (*slot - known) / piv } else { 0.0 };
            }
        }
        for (row, own) in self.lower.chunks_exact(self.size).enumerate().rev() {
            let (done, rest) = buf.split_at_mut(row);
            let piv = own.get(row).copied().unwrap_or(0.0);
            let Some(slot) = rest.first_mut() else { continue };
            *slot = if piv > 0.0 { *slot / piv } else { 0.0 };
            let val = *slot;
            for (to, by) in done.iter_mut().zip(own.iter()) {
                *to -= by * val;
            }
        }
        for ((zi, &bid), (&arm, &fr)) in
            z.iter_mut().zip(self.node_box.iter()).zip(self.arms.iter().zip(fixed.iter()))
        {
            let Some(bi) = bid else { continue };
            for (m, &by) in buf.iter().skip(bi * MODES).take(MODES).enumerate() {
                let md = rigid_mode(arm, fr, m);
                *zi = [zi[0] + md[0] * by, zi[1] + md[1] * by, zi[2] + md[2] * by];
            }
        }
    }
}
