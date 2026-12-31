pub(crate) mod cap;

use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

use crate::project::view::camera::Camera;

pub(crate) struct Octant {
    pub(crate) origin: V3,
    pub(crate) n1: V3,
    pub(crate) n2: V3,
}

impl Octant {
    pub(crate) fn facing(origin: V3, camera: &Camera) -> Self {
        let n1 = if camera.toward.x >= 0.0 {
            V3::X
        } else {
            V3::new(-1.0, 0.0, 0.0)
        };
        let n2 = if camera.toward.y >= 0.0 {
            V3::Y
        } else {
            V3::new(0.0, -1.0, 0.0)
        };
        Self { origin, n1, n2 }
    }

    #[cfg(test)]
    pub(crate) fn removes(&self, p: V3) -> bool {
        (p - self.origin).dot(self.n1) > 1e-5 && (p - self.origin).dot(self.n2) > 1e-5
    }
}

pub(crate) fn octant_cut(body: &Body, octant: &Octant) -> Option<Body> {
    let bounds = body.bounds()?;
    let corners = bounds.corners();
    let max_d1 = corners
        .iter()
        .map(|p| (*p - octant.origin).dot(octant.n1))
        .fold(f64::NEG_INFINITY, f64::max);
    let max_d2 = corners
        .iter()
        .map(|p| (*p - octant.origin).dot(octant.n2))
        .fold(f64::NEG_INFINITY, f64::max);
    if max_d1 <= 1e-4 || max_d2 <= 1e-4 {
        return None;
    }
    let pad = 5.0;
    let r1 = max_d1 + pad;
    let r2 = max_d2 + pad;
    let z0 = bounds.low.z - pad;
    let z_len = (bounds.high.z - bounds.low.z) + 2.0 * pad;
    let at = V3::new(octant.origin.x, octant.origin.y, z0);
    let (ax, ay, length, span_y) = if octant.n1.cross(octant.n2).z >= 0.0 {
        (octant.n1, octant.n2, r1, r2)
    } else {
        (octant.n2, octant.n1, r2, r1)
    };
    let outline = Outline::polygon(&[(0.0, 0.0), (span_y, 0.0), (span_y, z_len), (0.0, z_len)]);
    let shape = Shape::Extrude { outline, length };
    let pose = Pose::new(at, ax, ay);
    let mut out = body.clone();
    out.leaves.push(Leaf::new("", shape, pose).hole());
    Some(out)
}

