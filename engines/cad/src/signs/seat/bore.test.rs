use arc_solid::{Pose, V3};

use super::seat;
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::Item;
use crate::signs::read::{Look, Mark};
use crate::signs::site::Site;
use crate::steer::Steer;

#[test]
fn bore_roughness_anchor_clears_keyway_notch() {
    let r = 60.0_f64;
    let half_kw = 16.0_f64;
    let kw_angle = (half_kw / r).asin();
    let from = std::f64::consts::FRAC_PI_2 + kw_angle;
    let sweep = std::f64::consts::TAU - 2.0 * kw_angle;
    let kw_y = r * kw_angle.cos();
    let kw_top = 71.0_f64;
    let strokes = vec![
        Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::default(),
                radius: r,
                from,
                sweep,
            },
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-half_kw, kw_y), P2::new(-half_kw, kw_top)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-half_kw, kw_top), P2::new(half_kw, kw_top)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(half_kw, kw_top), P2::new(half_kw, kw_y)),
        },
    ];
    let frame = Frame {
        camera: Camera::named("right").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let bore_mark = Mark {
        name: "bore".to_owned(),
        path: "bore".to_owned(),
        axis: false,
        site: Site::Ring {
            pose: Pose::new(V3::default(), V3::X, V3::Y),
            a: (0.0, r),
            b: (100.0, r),
            out: (0.0, -1.0),
        },
        also: Vec::new(),
        look: Look::Finish {
            text: "Ra 3.2".to_owned(),
            machined: Some(true),
            around: false,
            process: String::new(),
        },
        steer: Steer::default(),
    };
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let lost = seat(&frame, &strokes, &mut items, &[&bore_mark]);
    assert!(lost.is_empty(), "{lost:?}");
    let finish_sign = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign.as_ref()),
            _ => None,
        })
        .unwrap();
    let anchor = finish_sign
        .leads
        .first()
        .and_then(|lead| lead.points.first())
        .copied()
        .unwrap_or(finish_sign.at);
    assert!(
        (anchor.to(P2::default()) - r).abs() < 0.1,
        "anchor off bore rim: {anchor:?}"
    );
    assert!(
        !(anchor.x.abs() < half_kw - 0.1 && anchor.y > kw_y - 0.1),
        "anchor fell inside keyway notch: {anchor:?}"
    );
}
