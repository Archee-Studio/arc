use super::chain::{Chain, RomCollision};
use super::so3::{Se3, add3, dot3, scale3, sub3};
use super::solve::{fk_world_into, specs_of};

const MAX_ROM_SAMPLES: usize = 16_384;
const SAT_EPS: f64 = 1e-12;
const CROSS_EPS_SQ: f64 = 1e-30;

#[derive(Clone, Copy)]
struct BoundMeta {
    bound_idx: usize,
    link: usize,
    parent: Option<usize>,
    local_center: [f64; 3],
    half: [f64; 3],
}

#[derive(Clone, Copy)]
struct BoundObb {
    bound_idx: usize,
    link: usize,
    parent: Option<usize>,
    center: [f64; 3],
    axes: [[f64; 3]; 3],
    half: [f64; 3],
    aabb_min: [f64; 3],
    aabb_max: [f64; 3],
}

fn cross_sep(diff: f64, len_sq: f64) -> bool {
    diff > 0.0 && len_sq > CROSS_EPS_SQ && diff * diff > (SAT_EPS * SAT_EPS) * len_sq
}

fn face_axes_overlap(
    r: &[[f64; 3]; 3],
    ar: &[[f64; 3]; 3],
    t: [f64; 3],
    ha: [f64; 3],
    hb: [f64; 3],
) -> bool {
    let [r0, r1, r2] = *r;
    let [ar0, ar1, ar2] = *ar;
    if t[0].abs() > ha[0] + hb[0] * ar0[0] + hb[1] * ar0[1] + hb[2] * ar0[2] + SAT_EPS {
        return false;
    }
    if t[1].abs() > ha[1] + hb[0] * ar1[0] + hb[1] * ar1[1] + hb[2] * ar1[2] + SAT_EPS {
        return false;
    }
    if t[2].abs() > ha[2] + hb[0] * ar2[0] + hb[1] * ar2[1] + hb[2] * ar2[2] + SAT_EPS {
        return false;
    }
    if t[0].mul_add(r0[0], t[1].mul_add(r1[0], t[2] * r2[0])).abs()
        > ha[0] * ar0[0] + ha[1] * ar1[0] + ha[2] * ar2[0] + hb[0] + SAT_EPS
    {
        return false;
    }
    if t[0].mul_add(r0[1], t[1].mul_add(r1[1], t[2] * r2[1])).abs()
        > ha[0] * ar0[1] + ha[1] * ar1[1] + ha[2] * ar2[1] + hb[1] + SAT_EPS
    {
        return false;
    }
    t[0].mul_add(r0[2], t[1].mul_add(r1[2], t[2] * r2[2])).abs()
        <= ha[0] * ar0[2] + ha[1] * ar1[2] + ha[2] * ar2[2] + hb[2] + SAT_EPS
}

fn cross_triplet(
    r_col: [f64; 3],
    ar_col: [f64; 3],
    ar_other1: [f64; 3],
    ar_other2: [f64; 3],
    t: [f64; 3],
    ha: [f64; 3],
    hb_pair: [f64; 2],
) -> bool {
    let d0 = t[2].mul_add(r_col[1], -(t[1] * r_col[2])).abs()
        - (ha[1] * ar_col[2]
            + ha[2] * ar_col[1]
            + hb_pair[0] * ar_other2[0]
            + hb_pair[1] * ar_other1[0]);
    if cross_sep(d0, r_col[1].mul_add(r_col[1], r_col[2] * r_col[2])) {
        return false;
    }
    let d1 = t[0].mul_add(r_col[2], -(t[2] * r_col[0])).abs()
        - (ha[0] * ar_col[2]
            + ha[2] * ar_col[0]
            + hb_pair[0] * ar_other2[1]
            + hb_pair[1] * ar_other1[1]);
    if cross_sep(d1, r_col[0].mul_add(r_col[0], r_col[2] * r_col[2])) {
        return false;
    }
    let d2 = t[1].mul_add(r_col[0], -(t[0] * r_col[1])).abs()
        - (ha[0] * ar_col[1]
            + ha[1] * ar_col[0]
            + hb_pair[0] * ar_other2[2]
            + hb_pair[1] * ar_other1[2]);
    !cross_sep(d2, r_col[0].mul_add(r_col[0], r_col[1] * r_col[1]))
}

fn cross_axes_overlap(
    r: &[[f64; 3]; 3],
    ar: &[[f64; 3]; 3],
    t: [f64; 3],
    ha: [f64; 3],
    hb: [f64; 3],
) -> bool {
    let c0 = [ar[0][0], ar[1][0], ar[2][0]];
    let c1 = [ar[0][1], ar[1][1], ar[2][1]];
    let c2 = [ar[0][2], ar[1][2], ar[2][2]];
    cross_triplet(
        [r[0][0], r[1][0], r[2][0]],
        c0,
        c1,
        c2,
        t,
        ha,
        [hb[1], hb[2]],
    ) && cross_triplet(
        [r[0][1], r[1][1], r[2][1]],
        c1,
        c2,
        c0,
        t,
        ha,
        [hb[2], hb[0]],
    ) && cross_triplet(
        [r[0][2], r[1][2], r[2][2]],
        c2,
        c0,
        c1,
        t,
        ha,
        [hb[0], hb[1]],
    )
}

