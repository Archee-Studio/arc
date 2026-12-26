use super::super::Leaf;
use crate::shape::Analytic;
use crate::vector::V3;

const SAT_EPS: f64 = 1e-6;

fn seg_dist_sq(p0: V3, p1: V3, q0: V3, q1: V3) -> f64 {
    let d1 = p1 - p0;
    let d2 = q1 - q0;
    let r = p0 - q0;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (sc, tc) = if a <= 1e-18 && e <= 1e-18 {
        (0.0, 0.0)
    } else if a <= 1e-18 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-18 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a.mul_add(e, -(b * b));
            let mut s = if denom > 1e-18 {
                b.mul_add(f, -(c * e)) / denom
            } else {
                0.0
            }
            .clamp(0.0, 1.0);
            let mut t = b.mul_add(s, f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    let diff = (p0 + d1 * sc) - (q0 + d2 * tc);
    diff.dot(diff)
}

fn obb_disjoint(a: &Leaf, b: &Leaf, gap: f64) -> bool {
    let lb_a = a.hull.bounds;
    let lb_b = b.hull.bounds;
    let ca = a.pose.apply(lb_a.middle());
    let cb = b.pose.apply(lb_b.middle());
    let ha = (lb_a.high - lb_a.low) * 0.5;
    let hb = (lb_b.high - lb_b.low) * 0.5;
    let ax = [a.pose.x, a.pose.y, a.pose.z];
    let bx = [b.pose.x, b.pose.y, b.pose.z];
    let t = cb - ca;
    let pad = gap + SAT_EPS;
    let r00 = ax[0].dot(bx[0]).abs();
    let r01 = ax[0].dot(bx[1]).abs();
    let r02 = ax[0].dot(bx[2]).abs();
    if t.dot(ax[0]).abs() > ha.x + r00.mul_add(hb.x, r01.mul_add(hb.y, r02 * hb.z)) + pad {
        return true;
    }
    let r10 = ax[1].dot(bx[0]).abs();
    let r11 = ax[1].dot(bx[1]).abs();
    let r12 = ax[1].dot(bx[2]).abs();
    if t.dot(ax[1]).abs() > ha.y + r10.mul_add(hb.x, r11.mul_add(hb.y, r12 * hb.z)) + pad {
        return true;
    }
    let r20 = ax[2].dot(bx[0]).abs();
    let r21 = ax[2].dot(bx[1]).abs();
    let r22 = ax[2].dot(bx[2]).abs();
    if t.dot(ax[2]).abs() > ha.z + r20.mul_add(hb.x, r21.mul_add(hb.y, r22 * hb.z)) + pad {
        return true;
    }
    if t.dot(bx[0]).abs() > hb.x + r00.mul_add(ha.x, r10.mul_add(ha.y, r20 * ha.z)) + pad {
        return true;
    }
    if t.dot(bx[1]).abs() > hb.y + r01.mul_add(ha.x, r11.mul_add(ha.y, r21 * ha.z)) + pad {
        return true;
    }
    if t.dot(bx[2]).abs() > hb.z + r02.mul_add(ha.x, r12.mul_add(ha.y, r22 * ha.z)) + pad {
        return true;
    }
    let pad_sq = pad * pad;
    for u in ax {
        for v in bx {
            let axis = u.cross(v);
            let len_sq = axis.dot(axis);
            if len_sq < 1e-18 {
                continue;
            }
            let ra = ax[0].dot(axis).abs().mul_add(
                ha.x,
                ax[1]
                    .dot(axis)
                    .abs()
                    .mul_add(ha.y, ax[2].dot(axis).abs() * ha.z),
            );
            let rb = bx[0].dot(axis).abs().mul_add(
                hb.x,
                bx[1]
                    .dot(axis)
                    .abs()
                    .mul_add(hb.y, bx[2].dot(axis).abs() * hb.z),
            );
            let lhs = t.dot(axis).abs();
            let base = ra + rb;
            if lhs > base {
                let diff = lhs - base;
                if diff * diff > pad_sq * len_sq {
                    return true;
                }
            }
        }
    }
    false
}

fn cyl_params(leaf: &Leaf) -> Option<(V3, V3, f64, f64)> {
    match leaf.hull.analytic? {
        Analytic::Cylinder { length, cy, cz, r2 } => Some((
            leaf.pose.apply(V3::new(0.0, cy, cz)),
            leaf.pose.apply(V3::new(length, cy, cz)),
            0.0,
            r2.sqrt(),
        )),
        Analytic::TurnTube {
            x0,
            x1,
            r0_sq,
            r1_sq,
        } => Some((
            leaf.pose.apply(V3::new(x0, 0.0, 0.0)),
            leaf.pose.apply(V3::new(x1, 0.0, 0.0)),
            r0_sq.sqrt(),
            r1_sq.sqrt(),
        )),
        Analytic::Box { .. } => None,
    }
}

#[must_use]
pub fn leaves_disjoint(a: &Leaf, b: &Leaf, gap: f64) -> bool {
    if !a.bounds.meets(&b.bounds, gap) {
        return true;
    }
    if obb_disjoint(a, b, gap) {
        return true;
    }
    if let (Some((a0, a1, ra_in, ra_out)), Some((b0, b1, rb_in, rb_out))) =
        (cyl_params(a), cyl_params(b))
    {
        let lim = (ra_out + rb_out + gap + SAT_EPS).max(0.0);
        if seg_dist_sq(a0, a1, b0, b1) > lim * lim {
            return true;
        }
        let ua = a.pose.x;
        let ub = b.pose.x;
        if ua.cross(ub).size() < 1e-6 {
            let delta = b0 - a0;
            let axial = delta.dot(ua);
            let radial = (delta - ua * axial).size();
            if ra_in > 0.0 && radial + rb_out + SAT_EPS < ra_in - gap {
                return true;
            }
            if rb_in > 0.0 && radial + ra_out + SAT_EPS < rb_in - gap {
                return true;
            }
        }
    }
    false
}
