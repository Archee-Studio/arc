use std::f64::consts::TAU;
use std::slice::from_ref;

use arc_design::{Node, Piece, Quantity, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::{Kind, Knurl, MAX_STEPS, MIN_PAPER_PITCH, Sight, read};
use crate::camera::Camera;
use crate::flat::{Ink, Path2};
use crate::sheet::order::Order;
use crate::sight::{Plane, Seen};

fn cyl_shape(len: f64, r: f64) -> Shape {
    let v = |x, y| Vertex { x, y, bulge: 0.0 };
    Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 0.0), v(len, 0.0), v(len, r), v(0.0, r)],
        },
        sweep: TAU,
    }
}

fn cyl_node(name: &str, len: f64, r: f64, knurl: Value) -> Node {
    let mut n = Node::told(
        "part",
        name.into(),
        vec![("cad", Value::Record(vec![("knurl".into(), knurl)]))],
    );
    n.pieces.push(Piece {
        shape: cyl_shape(len, r),
        pose: Pose::default(),
        cut: false,
        trims: vec![],
    });
    n
}

fn cyl_body(name: &str, len: f64, r: f64, at: V3) -> (Body, Knurl) {
    let pose = Pose::shift(at);
    let b = Body {
        path: name.into(),
        leaves: vec![Leaf::new(name, cyl_shape(len, r), pose)],
    };
    let k = Knurl {
        path: name.into(),
        pose,
        ends: (0.0, len),
        r,
        kind: Kind::Diamond,
        pitch: 2.0,
    };
    (b, k)
}

fn front() -> Sight<'static> {
    Sight {
        bodies: &[],
        keep: &[],
        camera: Camera::named("front").unwrap(),
        plane: None,
        scale: 1.0,
    }
}

#[test]
fn diamond_emits_opposing_thin_diagonals_inside_silhouette() {
    let knurls = read(&cyl_node("grip", 16.0, 6.0, Value::Flag(true)));
    assert_eq!((knurls.len(), knurls[0].kind), (1, Kind::Diamond));
    let strokes = front().seen(&knurls);
    assert!(!strokes.is_empty() && strokes.iter().all(|s| s.ink == Ink::Thin));
    let (mut pos, mut neg, mut ends) = (0usize, 0usize, 0usize);
    for s in &strokes {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        for p in [a, b] {
            assert!((-1e-4..=16.0 + 1e-4).contains(&p.x) && p.y.abs() <= 6.0 + 1e-4);
        }
        if (b.x - a.x).abs() < 1e-5 {
            assert!(a.x.abs() < 1e-4 || (a.x - 16.0).abs() < 1e-4);
            ends += 1;
            continue;
        }
        let m = (b.y - a.y) / (b.x - a.x);
        if m > 0.1 {
            pos += 1;
        } else if m < -0.1 {
            neg += 1;
        }
    }
    assert_eq!(ends, 2);
    assert!(pos > 0 && pos == neg);
    assert_eq!(
        read(&cyl_node("cap", 12.0, 5.0, Value::Text("diamond".into())))[0].kind,
        Kind::Diamond
    );
}

#[test]
fn straight_emits_axial_thin_lines_and_clamps_huge_cylinders() {
    let strokes = front().seen(&read(&cyl_node(
        "knob",
        20.0,
        6.0,
        Value::Text("straight".into()),
    )));
    assert!(strokes.len() >= 3);
    for s in &strokes {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        assert_eq!(s.ink, Ink::Thin);
        assert!(
            (a.y - b.y).abs() < 1e-5
                && a.x.abs() < 0.05
                && (b.x - 20.0).abs() < 0.05
                && a.y.abs() <= 6.0
        );
    }
    let spec = Value::Record(vec![
        ("kind".into(), Value::Text("diamond".into())),
        ("pitch".into(), Value::Number(Quantity::length(0.01))),
    ]);
    let giant = front().seen(&read(&cyl_node("drum", 400.0, 200.0, spec)));
    assert!(!giant.is_empty() && giant.len() <= usize::try_from(MAX_STEPS).unwrap() * 5);
}