impl BoundObb {
    fn from_meta(meta: &BoundMeta, pose: &Se3) -> Self {
        let center = pose.transform_point(meta.local_center);
        let [a0, a1, a2] = [pose.rot.col(0), pose.rot.col(1), pose.rot.col(2)];
        let h = meta.half;
        let ext = [
            a0[0].abs() * h[0] + a1[0].abs() * h[1] + a2[0].abs() * h[2],
            a0[1].abs() * h[0] + a1[1].abs() * h[1] + a2[1].abs() * h[2],
            a0[2].abs() * h[0] + a1[2].abs() * h[1] + a2[2].abs() * h[2],
        ];
        Self {
            bound_idx: meta.bound_idx,
            link: meta.link,
            parent: meta.parent,
            center,
            axes: [a0, a1, a2],
            half: h,
            aabb_min: [center[0] - ext[0], center[1] - ext[1], center[2] - ext[2]],
            aabb_max: [center[0] + ext[0], center[1] + ext[1], center[2] + ext[2]],
        }
    }

    fn intersects(&self, other: &Self) -> Option<[f64; 3]> {
        let r = [
            [
                dot3(self.axes[0], other.axes[0]),
                dot3(self.axes[0], other.axes[1]),
                dot3(self.axes[0], other.axes[2]),
            ],
            [
                dot3(self.axes[1], other.axes[0]),
                dot3(self.axes[1], other.axes[1]),
                dot3(self.axes[1], other.axes[2]),
            ],
            [
                dot3(self.axes[2], other.axes[0]),
                dot3(self.axes[2], other.axes[1]),
                dot3(self.axes[2], other.axes[2]),
            ],
        ];
        let ar = [
            [r[0][0].abs(), r[0][1].abs(), r[0][2].abs()],
            [r[1][0].abs(), r[1][1].abs(), r[1][2].abs()],
            [r[2][0].abs(), r[2][1].abs(), r[2][2].abs()],
        ];
        let d = sub3(other.center, self.center);
        let t = [
            dot3(d, self.axes[0]),
            dot3(d, self.axes[1]),
            dot3(d, self.axes[2]),
        ];
        if !face_axes_overlap(&r, &ar, t, self.half, other.half) {
            return None;
        }
        if !cross_axes_overlap(&r, &ar, t, self.half, other.half) {
            return None;
        }
        Some(scale3(add3(self.center, other.center), 0.5))
    }
}

fn choose_sweep_axis(obbs: &[BoundObb]) -> usize {
    let inv = 1.0 / u32::try_from(obbs.len().max(1)).map_or(1.0, f64::from);
    let mut mean = [0.0; 3];
    for obb in obbs {
        mean[0] += obb.center[0];
        mean[1] += obb.center[1];
        mean[2] += obb.center[2];
    }
    mean = scale3(mean, inv);
    let mut var = [0.0; 3];
    for obb in obbs {
        let d = sub3(obb.center, mean);
        var[0] = d[0].mul_add(d[0], var[0]);
        var[1] = d[1].mul_add(d[1], var[1]);
        var[2] = d[2].mul_add(d[2], var[2]);
    }
    if var[1] > var[0] && var[1] >= var[2] {
        1
    } else if var[2] > var[0] && var[2] > var[1] {
        2
    } else {
        0
    }
}

fn sample_values(lower: f64, upper: f64, count: usize) -> Vec<f64> {
    if count <= 1 || (upper - lower).abs() < 1e-15 {
        return vec![0.5 * (lower + upper)];
    }
    let denom = u32::try_from(count - 1).map_or(1.0, f64::from);
    (0..count)
        .map(|i| {
            let t = u32::try_from(i).map_or(0.0, f64::from) / denom;
            (upper - lower).mul_add(t, lower)
        })
        .collect()
}

fn effective_samples(dof: usize, requested: usize) -> usize {
    let mut s = requested.max(1);
    while s > 1 {
        let total = s.checked_pow(u32::try_from(dof).unwrap_or(u32::MAX));
        if total.is_some_and(|t| t <= MAX_ROM_SAMPLES) {
            return s;
        }
        s -= 1;
    }
    1
}

type HitRecord = (usize, usize, usize, usize, [f64; 3]);

fn axis_bounds(obb: &BoundObb, axis: usize) -> (f64, f64) {
    let lo = obb.aabb_min.get(axis).copied().unwrap_or(f64::NEG_INFINITY);
    let hi = obb.aabb_max.get(axis).copied().unwrap_or(f64::INFINITY);
    (lo, hi)
}

