mod sat;

use super::Leaf;
use crate::solid::vector::{Box3, V3};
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

pub(super) fn held_split(solids: &[&Leaf], cuts: &[&Leaf], p: V3) -> bool {
    if !solids.iter().any(|leaf| leaf.contains(p)) {
        return false;
    }
    !cuts.iter().any(|leaf| leaf.contains(p))
}

fn held_split_batch4(solids: &[&Leaf], cuts: &[&Leaf], pts: [V3; 4]) -> [bool; 4] {
    let mut hit = [false; 4];
    for leaf in solids {
        let mask = leaf.contains_batch4(pts);
        hit[0] |= mask[0];
        hit[1] |= mask[1];
        hit[2] |= mask[2];
        hit[3] |= mask[3];
        if hit[0] && hit[1] && hit[2] && hit[3] {
            break;
        }
    }
    if !(hit[0] || hit[1] || hit[2] || hit[3]) {
        return [false; 4];
    }
    for leaf in cuts {
        let mask = leaf.contains_batch4(pts);
        hit[0] &= !mask[0];
        hit[1] &= !mask[1];
        hit[2] &= !mask[2];
        hit[3] &= !mask[3];
        if !(hit[0] || hit[1] || hit[2] || hit[3]) {
            break;
        }
    }
    hit
}

fn deep_neighbors(solids: &[&Leaf], cuts: &[&Leaf], p: V3, depth: f64) -> bool {
    let xy = held_split_batch4(
        solids,
        cuts,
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
        && held_split(solids, cuts, V3::new(p.x, p.y, p.z + depth))
        && held_split(solids, cuts, V3::new(p.x, p.y, p.z - depth))
}

fn deep_in(solids: &[&Leaf], cuts: &[&Leaf], p: V3, depth: f64) -> bool {
    held_split(solids, cuts, p) && deep_neighbors(solids, cuts, p, depth)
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
    let (a_solids, a_cuts) = partition(&a.leaves, &common, margin);
    let (b_solids, b_cuts) = partition(&b.leaves, &common, margin);
    if a_solids.is_empty() || b_solids.is_empty() {
        return None;
    }
    let any_pair = a_solids
        .iter()
        .any(|sa| b_solids.iter().any(|sb| !leaves_disjoint(sa, sb, 0.0)));
    if !any_pair {
        return None;
    }
    let [nx, ny, nz] = [V3::X, V3::Y, V3::Z].map(|way| way * (depth * 1.6));
    let sides = [
        ((&a_solids, &a_cuts), (&b_solids, &b_cuts)),
        ((&b_solids, &b_cuts), (&a_solids, &a_cuts)),
    ];
    for ((one_s, one_c), (two_s, two_c)) in sides {
        for leaf in one_s
            .iter()
            .chain(one_c.iter())
            .filter(|leaf| leaf.bounds.meets(&common, 0.0))
        {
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
                            let hits = held_split_batch4(two_s, two_c, batch);
                            for (q, hit) in batch.into_iter().zip(hits) {
                                if hit
                                    && deep_neighbors(two_s, two_c, q, depth)
                                    && deep_in(one_s, one_c, q, depth)
                                {
                                    return Some(q);
                                }
                            }
                        }
                    }
                }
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
    let (a_solids, a_cuts) = partition(&a.leaves, &common, margin);
    let (b_solids, b_cuts) = partition(&b.leaves, &common, margin);
    if a_solids.is_empty() || b_solids.is_empty() {
        return false;
    }
    let any_pair = a_solids
        .iter()
        .any(|sa| b_solids.iter().any(|sb| !leaves_disjoint(sa, sb, gap)));
    if !any_pair {
        return false;
    }
    let sides = [
        ((&a_solids, &a_cuts), (&b_solids, &b_cuts)),
        ((&b_solids, &b_cuts), (&a_solids, &a_cuts)),
    ];
    sides.into_iter().any(|((one_s, one_c), (two_s, two_c))| {
        one_s
            .iter()
            .chain(one_c.iter())
            .filter(|leaf| leaf.bounds.meets(&common, gap))
            .any(|leaf| {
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
                            let m2_0 = held_split_batch4(two_s, two_c, c0);
                            let hit2 = m2_0[0] | m2_0[1] | m2_0[2] | m2_0[3] || {
                                let m2_1 = held_split_batch4(two_s, two_c, c1);
                                m2_1[0] | m2_1[1] | m2_1[2] | m2_1[3]
                            };
                            if !hit2 {
                                return false;
                            }
                            let m1_0 = held_split_batch4(one_s, one_c, c0);
                            m1_0[0] | m1_0[1] | m1_0[2] | m1_0[3] || {
                                let m1_1 = held_split_batch4(one_s, one_c, c1);
                                m1_1[0] | m1_1[1] | m1_1[2] | m1_1[3]
                            }
                        })
                    })
                })
            })
    })
}
