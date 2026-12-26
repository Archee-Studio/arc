mod bvh;
mod sat;

use super::Leaf;
use crate::vector::{Box3, V3};
use bvh::{LeafSet, LocalGroup, held_local, held_local_batch4};
pub use sat::leaves_disjoint;

const PROBES: i32 = 12;

pub(super) fn leaf_contains_batch4(leaf: &Leaf, pts: [V3; 4]) -> [bool; 4] {
    let b = &leaf.bounds;
    let lo_x = b.low.x - 1e-9;
    let hi_x = b.high.x + 1e-9;
    let lo_y = b.low.y - 1e-9;
    let hi_y = b.high.y + 1e-9;
    let lo_z = b.low.z - 1e-9;
    let hi_z = b.high.z + 1e-9;
    let in_box = [
        (pts[0].x >= lo_x)
            & (pts[0].x <= hi_x)
            & (pts[0].y >= lo_y)
            & (pts[0].y <= hi_y)
            & (pts[0].z >= lo_z)
            & (pts[0].z <= hi_z),
        (pts[1].x >= lo_x)
            & (pts[1].x <= hi_x)
            & (pts[1].y >= lo_y)
            & (pts[1].y <= hi_y)
            & (pts[1].z >= lo_z)
            & (pts[1].z <= hi_z),
        (pts[2].x >= lo_x)
            & (pts[2].x <= hi_x)
            & (pts[2].y >= lo_y)
            & (pts[2].y <= hi_y)
            & (pts[2].z >= lo_z)
            & (pts[2].z <= hi_z),
        (pts[3].x >= lo_x)
            & (pts[3].x <= hi_x)
            & (pts[3].y >= lo_y)
            & (pts[3].y <= hi_y)
            & (pts[3].z >= lo_z)
            & (pts[3].z <= hi_z),
    ];
    if !(in_box[0] | in_box[1] | in_box[2] | in_box[3]) {
        return [false; 4];
    }
    let back = &leaf.back;
    let lx = [
        back.x.x.mul_add(
            pts[0].x,
            back.y
                .x
                .mul_add(pts[0].y, back.z.x.mul_add(pts[0].z, back.at.x)),
        ),
        back.x.x.mul_add(
            pts[1].x,
            back.y
                .x
                .mul_add(pts[1].y, back.z.x.mul_add(pts[1].z, back.at.x)),
        ),
        back.x.x.mul_add(
            pts[2].x,
            back.y
                .x
                .mul_add(pts[2].y, back.z.x.mul_add(pts[2].z, back.at.x)),
        ),
        back.x.x.mul_add(
            pts[3].x,
            back.y
                .x
                .mul_add(pts[3].y, back.z.x.mul_add(pts[3].z, back.at.x)),
        ),
    ];
    let ly = [
        back.x.y.mul_add(
            pts[0].x,
            back.y
                .y
                .mul_add(pts[0].y, back.z.y.mul_add(pts[0].z, back.at.y)),
        ),
        back.x.y.mul_add(
            pts[1].x,
            back.y
                .y
                .mul_add(pts[1].y, back.z.y.mul_add(pts[1].z, back.at.y)),
        ),
        back.x.y.mul_add(
            pts[2].x,
            back.y
                .y
                .mul_add(pts[2].y, back.z.y.mul_add(pts[2].z, back.at.y)),
        ),
        back.x.y.mul_add(
            pts[3].x,
            back.y
                .y
                .mul_add(pts[3].y, back.z.y.mul_add(pts[3].z, back.at.y)),
        ),
    ];
    let lz = [
        back.x.z.mul_add(
            pts[0].x,
            back.y
                .z
                .mul_add(pts[0].y, back.z.z.mul_add(pts[0].z, back.at.z)),
        ),
        back.x.z.mul_add(
            pts[1].x,
            back.y
                .z
                .mul_add(pts[1].y, back.z.z.mul_add(pts[1].z, back.at.z)),
        ),
        back.x.z.mul_add(
            pts[2].x,
            back.y
                .z
                .mul_add(pts[2].y, back.z.z.mul_add(pts[2].z, back.at.z)),
        ),
        back.x.z.mul_add(
            pts[3].x,
            back.y
                .z
                .mul_add(pts[3].y, back.z.z.mul_add(pts[3].z, back.at.z)),
        ),
    ];
    let raw = leaf.hull.contains_batch4(lx, ly, lz);
    let mut out = [
        in_box[0] && raw[0],
        in_box[1] && raw[1],
        in_box[2] && raw[2],
        in_box[3] && raw[3],
    ];
    if !leaf.trims.is_empty() && (out[0] || out[1] || out[2] || out[3]) {
        for (((slot, x), y), z) in out.iter_mut().zip(lx).zip(ly).zip(lz) {
            if *slot {
                let local = V3::new(x, y, z);
                if leaf.trims.iter().any(|trim| trim.contains(local)) {
                    *slot = false;
                }
            }
        }
    }
    out
}

