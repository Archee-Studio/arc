use arc_kernel::solid::V3;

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
    use super::{Octant, clip_triangle};
    use arc_kernel::solid::V3;

    fn removed(p: V3, octant: &Octant) -> bool {
        (p - octant.origin).dot(octant.n1) > 1e-4 && (p - octant.origin).dot(octant.n2) > 1e-4
    }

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
            assert!(!removed(mid, &oct), "triangle centroid remained in cut octant: {mid:?}");
        }
    }
}