#[cfg(test)]
pub(crate) fn clip_segment(a: V3, b: V3, octant: &Octant) -> Vec<(V3, V3)> {
    let mut stops = vec![0.0_f64, 1.0];
    for n in [octant.n1, octant.n2] {
        let da = (a - octant.origin).dot(n);
        let db = (b - octant.origin).dot(n);
        if (da - db).abs() > 1e-12 {
            let t = da / (da - db);
            if t > 1e-6 && t < 1.0 - 1e-6 {
                stops.push(t);
            }
        }
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    let mut kept = Vec::new();
    for pair in stops.windows(2) {
        let [t0, t1] = *pair else { continue };
        let mid = a.mix(b, f64::midpoint(t0, t1));
        if !octant.removes(mid) {
            kept.push((a.mix(b, t0), a.mix(b, t1)));
        }
    }
    kept
}

fn clip_plane(poly: &[V3], origin: V3, normal: V3, keep_pos: bool) -> Vec<V3> {
    if poly.is_empty() {
        return Vec::new();
    }
    let sign = if keep_pos { 1.0 } else { -1.0 };
    let dist = |p: V3| (p - origin).dot(normal) * sign;
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (idx, &curr) in poly.iter().enumerate() {
        let prev_idx = if idx == 0 { poly.len() - 1 } else { idx - 1 };
        let Some(&prev) = poly.get(prev_idx) else {
            continue;
        };
        let dp = dist(prev);
        let dc = dist(curr);
        let pin = dp >= -1e-6;
        let cin = dc >= -1e-6;
        if cin {
            if !pin && (dp - dc).abs() > 1e-12 {
                let t = dp / (dp - dc);
                out.push(prev.mix(curr, t.clamp(0.0, 1.0)));
            }
            out.push(curr);
        } else if pin && (dp - dc).abs() > 1e-12 {
            let t = dp / (dp - dc);
            out.push(prev.mix(curr, t.clamp(0.0, 1.0)));
        }
    }
    out
}

fn fan(poly: &[V3], out: &mut Vec<[V3; 3]>) {
    let Some(&v0) = poly.first() else {
        return;
    };
    for pair in poly.iter().skip(1).copied().collect::<Vec<_>>().windows(2) {
        if let [v1, v2] = *pair {
            let area = (v1 - v0).cross(v2 - v0).size();
            if area > 1e-6 {
                out.push([v0, v1, v2]);
            }
        }
    }
}

pub(crate) fn clip_triangle(tri: [V3; 3], octant: &Octant, out: &mut Vec<[V3; 3]>) {
    let back_n1 = clip_plane(&tri, octant.origin, octant.n1, false);
    fan(&back_n1, out);
    let front_n1 = clip_plane(&tri, octant.origin, octant.n1, true);
    if front_n1.len() >= 3 {
        let back_n2 = clip_plane(&front_n1, octant.origin, octant.n2, false);
        fan(&back_n2, out);
    }
}

#[cfg(test)]
mod tests {
    use super::{Octant, clip_segment, clip_triangle, octant_cut};
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    #[test]
    fn octant_clips_front_quadrant_and_keeps_remainder() {
        let oct = Octant {
            origin: V3::default(),
            n1: V3::X,
            n2: V3::Y,
        };
        let inside = [
            V3::new(1.0, 1.0, 0.0),
            V3::new(4.0, 1.0, 0.0),
            V3::new(1.0, 4.0, 0.0),
        ];
        let mut kept = Vec::new();
        clip_triangle(inside, &oct, &mut kept);
        assert!(kept.is_empty());

        let straddle = [
            V3::new(-4.0, -4.0, 0.0),
            V3::new(4.0, -4.0, 0.0),
            V3::new(4.0, 4.0, 0.0),
        ];
        clip_triangle(straddle, &oct, &mut kept);
        assert!(!kept.is_empty());
        for tri in kept {
            let mid = (tri[0] + tri[1] + tri[2]) * (1.0 / 3.0);
            assert!(!oct.removes(mid), "triangle centroid remained in cut octant: {mid:?}");
        }
    }

    #[test]
    fn octant_cut_and_segment_clip_remove_only_front_quadrant() {
        let oct = Octant {
            origin: V3::default(),
            n1: V3::X,
            n2: V3::Y,
        };
        let slab = Body {
            path: "slab".to_owned(),
            leaves: vec![Leaf::new(
                "body",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-10.0, -10.0),
                        (10.0, -10.0),
                        (10.0, 10.0),
                        (-10.0, 10.0),
                    ]),
                    length: 10.0,
                },
                Pose::new(V3::default(), V3::Z, V3::X),
            )],
        };
        let cut = octant_cut(&slab, &oct);
        assert!(cut.is_some(), "slab overlaps octant");
        let Some(cut) = cut else {
            return;
        };
        assert!(!cut.contains(V3::new(5.0, 5.0, 5.0)));
        assert!(cut.contains(V3::new(-5.0, 5.0, 5.0)));
        assert!(cut.contains(V3::new(5.0, -5.0, 5.0)));
        assert!(cut.contains(V3::new(-5.0, -5.0, 5.0)));

        let segs = clip_segment(V3::new(-5.0, 5.0, 2.0), V3::new(5.0, 5.0, 2.0), &oct);
        assert_eq!(segs.len(), 1);
        assert!(segs.first().is_some_and(|(_, end)| (end.x - 0.0).abs() < 1e-5));
    }
}