#[test]
fn diamond_pitch_scales_to_paper_mm_at_half_scale() {
    let knurls = read(&cyl_node("cap", 6.0, 18.15, Value::Text("diamond".into())));
    let full = front().seen(&knurls);
    let half = Sight {
        bodies: &[],
        keep: &[],
        camera: Camera::named("front").unwrap(),
        plane: None,
        scale: 0.5,
    }
    .seen(&knurls);
    assert!(!half.is_empty());
    assert!(half.len() < full.len(), "half={}", half.len());
    let mut pos_offsets: Vec<f64> = Vec::new();
    let mut ends = 0usize;
    for s in &half {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        if (b.x - a.x).abs() < 1e-5 {
            assert!(a.x.abs() < 1e-4 || (a.x - 6.0).abs() < 1e-4);
            ends += 1;
            continue;
        }
        let slope = (b.y - a.y) / (b.x - a.x);
        assert!(
            (slope.abs() - 1.0).abs() < 1e-4,
            "expected 45-deg diamond, got slope={slope}"
        );
        if slope > 0.0 {
            let perp = (a.y - a.x) * std::f64::consts::FRAC_1_SQRT_2;
            pos_offsets.push(perp);
        }
    }
    assert_eq!(ends, 2);
    pos_offsets.sort_by(f64::total_cmp);
    assert!(pos_offsets.len() >= 3);
    for pair in pos_offsets.windows(2) {
        let paper_gap = (pair[1] - pair[0]) * 0.5;
        assert!(
            paper_gap + 1e-6 >= MIN_PAPER_PITCH,
            "paper pitch too dense: {paper_gap} < {MIN_PAPER_PITCH}"
        );
    }
}

#[test]
fn end_on_and_cleared_section_emit_zero_strokes() {
    let (cb, ck) = cyl_body("band", 16.0, 6.0, V3::new(0.0, 0.0, 200.0));
    let (kb, kk) = cyl_body("band", 16.0, 6.0, V3::new(40.0, 0.0, -50.0));
    let end_sight = Sight {
        bodies: from_ref(&kb),
        keep: &[true],
        camera: Camera::named("left").unwrap(),
        plane: None,
        scale: 1.0,
    };
    assert!(end_sight.seen(from_ref(&kk)).is_empty());
    let top = Camera::named("top").unwrap();
    let sec = Sight {
        bodies: &[cb, kb],
        keep: &[true, true],
        camera: top,
        plane: Some(Plane {
            at: V3::default(),
            toward: top.toward,
        }),
        scale: 1.0,
    };
    assert!(sec.seen(&[ck]).is_empty());
    assert!(!sec.seen(&[kk]).is_empty());
}

#[test]
fn tilted_cylinder_emits_foreshortened_knurl_and_skips_near_end_on() {
    let top = Sight {
        bodies: &[],
        keep: &[],
        camera: Camera::named("top").unwrap(),
        plane: None,
        scale: 1.0,
    };
    let inv = std::f64::consts::FRAC_1_SQRT_2;
    let pose45 = Pose::new(V3::default(), V3::new(inv, 0.0, inv), V3::Y);
    let (len, r) = (20.0, 6.0);
    let diamond = Knurl {
        path: "stick".into(),
        pose: pose45,
        ends: (0.0, len),
        r,
        kind: Kind::Diamond,
        pitch: 2.0,
    };
    let strokes = top.seen(from_ref(&diamond));
    assert!(!strokes.is_empty() && strokes.iter().all(|s| s.ink == Ink::Thin));
    let (mut pos, mut neg) = (0usize, 0usize);
    for s in &strokes {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        for p in [a, b] {
            assert!(p.y.abs() <= r + 1e-4);
            let zc = r.mul_add(r, -(p.y * p.y)).max(0.0).sqrt();
            let x = zc.mul_add(inv, p.x) / inv;
            assert!((-1e-4..=len + 1e-4).contains(&x), "x={x}");
        }
        let m = (b.y - a.y) / (b.x - a.x);
        if m > 0.1 {
            pos += 1;
        } else if m < -0.1 {
            neg += 1;
        }
    }
    assert!(pos > 0 && neg > 0);
    let straight = Knurl {
        kind: Kind::Straight,
        ..diamond.clone()
    };
    let axial = top.seen(from_ref(&straight));
    assert!(axial.len() >= 3);
    let expected = len * inv;
    for s in &axial {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        assert!((a.y - b.y).abs() < 1e-5 && (b.x - a.x - expected).abs() < 1e-4);
    }
    let dz = 0.9;
    let dx = (1.0f64 - dz * dz).sqrt();
    let steep = Knurl {
        pose: Pose::new(V3::default(), V3::new(dx, 0.0, dz), V3::Y),
        ..diamond
    };
    assert!(top.seen(from_ref(&steep)).is_empty());
}

