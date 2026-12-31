use arc_kernel::solid::{Leaf, Shape, V3};

use crate::ink::flat::{Box2, P2};
use crate::project::view::camera::Camera;

const SIDE_ON: f64 = 1e-3;
const MIN_SPAN: f64 = 0.05;

pub(super) struct ExtrudeMask {
    pub(super) depth: f64,
    pub(super) polys: Vec<Vec<P2>>,
    pub(super) box2: Box2,
}

pub(super) fn build(leaf: &Leaf, camera: &Camera) -> Option<ExtrudeMask> {
    let Shape::Extrude { outline, length: depth } = &leaf.shape else {
        return None;
    };
    if !depth.is_finite() || *depth <= MIN_SPAN {
        return None;
    }
    let axis = leaf.pose.z.unit();
    let dot = axis.dot(camera.toward);
    let (low, high) = outline.bounds();
    if !(low.0.is_finite() && high.0.is_finite() && low.1.is_finite() && high.1.is_finite()) {
        return None;
    }
    let back_depth = |points: &[V3]| {
        points
            .iter()
            .map(|p| camera.toward.dot(*p))
            .fold(f64::INFINITY, f64::min)
    };
    if dot.abs() >= 1.0 - SIDE_ON {
        let mut poly: Vec<P2> = outline
            .vertices
            .iter()
            .map(|v| camera.flat(leaf.pose.apply(V3::new(v.x, v.y, 0.0))))
            .collect();
        if poly.len() < 3 {
            return None;
        }
        poly.dedup_by(|a, b| a.to(*b) < 1e-6);
        if poly.len() < 3 {
            return None;
        }
        let box2 = Box2::around(poly.iter().copied())?;
        let d0 = camera.toward.dot(leaf.pose.at);
        let d1 = camera.toward.dot(leaf.pose.apply(V3::Z * *depth));
        return Some(ExtrudeMask {
            depth: d0.min(d1),
            polys: vec![poly],
            box2,
        });
    }
    if dot.abs() < SIDE_ON {
        let corners_3d = [
            leaf.pose.apply(V3::new(low.0, low.1, 0.0)),
            leaf.pose.apply(V3::new(high.0, low.1, 0.0)),
            leaf.pose.apply(V3::new(high.0, high.1, 0.0)),
            leaf.pose.apply(V3::new(low.0, high.1, 0.0)),
            leaf.pose.apply(V3::new(low.0, low.1, *depth)),
            leaf.pose.apply(V3::new(high.0, low.1, *depth)),
            leaf.pose.apply(V3::new(high.0, high.1, *depth)),
            leaf.pose.apply(V3::new(low.0, high.1, *depth)),
        ];
        let box2 = Box2::around(corners_3d.iter().map(|p| camera.flat(*p)))?;
        if box2.high.x - box2.low.x <= MIN_SPAN || box2.high.y - box2.low.y <= MIN_SPAN {
            return None;
        }
        let poly = vec![
            box2.low,
            P2::new(box2.high.x, box2.low.y),
            box2.high,
            P2::new(box2.low.x, box2.high.y),
        ];
        return Some(ExtrudeMask {
            depth: back_depth(&corners_3d),
            polys: vec![poly],
            box2,
        });
    }
    None
}