fn deep_neighbors_local(group: &LocalGroup<'_>, p: V3, depth: f64) -> bool {
    let xy = held_local_batch4(
        group,
        [
            V3::new(p.x + depth, p.y, p.z),
            V3::new(p.x - depth, p.y, p.z),
            V3::new(p.x, p.y + depth, p.z),
            V3::new(p.x, p.y - depth, p.z),
        ],
    );
    xy[0]
        && xy[1]
        && xy[2]
        && xy[3]
        && held_local(group, V3::new(p.x, p.y, p.z + depth))
        && held_local(group, V3::new(p.x, p.y, p.z - depth))
}

fn deep_in_local(group: &LocalGroup<'_>, p: V3, depth: f64) -> bool {
    held_local(group, p) && deep_neighbors_local(group, p, depth)
}

fn probe_leaf_overlap(
    leaf: &Leaf,
    common: &Box3,
    one: &LocalGroup<'_>,
    two: &LocalGroup<'_>,
    depth: f64,
) -> Option<V3> {
    let [nx, ny, nz] = [V3::X, V3::Y, V3::Z].map(|way| way * (depth * 1.6));
    for ruling in leaf.shape.rulings() {
        for i in 0..PROBES {
            let curve = ruling(middle(i));
            for j in 0..PROBES {
                let p = leaf.pose.apply(curve.at(middle(j)));
                if !common.holds(p, 0.0) {
                    continue;
                }
                for x in [-1.0, 1.0] {
                    let base = p + nx * x;
                    let batch = [
                        base - ny - nz,
                        base - ny + nz,
                        base + ny - nz,
                        base + ny + nz,
                    ];
                    let hits = held_local_batch4(two, batch);
                    for (q, hit) in batch.into_iter().zip(hits) {
                        if hit
                            && deep_neighbors_local(two, q, depth)
                            && deep_in_local(one, q, depth)
                        {
                            return Some(q);
                        }
                    }
                }
            }
        }
    }
    None
}

fn probe_leaf_touch(
    leaf: &Leaf,
    common: &Box3,
    one: &LocalGroup<'_>,
    two: &LocalGroup<'_>,
    gap: f64,
) -> bool {
    leaf.shape.rulings().iter().any(|ruling| {
        (0..PROBES).any(|i| {
            let curve = ruling(middle(i));
            (0..PROBES).any(|j| {
                let p = leaf.pose.apply(curve.at(middle(j)));
                if !common.holds(p, gap) {
                    return false;
                }
                let c0 = [
                    p + V3::new(-gap, -gap, -gap),
                    p + V3::new(-gap, -gap, gap),
                    p + V3::new(-gap, gap, -gap),
                    p + V3::new(-gap, gap, gap),
                ];
                let c1 = [
                    p + V3::new(gap, -gap, -gap),
                    p + V3::new(gap, -gap, gap),
                    p + V3::new(gap, gap, -gap),
                    p + V3::new(gap, gap, gap),
                ];
                let m2_0 = held_local_batch4(two, c0);
                let hit2 = m2_0[0] | m2_0[1] | m2_0[2] | m2_0[3] || {
                    let m2_1 = held_local_batch4(two, c1);
                    m2_1[0] | m2_1[1] | m2_1[2] | m2_1[3]
                };
                if !hit2 {
                    return false;
                }
                let m1_0 = held_local_batch4(one, c0);
                m1_0[0] | m1_0[1] | m1_0[2] | m1_0[3] || {
                    let m1_1 = held_local_batch4(one, c1);
                    m1_1[0] | m1_1[1] | m1_1[2] | m1_1[3]
                }
            })
        })
    })
}

fn middle(index: i32) -> f64 {
    (f64::from(index) + 0.5) / f64::from(PROBES)
}

fn partition<'a>(leaves: &'a [Leaf], common: &Box3, margin: f64) -> (Vec<&'a Leaf>, Vec<&'a Leaf>) {
    let mut solids = Vec::new();
    let mut cuts = Vec::new();
    for leaf in leaves {
        if leaf.bounds.meets(common, margin) {
            if leaf.cut {
                cuts.push(leaf);
            } else {
                solids.push(leaf);
            }
        }
    }
    (solids, cuts)
}