#[test]
fn tilted_dipstick_inside_cutaway_emits_knurl_with_wall_behind() {
    let inv = std::f64::consts::FRAC_1_SQRT_2;
    let pose45 = Pose::new(
        V3::new(0.0, 0.0, 0.0),
        V3::new(inv, 0.0, inv),
        V3::new(-inv, 0.0, inv),
    );
    let (stick, knurl) = (
        Body {
            path: "asm.stick".into(),
            leaves: vec![Leaf::new("asm.stick.knob", cyl_shape(16.0, 9.0), pose45)],
        },
        Knurl {
            path: "asm.stick.knob".into(),
            pose: pose45,
            ends: (0.0, 16.0),
            r: 9.0,
            kind: Kind::Diamond,
            pitch: 1.5,
        },
    );
    let wall_outline =
        Outline::polygon(&[(-40.0, -40.0), (40.0, -40.0), (40.0, 40.0), (-40.0, 40.0)]);
    let wall = Body {
        path: "asm.base".into(),
        leaves: vec![Leaf::new(
            "asm.base.wall",
            Shape::Extrude {
                outline: wall_outline,
                length: 20.0,
            },
            Pose::shift(V3::new(0.0, 0.0, 0.0)),
        )],
    };
    let front_cam = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: front_cam.toward,
    };
    let sight = Sight {
        bodies: &[wall, stick],
        keep: &[false, true],
        camera: front_cam,
        plane: Some(plane),
        scale: 1.0,
    };
    let strokes = sight.seen(from_ref(&knurl));
    assert!(
        !strokes.is_empty(),
        "expected knurl on 45-deg dipstick kept inside cutaway"
    );
    let mut seen = Seen::default();
    sight.add(from_ref(&knurl), &mut seen);
    assert_eq!(seen.traces.len(), strokes.len());
    assert!(seen.traces.iter().all(|(name, _)| &**name == "asm.stick"));
    assert!(strokes.iter().all(|s| s.ink == Ink::Thin));
}

