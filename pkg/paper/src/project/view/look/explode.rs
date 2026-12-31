use arc_kernel::solid::{Body, Leaf, Pose, V3};

use crate::ink::flat::{Ink, Path2, Stroke};
use crate::project::view::camera::Camera;

const GAP_FACTOR: f64 = 0.85;
const MIN_SPREAD: f64 = 1.0;

fn shift_leaf(leaf: &mut Leaf, shift: &Pose) {
    leaf.pose = shift.then(&leaf.pose);
    leaf.back = leaf.pose.inverse();
    leaf.bounds = leaf.bounds.moved(shift);
    for trim in &mut leaf.trims {
        shift_leaf(trim, shift);
    }
}

fn shift_body(body: &Body, delta: V3) -> Body {
    if delta.size() < 1e-6 {
        return body.clone();
    }
    let shift = Pose::shift(delta);
    let mut out = body.clone();
    for leaf in &mut out.leaves {
        shift_leaf(leaf, &shift);
    }
    out
}

fn dominant_axis(centers: &[V3]) -> V3 {
    if centers.len() < 2 {
        return V3::Z;
    }
    let axis_span = |pick: fn(V3) -> f64| {
        let lo = centers.iter().copied().map(pick).fold(f64::INFINITY, f64::min);
        let hi = centers
            .iter()
            .copied()
            .map(pick)
            .fold(f64::NEG_INFINITY, f64::max);
        hi - lo
    };
    let sx = axis_span(|v| v.x);
    let sy = axis_span(|v| v.y);
    let sz = axis_span(|v| v.z);
    if sx >= sy && sx >= sz {
        V3::X
    } else if sy >= sx && sy >= sz {
        V3::Y
    } else {
        V3::Z
    }
}

pub(crate) struct Exploded {
    pub(crate) bodies: Vec<Body>,
    pub(crate) trails: Vec<(V3, V3)>,
}

pub(crate) fn compute(bodies: &[Body], focus: Option<&str>) -> Exploded {
    let selected: Vec<usize> = bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| match focus {
            Some(prefix) if !prefix.is_empty() => body.path.starts_with(prefix),
            _ => true,
        })
        .map(|(idx, _)| idx)
        .collect();
    if selected.len() < 2 {
        return Exploded {
            bodies: bodies.to_vec(),
            trails: Vec::new(),
        };
    }
    let centers: Vec<(usize, V3, f64)> = selected
        .iter()
        .filter_map(|&idx| {
            let b = bodies.get(idx)?.bounds()?;
            let s = b.size();
            Some((idx, b.middle(), s.x.max(s.y).max(s.z)))
        })
        .collect();
    let only_centers: Vec<V3> = centers.iter().map(|(_, c, _)| *c).collect();
    let axis = dominant_axis(&only_centers);
    let mean_mid = only_centers
        .iter()
        .copied()
        .fold(V3::default(), |acc, p| acc + p)
        * (1.0 / f64::from(u32::try_from(only_centers.len()).unwrap_or(1)));
    let mean_size = centers.iter().map(|(_, _, sz)| *sz).sum::<f64>()
        / f64::from(u32::try_from(centers.len()).unwrap_or(1));
    let step = (mean_size * GAP_FACTOR).max(MIN_SPREAD);
    let mut ranked: Vec<(usize, V3, f64)> = centers
        .into_iter()
        .map(|(idx, c, _)| (idx, c, (c - mean_mid).dot(axis)))
        .collect();
    ranked.sort_by(|a, b| a.2.total_cmp(&b.2));
    let count = ranked.len();
    let mid_rank = f64::from(u32::try_from(count.saturating_sub(1)).unwrap_or(0)) * 0.5;
    let mut out = bodies.to_vec();
    let mut trails = Vec::new();
    for (rank, (idx, orig_center, _)) in ranked.into_iter().enumerate() {
        let rank_f = f64::from(u32::try_from(rank).unwrap_or(0));
        let delta = axis * ((rank_f - mid_rank) * step);
        if let Some(body) = out.get_mut(idx) {
            *body = shift_body(body, delta);
            if delta.size() > 1e-3 {
                trails.push((orig_center, orig_center + delta));
            }
        }
    }
    Exploded { bodies: out, trails }
}

pub(crate) fn trail_strokes(trails: &[(V3, V3)], camera: &Camera) -> Vec<Stroke> {
    trails
        .iter()
        .filter_map(|(a, b)| {
            let p = camera.flat(*a);
            let q = camera.flat(*b);
            (p.to(q) > 0.5).then_some(Stroke {
                ink: Ink::Center,
                path: Path2::Line(p, q),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::compute;
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    fn disc(name: &str, x: f64) -> Body {
        let outline = Outline::polygon(&[(-2.0, 0.0), (2.0, 0.0), (2.0, 10.0), (-2.0, 10.0)]);
        let shape = Shape::Turn {
            outline,
            sweep: std::f64::consts::TAU,
        };
        let pose = Pose::shift(V3::new(x, 0.0, 0.0));
        let leaf = Leaf::new(name.to_owned(), shape, pose);
        Body {
            path: name.to_owned(),
            leaves: vec![leaf],
        }
    }

    #[test]
    fn coaxial_parts_separate_monotonically_without_overlap() {
        let bodies = vec![disc("a.p1", 0.0), disc("a.p2", 3.0), disc("a.p3", 6.0)];
        let exploded = compute(&bodies, Some("a."));
        let xs: Vec<f64> = exploded
            .bodies
            .iter()
            .filter_map(|b| Some(b.bounds()?.middle().x))
            .collect();
        assert_eq!(xs.len(), 3);
        let [x0, x1, x2] = *xs.as_slice() else {
            return;
        };
        assert!(x0 < x1 && x1 < x2);
        assert!(x1 - x0 > 10.0);
        assert!(x2 - x1 > 10.0);
    }
}
