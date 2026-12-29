use std::f64::consts::TAU;

use super::helpers::{around_offsets, grid_offsets, mirror_pose};
use arc_kernel::solid::{Pose, V3};

use super::fields::Fields;
use super::spot::Spot;

pub(super) fn about_y(angle: f64) -> Pose {
    let (sin, cos) = angle.sin_cos();
    Pose::new(V3::default(), V3::new(cos, 0.0, -sin), V3::Y)
}

pub(super) fn about_z(angle: f64) -> Pose {
    let (sin, cos) = angle.sin_cos();
    Pose::new(
        V3::default(),
        V3::new(cos, sin, 0.0),
        V3::new(-sin, cos, 0.0),
    )
}

pub(super) fn turn(angle: f64, tilt: f64, yaw: f64) -> Pose {
    let mut pose = Pose::default();
    if yaw.abs() > 0.0 {
        pose = pose.then(&about_z(yaw));
    }
    if tilt.abs() > 0.0 {
        pose = pose.then(&about_y(tilt));
    }
    if angle.abs() > 0.0 {
        pose = pose.then(&Pose::about_x(angle));
    }
    pose
}

pub(super) fn of(fields: &Fields) -> Pose {
    let pick = |index: usize| fields.list(index).first().copied().unwrap_or(0.0);
    turn(pick(4), pick(5), pick(6))
}

pub(super) fn poses(
    fields: &Fields,
    host: &Spot,
    hub: &Pose,
    mount: &Pose,
    order: impl Fn(f64, f64, f64) -> V3,
) -> Vec<Pose> {
    let mut out = Vec::new();
    if let Some((nx, ny)) = fields.grid {
        let (sx, sy) = fields.step_xy.unwrap_or((0.0, 0.0));
        if let Ok(offsets) = grid_offsets(nx, ny, sx, sy) {
            let lift = fields.list(2).first().copied().unwrap_or(0.0);
            let spin = turn(
                fields.list(4).first().copied().unwrap_or(0.0),
                fields.list(5).first().copied().unwrap_or(0.0),
                fields.list(6).first().copied().unwrap_or(0.0),
            );
            for (at, across) in offsets {
                let spun = Pose::shift(order(at, across, lift)).then(&spin);
                out.push(hub.then(&spun).then(mount));
            }
            return maybe_mirror(out, fields.mirror.as_deref());
        }
    }
    if let Some(radius) = fields.radius
        && fields.count > 1
        && let Ok(n) = usize::try_from(fields.count)
        && let Ok(offsets) = around_offsets(
            n,
            radius,
            fields.list(3).first().copied().unwrap_or(0.0),
        )
    {
        let lift = fields.list(2).first().copied().unwrap_or(0.0);
        let spin = turn(
            fields.list(4).first().copied().unwrap_or(0.0),
            fields.list(5).first().copied().unwrap_or(0.0),
            fields.list(6).first().copied().unwrap_or(0.0),
        );
        for (at, across, _) in offsets {
            let spun = Pose::shift(order(at, across, lift)).then(&spin);
            out.push(hub.then(&spun).then(mount));
        }
        return maybe_mirror(out, fields.mirror.as_deref());
    }
    for around in fields.list(3) {
        for index in 0..fields.count {
            let step = TAU * f64::from(index) / f64::from(fields.count);
            let seat = host.seat(hub, around + step);
            for at in fields.list(0) {
                for across in fields.list(1) {
                    for lift in fields.list(2) {
                        for angle in fields.list(4) {
                            for tilt in fields.list(5) {
                                for yaw in fields.list(6) {
                                    let spun = Pose::shift(order(at, across, lift))
                                        .then(&turn(angle, tilt, yaw));
                                    out.push(seat.then(&spun).then(mount));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    maybe_mirror(out, fields.mirror.as_deref())
}

fn maybe_mirror(mut poses: Vec<Pose>, plane: Option<&str>) -> Vec<Pose> {
    let Some(plane) = plane else {
        return poses;
    };
    let mirrored: Vec<Pose> = poses
        .iter()
        .filter_map(|p| mirror_pose(*p, plane).ok())
        .collect();
    poses.extend(mirrored);
    poses
}
