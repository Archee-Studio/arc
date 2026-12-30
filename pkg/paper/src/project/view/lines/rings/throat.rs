use arc_machine::{Node, Value};
use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::Path2;
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, straight};

pub(crate) fn radius(node: &Node) -> Option<f64> {
    node.hint("cad", "throat")
        .and_then(Value::number)
        .map(|q| q.base)
        .filter(|t| t.is_finite() && *t > 1e-3)
}

pub(crate) fn push(
    camera: &Camera,
    ends: (V3, V3),
    side: V3,
    r: f64,
    outer_r: f64,
    throat_r: Option<f64>,
    out: &mut Vec<Center>,
) {
    let (p0, p1) = ends;
    let Some(throat_r) = throat_r else {
        for offset in [side * r, side * -r] {
            out.push(straight(camera, p0 + offset, p1 + offset, 0.0));
        }
        return;
    };
    let mid = V3::new(
        f64::midpoint(p0.x, p1.x),
        f64::midpoint(p0.y, p1.y),
        f64::midpoint(p0.z, p1.z),
    );
    let half_w = (p1 - p0).size() * 0.5;
    if half_w <= 1e-3 {
        return;
    }
    let span = half_w.min(throat_r * 0.98);
    let inside = ((r + throat_r - outer_r) / throat_r).clamp(-1.0, 1.0).acos();
    let alpha = (span / throat_r).asin().min(inside);
    for sign in [1.0_f64, -1.0_f64] {
        let c3 = mid + side * (sign * (r + throat_r));
        let c2 = camera.flat(c3);
        let tip = camera.flat(c3 - side * (sign * throat_r));
        let theta0 = (tip.y - c2.y).atan2(tip.x - c2.x);
        out.push(Center::Path(Path2::Arc {
            center: c2,
            radius: throat_r,
            from: theta0 - alpha,
            sweep: 2.0 * alpha,
        }));
    }
    let rim_r = outer_r.max(r);
    out.push(straight(
        camera,
        mid - side * rim_r,
        mid + side * rim_r,
        0.0,
    ));
}
