use arc_solid::{Box3, Leaf, Pose, Shape, V3};

use super::{FRACS, SEAM_EPS, SPAN_EPS, TOUCH_GAP};

const TURNS: u32 = 13;
const ALONG: [f64; 3] = [0.02, 0.5, 0.98];
const INWARD: f64 = 0.01;
const MAX_RAYS: usize = 1200;

fn subtract_spans(cur: &mut Vec<(f64, f64)>, cuts: &[(f64, f64)], scratch: &mut Vec<(f64, f64)>) {
    for &(c0, c1) in cuts {
        if c1 - c0 <= SPAN_EPS {
            continue;
        }
        scratch.clear();
        for &(b0, b1) in cur.iter() {
            if c1 <= b0 || c0 >= b1 {
                scratch.push((b0, b1));
            } else {
                if c0 - b0 > SPAN_EPS {
                    scratch.push((b0, c0));
                }
                if b1 - c1 > SPAN_EPS {
                    scratch.push((c1, b1));
                }
            }
        }
        std::mem::swap(cur, scratch);
        if cur.is_empty() {
            return;
        }
    }
}

fn leaf_spans(
    leaf: &Leaf,
    inv: &Pose,
    from: V3,
    way: V3,
    scratch: &mut Vec<(f64, f64)>,
) -> Vec<(f64, f64)> {
    let mut cur = leaf.shape.spans(inv.apply(from), inv.turn(way));
    cur.retain(|&(s0, s1)| s1 - s0 > SPAN_EPS);
    if cur.is_empty() {
        return cur;
    }
    for shell in leaf.shells() {
        let sinv = shell.pose.inverse();
        let cut = shell.shape.spans(sinv.apply(from), sinv.turn(way));
        if !cut.is_empty() {
            subtract_spans(&mut cur, &cut, scratch);
            if cur.is_empty() {
                return cur;
            }
        }
    }
    cur
}

fn spans_touch(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.iter().any(|&(a0, a1)| {
        b.iter()
            .any(|&(b0, b1)| a0 <= b1 + SEAM_EPS && b0 <= a1 + SEAM_EPS)
    })
}

fn ray_origin_and_dir(axis: usize, u: f64, v: f64, start: f64) -> (V3, V3) {
    match axis {
        0 => (V3::new(start, u, v), V3::X),
        1 => (V3::new(u, start, v), V3::Y),
        _ => (V3::new(u, v, start), V3::Z),
    }
}

struct Seam<'a> {
    a: &'a Leaf,
    b: &'a Leaf,
    inv_a: Pose,
    inv_b: Pose,
    cuts: Vec<(&'a Leaf, Pose)>,
}

impl Seam<'_> {
    fn joined(&self, from: V3, way: V3, scratch: &mut Vec<(f64, f64)>) -> bool {
        let mut sa = leaf_spans(self.a, &self.inv_a, from, way, scratch);
        if sa.is_empty() {
            return false;
        }
        let mut sb = leaf_spans(self.b, &self.inv_b, from, way, scratch);
        if !spans_touch(&sa, &sb) {
            return false;
        }
        for (cut, inv) in &self.cuts {
            let gone = leaf_spans(cut, inv, from, way, scratch);
            subtract_spans(&mut sa, &gone, scratch);
            subtract_spans(&mut sb, &gone, scratch);
            if sa.is_empty() || sb.is_empty() {
                return false;
            }
        }
        spans_touch(&sa, &sb)
    }
}

fn face_rays(leaf: &Leaf) -> Vec<(V3, V3)> {
    let mut out = Vec::new();
    match &leaf.shape {
        Shape::Turn { outline, sweep } => {
            for turn in 0..TURNS {
                let angle = sweep * (f64::from(turn) + 0.5) / f64::from(TURNS);
                let (sin, cos) = angle.sin_cos();
                for edge in outline.edges() {
                    for s in ALONG {
                        let ((x, r), (nx, nr)) = (edge.at(s), edge.normal(s));
                        out.push((
                            V3::new(x, r * cos, r * sin),
                            V3::new(nx, nr * cos, nr * sin),
                        ));
                    }
                }
            }
        }
        Shape::Extrude { outline, length } => {
            for edge in outline.edges() {
                for s in ALONG {
                    let ((y, z), (ny, nz)) = (edge.at(s), edge.normal(s));
                    for t in ALONG {
                        out.push((V3::new(length * t, y, z), V3::new(0.0, ny, nz)));
                    }
                    for side in [-INWARD, INWARD] {
                        let (y, z) = (ny.mul_add(side, y), nz.mul_add(side, z));
                        if outline.contains(y, z) {
                            out.push((V3::new(0.0, y, z), V3::X));
                        }
                    }
                }
            }
        }
    }
    let step = out.len().div_ceil(MAX_RAYS).max(1);
    out.into_iter()
        .step_by(step)
        .map(|(at, way)| (leaf.pose.apply(at), leaf.pose.turn(way)))
        .collect()
}

pub(super) fn post_cut_connected(
    a: &Leaf,
    b: &Leaf,
    cuts: &[&Leaf],
    blocking: &[usize],
    ov: &Box3,
) -> bool {
    if blocking.is_empty() {
        return true;
    }
    let sample = a.bounds.overlap(&b.bounds, 0.0).unwrap_or(*ov);
    let seam = Seam {
        a,
        b,
        inv_a: a.pose.inverse(),
        inv_b: b.pose.inverse(),
        cuts: blocking
            .iter()
            .filter_map(|&ci| cuts.get(ci).map(|cut| (*cut, cut.pose.inverse())))
            .collect(),
    };
    let mut scratch = Vec::new();
    let (low, high) = (sample.low, sample.high);
    let faces = [
        (0_usize, low.y, high.y, low.z, high.z, low.x - 1.0),
        (1, low.x, high.x, low.z, high.z, low.y - 1.0),
        (2, low.x, high.x, low.y, high.y, low.z - 1.0),
    ];
    for (axis, u0, u1, v0, v1, start) in faces {
        for fu in FRACS {
            let u = u0 + (u1 - u0) * fu;
            for fv in FRACS {
                let v = v0 + (v1 - v0) * fv;
                let (from, way) = ray_origin_and_dir(axis, u, v, start);
                if seam.joined(from, way, &mut scratch) {
                    return true;
                }
            }
        }
    }
    [a, b].into_iter().flat_map(face_rays).any(|(at, way)| {
        let near = Box3 { low: at, high: at };
        near.meets(&sample, TOUCH_GAP) && seam.joined(at, way, &mut scratch)
    })
}