#[must_use]
pub fn overlap(a: &super::Body, b: &super::Body, allowed: f64) -> Option<V3> {
    let (ours, theirs) = (a.bounds()?, b.bounds()?);
    if !ours.meets(&theirs, -allowed) {
        return None;
    }
    let common = ours.overlap(&theirs, 0.0)?;
    let depth = allowed * 0.5;
    let margin = depth * 1.6 * 3.0_f64.sqrt() + depth;
    let exp = depth * 2.6 + 1e-6;
    let (a_solids, a_cuts) = partition(&a.leaves, &common, margin);
    let (b_solids, b_cuts) = partition(&b.leaves, &common, margin);
    if a_solids.is_empty() || b_solids.is_empty() {
        return None;
    }
    let a_s_set = LeafSet::new(a_solids.clone());
    let a_c_set = LeafSet::new(a_cuts.clone());
    let b_s_set = LeafSet::new(b_solids.clone());
    let b_c_set = LeafSet::new(b_cuts.clone());
    let any_pair = a_solids
        .iter()
        .any(|sa| b_s_set.any_match(&sa.bounds, 0.0, |sb| !leaves_disjoint(sa, sb, 0.0)));
    if !any_pair {
        return None;
    }
    let mut one = LocalGroup::new();
    let mut two = LocalGroup::new();
    let sides = [
        (
            (&a_solids, &a_cuts, &a_s_set, &a_c_set),
            (&b_s_set, &b_c_set),
        ),
        (
            (&b_solids, &b_cuts, &b_s_set, &b_c_set),
            (&a_s_set, &a_c_set),
        ),
    ];
    for ((one_ord_s, one_ord_c, one_s, one_c), (two_s, two_c)) in sides {
        for leaf in one_ord_s
            .iter()
            .chain(one_ord_c.iter())
            .filter(|leaf| leaf.bounds.meets(&common, 0.0))
        {
            let Some(leaf_box) = leaf.bounds.overlap(&common, 0.0) else {
                continue;
            };
            two_s.collect_into(&leaf_box, exp, &mut two.sb, &mut two.sl);
            if two.sl.is_empty() {
                continue;
            }
            one_s.collect_into(&leaf_box, exp, &mut one.sb, &mut one.sl);
            if one.sl.is_empty() {
                continue;
            }
            two_c.collect_into(&leaf_box, exp, &mut two.cb, &mut two.cl);
            one_c.collect_into(&leaf_box, exp, &mut one.cb, &mut one.cl);
            if let Some(hit) = probe_leaf_overlap(leaf, &common, &one, &two, depth) {
                return Some(hit);
            }
        }
    }
    None
}

#[must_use]
pub fn touch(a: &super::Body, b: &super::Body, gap: f64) -> bool {
    let (Some(ours), Some(theirs)) = (a.bounds(), b.bounds()) else {
        return false;
    };
    let Some(common) = ours.overlap(&theirs, gap) else {
        return false;
    };
    let margin = gap * 2.0;
    let exp = gap + 1e-6;
    let (a_solids, a_cuts) = partition(&a.leaves, &common, margin);
    let (b_solids, b_cuts) = partition(&b.leaves, &common, margin);
    if a_solids.is_empty() || b_solids.is_empty() {
        return false;
    }
    let a_s_set = LeafSet::new(a_solids.clone());
    let a_c_set = LeafSet::new(a_cuts.clone());
    let b_s_set = LeafSet::new(b_solids.clone());
    let b_c_set = LeafSet::new(b_cuts.clone());
    let any_pair = a_solids
        .iter()
        .any(|sa| b_s_set.any_match(&sa.bounds, gap, |sb| !leaves_disjoint(sa, sb, gap)));
    if !any_pair {
        return false;
    }
    let mut one = LocalGroup::new();
    let mut two = LocalGroup::new();
    let sides = [
        (
            (&a_solids, &a_cuts, &a_s_set, &a_c_set),
            (&b_s_set, &b_c_set),
        ),
        (
            (&b_solids, &b_cuts, &b_s_set, &b_c_set),
            (&a_s_set, &a_c_set),
        ),
    ];
    for ((one_ord_s, one_ord_c, one_s, one_c), (two_s, two_c)) in sides {
        for leaf in one_ord_s
            .iter()
            .chain(one_ord_c.iter())
            .filter(|leaf| leaf.bounds.meets(&common, gap))
        {
            let Some(leaf_box) = leaf.bounds.overlap(&common, gap) else {
                continue;
            };
            two_s.collect_into(&leaf_box, exp, &mut two.sb, &mut two.sl);
            if two.sl.is_empty() {
                continue;
            }
            one_s.collect_into(&leaf_box, exp, &mut one.sb, &mut one.sl);
            if one.sl.is_empty() {
                continue;
            }
            two_c.collect_into(&leaf_box, exp, &mut two.cb, &mut two.cl);
            one_c.collect_into(&leaf_box, exp, &mut one.cb, &mut one.cl);
            if probe_leaf_touch(leaf, &common, &one, &two, gap) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "probe.test.rs"]
mod tests;
