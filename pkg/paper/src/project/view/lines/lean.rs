use arc_kernel::solid::{Body, Leaf, Shape, V3};

use crate::ink::flat::{P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, NEAR, SCREW};

const LONG: f64 = 3.0;
const STEPS: u8 = 16;
const PARALLEL: f64 = 1.0 - 1e-3;
const BOSS_MAX: f64 = 80.0;
const MEET_GAP: f64 = 5.0;

fn bar(body: &Body) -> bool {
    let mut solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let Some(first) = solid.next() else {
        return false;
    };
    let mut reach = first.shape.bounds();
    let mut thin = f64::INFINITY;
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let pose = first.back.then(&leaf.pose);
        let on = pose.x.x.abs() > 1.0 - 1e-6 && pose.at.y.hypot(pose.at.z) < 1e-6;
        if !on || !matches!(leaf.shape, Shape::Turn { .. }) {
            return false;
        }
        reach = reach.joined(&leaf.shape.bounds().moved(&pose));
        thin = thin.min(leaf.shape.outline().bounds().1.1);
    }
    thin < SCREW && reach.size().x > LONG * 2.0 * thin
}

fn coaxial_span(leaf: &Leaf, origin: V3, axis: V3) -> Option<(V3, V3)> {
    if leaf.pose.x.dot(axis).abs() < PARALLEL {
        return None;
    }
    let delta = leaf.pose.at - origin;
    let perp = (delta - axis * delta.dot(axis)).size();
    if perp > NEAR {
        return None;
    }
    let (lo, hi) = match &leaf.shape {
        Shape::Turn { outline, sweep } if *sweep >= std::f64::consts::TAU - 1e-3 => {
            let (lo, hi) = outline.bounds();
            if hi.1 * 2.0 > BOSS_MAX {
                return None;
            }
            (lo.0, hi.0)
        }
        Shape::Extrude { outline, length } => {
            let (lo, hi) = outline.bounds();
            let mid_x = f64::midpoint(lo.0, hi.0);
            let mid_y = f64::midpoint(lo.1, hi.1);
            let wide = (hi.0 - lo.0).max(hi.1 - lo.1);
            if mid_x.hypot(mid_y) > 1.0 || wide > BOSS_MAX {
                return None;
            }
            (0.0, *length)
        }
        _ => return None,
    };
    Some((
        leaf.pose.apply(V3::X * lo),
        leaf.pose.apply(V3::X * hi),
    ))
}

pub(super) fn seen(body: &Body, bodies: &[Body], camera: &Camera, own: &[Stroke]) -> Option<Center> {
    let leaf = body.leaves.iter().find(|leaf| !leaf.cut)?;
    let axis = leaf.pose.x.unit();
    let tilt = axis.dot(camera.toward).abs();
    if !(1e-3..1.0 - 1e-3).contains(&tilt) || !bar(body) {
        return None;
    }
    let heart = camera.flat(leaf.pose.at);
    let way = heart.way(camera.flat(leaf.pose.at + axis));
    let off = |p: P2| P2::new(p.x - heart.x, p.y - heart.y);
    let sides: Vec<f64> = body
        .leaves
        .iter()
        .filter(|leaf| !leaf.cut)
        .map(|leaf| leaf.shape.outline().bounds().1.1)
        .collect();
    let along = own.iter().any(|stroke| {
        let Path2::Line(a, b) = stroke.path else {
            return false;
        };
        let (s, t) = (off(a).dot(way.left()), off(b).dot(way.left()));
        (s - t).abs() < 1e-3 && sides.iter().any(|r| (s.abs() - r).abs() < NEAR)
    });
    if !along {
        return None;
    }
    let spots = own.iter().flat_map(|stroke| {
        (0..=STEPS).map(|step| off(stroke.path.at(f64::from(step) / f64::from(STEPS))).dot(way))
    });
    let (mut low, mut high) = spots.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    if high <= low + NEAR {
        return None;
    }
    let mut grew = true;
    while grew {
        grew = false;
        for other in bodies.iter().filter(|other| other.path != body.path) {
            for boss in other.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill) {
                let Some((a, b)) = coaxial_span(boss, leaf.pose.at, axis) else {
                    continue;
                };
                let (sa, sb) = (off(camera.flat(a)).dot(way), off(camera.flat(b)).dot(way));
                let (lo, hi) = (sa.min(sb), sa.max(sb));
                if hi >= low - MEET_GAP && lo <= high + MEET_GAP {
                    let (nlo, nhi) = (low.min(lo), high.max(hi));
                    if nlo < low - NEAR || nhi > high + NEAR {
                        (low, high) = (nlo, nhi);
                        grew = true;
                    }
                }
            }
        }
    }
    Some(Center::Path(Path2::Line(heart.along(way, low), heart.along(way, high))))
}

#[cfg(test)]
mod tests {
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    use super::{P2, Path2, Stroke, seen};
    use crate::ink::flat::Ink;
    use crate::project::view::camera::Camera;
    use crate::project::view::lines::Center;

    #[test]
    fn tilted_bar_axis_extends_through_coaxial_boss() -> Result<(), String> {
        let camera = Camera::named("left").ok_or_else(|| "missing left camera".to_owned())?;
        let axis = V3::new(0.5, 0.0, 3.0_f64.sqrt() / 2.0).unit();
        let pose = Pose::new(V3::default(), axis, V3::Y);
        let stick = Body {
            path: "dipstick".to_owned(),
            leaves: vec![Leaf::new(
                "knob",
                Shape::Turn {
                    outline: Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, 5.0), (0.0, 5.0)]),
                    sweep: std::f64::consts::TAU,
                },
                pose,
            )],
        };
        let boss_pose = Pose::new(V3::default() - axis * 60.0, axis, V3::Y);
        let housing = Body {
            path: "base".to_owned(),
            leaves: vec![Leaf::new(
                "sleeve",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-15.0, -15.0),
                        (15.0, -15.0),
                        (15.0, 15.0),
                        (-15.0, 15.0),
                    ]),
                    length: 62.0,
                },
                boss_pose,
            )],
        };
        let way = camera.flat(V3::default()).way(camera.flat(axis));
        let side = way.left();
        let a = P2::default().along(side, 5.0);
        let b = a.along(way, 10.0);
        let own = [Stroke {
            ink: Ink::Outline,
            path: Path2::Line(a, b),
        }];
        let bodies = [stick.clone(), housing];
        let Some(Center::Path(Path2::Line(p0, p1))) = seen(&stick, &bodies, &camera, &own) else {
            return Err("expected extended tilted axis".to_owned());
        };
        let len = p0.to(p1);
        if len < 50.0 {
            return Err(format!("expected axis to cover coaxial boss, got {len}"));
        }
        Ok(())
    }
}