fn pair_overlaps_ortho(a: &BoundObb, b: &BoundObb, o1: usize, o2: usize) -> bool {
    let (a_min1, a_max1) = axis_bounds(a, o1);
    let (b_min1, b_max1) = axis_bounds(b, o1);
    if b_max1 + SAT_EPS < a_min1 || a_max1 + SAT_EPS < b_min1 {
        return false;
    }
    let (a_min2, a_max2) = axis_bounds(a, o2);
    let (b_min2, b_max2) = axis_bounds(b, o2);
    !(b_max2 + SAT_EPS < a_min2 || a_max2 + SAT_EPS < b_min2)
}

fn sweep_step_collisions(
    obbs: &[BoundObb],
    sap_order: &mut [usize],
    step_hits: &mut Vec<HitRecord>,
) {
    step_hits.clear();
    if obbs.len() < 2 {
        return;
    }
    let axis = choose_sweep_axis(obbs);
    let (o1, o2) = ((axis + 1) % 3, (axis + 2) % 3);
    sap_order.sort_unstable_by(|&a, &b| {
        let va = obbs.get(a).map_or(0.0, |o| axis_bounds(o, axis).0);
        let vb = obbs.get(b).map_or(0.0, |o| axis_bounds(o, axis).0);
        va.total_cmp(&vb)
    });
    for (pos_a, &idx_a) in sap_order.iter().enumerate() {
        let Some(oa) = obbs.get(idx_a) else {
            continue;
        };
        let a_max = axis_bounds(oa, axis).1;
        for &idx_b in sap_order.iter().skip(pos_a + 1) {
            let Some(ob) = obbs.get(idx_b) else {
                continue;
            };
            let b_min = axis_bounds(ob, axis).0;
            if b_min.is_finite() && a_max.is_finite() && b_min > a_max + SAT_EPS {
                break;
            }
            if !pair_overlaps_ortho(oa, ob, o1, o2)
                || oa.link == ob.link
                || oa.parent == Some(ob.link)
                || ob.parent == Some(oa.link)
            {
                continue;
            }
            let (first, second) = if oa.bound_idx < ob.bound_idx {
                (oa, ob)
            } else {
                (ob, oa)
            };
            if let Some(point) = first.intersects(second) {
                step_hits.push((
                    first.bound_idx,
                    second.bound_idx,
                    first.link,
                    second.link,
                    point,
                ));
            }
        }
    }
    step_hits.sort_unstable_by_key(|h| (h.0, h.1));
}

pub(super) fn sweep_rom_collisions(
    chain: &Chain,
    bounds: &[(usize, [f64; 3], [f64; 3])],
    samples_per_joint: usize,
) -> Vec<RomCollision> {
    let Ok(order) = chain.validate() else {
        return Vec::new();
    };
    let jmap = chain.joint_index_map();
    let specs = specs_of(chain);
    let dof = chain.dof();
    let per_joint = effective_samples(dof, samples_per_joint);
    let grids: Vec<Vec<f64>> = chain
        .links
        .iter()
        .filter_map(|link| {
            let (lo, hi) = link.joint.limits()?;
            Some(sample_values(lo, hi, per_joint))
        })
        .collect();
    let active_bounds: Vec<BoundMeta> = bounds
        .iter()
        .enumerate()
        .filter_map(|(bound_idx, &(link, min, max))| {
            let entry = chain.links.get(link)?;
            Some(BoundMeta {
                bound_idx,
                link,
                parent: entry.parent,
                local_center: scale3(add3(min, max), 0.5),
                half: [
                    (max[0] - min[0]).abs() * 0.5,
                    (max[1] - min[1]).abs() * 0.5,
                    (max[2] - min[2]).abs() * 0.5,
                ],
            })
        })
        .collect();
    let total = grids
        .iter()
        .fold(1_usize, |acc, g| acc.saturating_mul(g.len()));
    let mut q = vec![0.0; dof];
    let mut world = vec![Se3::identity(); chain.links.len()];
    let mut obbs = Vec::with_capacity(active_bounds.len());
    let mut sap_order: Vec<usize> = (0..active_bounds.len()).collect();
    let mut step_hits = Vec::new();
    let mut hits = Vec::new();
    for step in 0..total.min(MAX_ROM_SAMPLES) {
        let mut rem = step;
        for (slot, grid) in q.iter_mut().zip(&grids) {
            let base = grid.len().max(1);
            let idx = rem % base;
            rem /= base;
            *slot = grid.get(idx).copied().unwrap_or(0.0);
        }
        if fk_world_into(chain, &order, &jmap, &specs, &q, &mut world).is_err() {
            continue;
        }
        obbs.clear();
        for meta in &active_bounds {
            if let Some(pose) = world.get(meta.link) {
                obbs.push(BoundObb::from_meta(meta, pose));
            }
        }
        sweep_step_collisions(&obbs, &mut sap_order, &mut step_hits);
        for &(_, _, link_a, link_b, point) in &step_hits {
            hits.push(RomCollision {
                link_a,
                link_b,
                q: q.clone(),
                point,
            });
        }
    }
    hits
}