#[test]
fn chamfered_cylinder_knurl_stays_inside_cylindrical_band() {
    let v = |x, y| Vertex { x, y, bulge: 0.0 };
    let outline = Outline {
        vertices: vec![
            v(0.0, 0.0),
            v(0.0, 7.0),
            v(3.0, 10.0),
            v(19.0, 10.0),
            v(20.0, 9.0),
            v(20.0, 0.0),
        ],
    };
    let mut node = Node::told(
        "part",
        "cap".into(),
        vec![(
            "cad",
            Value::Record(vec![("knurl".into(), Value::Text("diamond".into()))]),
        )],
    );
    node.pieces.push(Piece {
        shape: Shape::Turn {
            outline,
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: vec![],
    });
    let knurls = read(&node);
    assert_eq!(knurls.len(), 1);
    assert!((knurls[0].ends.0 - 3.0).abs() < 1e-6 && (knurls[0].ends.1 - 19.0).abs() < 1e-6);
    let strokes = front().seen(&knurls);
    assert!(!strokes.is_empty() && strokes.iter().all(|s| s.ink == Ink::Thin));
    for s in &strokes {
        let Path2::Line(a, b) = s.path else {
            panic!("expected line")
        };
        for p in [a, b] {
            assert!(
                (3.0 - 1e-4..=19.0 + 1e-4).contains(&p.x),
                "escaped chamfer at {p:?}"
            );
            assert!(p.y.abs() <= 10.0 + 1e-4);
        }
    }
}

#[test]
fn tilted_in_plane_knurl_clips_inside_rotated_rect_at_all_angles() {
    let cam = Camera::named("front").unwrap();
    let sight = Sight {
        bodies: &[],
        keep: &[],
        camera: cam,
        plane: None,
        scale: 0.5,
    };
    let (lo, hi, r) = (0.0, 22.5, 3.0);
    for deg in [0.0_f64, 30.0, 45.0, 60.0, 90.0] {
        let rad = deg.to_radians();
        let (s, c) = rad.sin_cos();
        let along = cam.right * c + cam.up * s;
        let side = cam.right * -s + cam.up * c;
        let pose = Pose::new(V3::new(10.0, 0.0, -5.0), along, side);
        let k = Knurl {
            path: "rod".into(),
            pose,
            ends: (lo, hi),
            r,
            kind: Kind::Diamond,
            pitch: 1.8,
        };
        let strokes = sight.seen(from_ref(&k));
        assert!(!strokes.is_empty(), "deg={deg}");
        let (mut pos, mut neg, mut ends) = (0usize, 0usize, 0usize);
        for st in &strokes {
            assert_eq!(st.ink, Ink::Thin);
            let Path2::Line(a, b) = st.path else {
                panic!("expected line")
            };
            for p in [a, b] {
                let rel = cam.right * p.x + cam.up * p.y - pose.at;
                let u = rel.dot(along);
                let v = rel.dot(side);
                assert!((lo - 1e-4..=hi + 1e-4).contains(&u), "deg={deg} u={u}");
                assert!(v.abs() <= r + 1e-4, "deg={deg} v={v}");
            }
            let dv = cam.right * (b.x - a.x) + cam.up * (b.y - a.y);
            let du = dv.dot(along);
            let dy = dv.dot(side);
            let len = du.hypot(dy);
            if du.abs() < 1e-4 {
                let ua = (cam.right * a.x + cam.up * a.y - pose.at).dot(along);
                assert!(
                    (ua - lo).abs() < 1e-4 || (ua - hi).abs() < 1e-4,
                    "deg={deg} end u={ua}"
                );
                ends += 1;
            } else {
                assert!(
                    (du.abs() / len - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4,
                    "deg={deg}"
                );
                assert!(
                    (dy.abs() / len - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4,
                    "deg={deg}"
                );
                if du * dy > 0.0 {
                    pos += 1;
                } else {
                    neg += 1;
                }
            }
        }
        assert_eq!(ends, 2, "deg={deg}");
        assert!(pos > 0 && neg > 0, "deg={deg}");
    }
}

#[test]
fn order_accepts_knurl_without_unknown_hint_warning() {
    let root = cyl_node("grip", 16.0, 6.0, Value::Flag(true));
    let mut order = Order {
        root: &root,
        plate: None,
        notes: vec![],
        told: vec![],
        owed: vec![],
        more: None,
    };
    order.unknown();
    assert!(order.notes.is_empty(), "{:?}", order.notes);
}

#[test]
fn small_knobs_at_half_scale_render_fine_diamonds() {
    let cam = Camera::named("front").unwrap();
    let sight = Sight {
        bodies: &[],
        keep: &[],
        camera: cam,
        plane: None,
        scale: 0.5,
    };
    for (r, len) in [(3.0_f64, 8.0_f64), (6.0, 12.0), (9.0, 16.0)] {
        let knurls = read(&cyl_node("knob", len, r, Value::Flag(true)));
        let strokes = sight.seen(&knurls);
        let mut pos = 0usize;
        let mut neg = 0usize;
        for s in &strokes {
            let Path2::Line(a, b) = s.path else {
                panic!("expected line")
            };
            if (b.x - a.x).abs() < 1e-5 {
                continue;
            }
            let slope = (b.y - a.y) / (b.x - a.x);
            if slope > 0.1 {
                pos += 1;
            } else if slope < -0.1 {
                neg += 1;
            }
        }
        assert!(pos >= 4 && neg >= 4, "r={r} len={len}: pos={pos} neg={neg}");
    }
}
