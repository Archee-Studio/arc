use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_mesh::{Skin, sweep_skin};
use arc_solid::{Spine, SpineSeg, SweepError, SweepProfile, SweepSpec};

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn polygon_area_and_perimeter(r: f64, sides: usize) -> (f64, f64) {
    let n = as_f64(sides);
    let area = 0.5 * n * r * r * (TAU / n).sin();
    let perimeter = 2.0 * n * r * (PI / n).sin();
    (area, perimeter)
}

fn check_manifold(skin: &Skin, expected_euler: i64, label: &str) {
    assert!(!skin.points.is_empty(), "{label}: empty points");
    assert!(!skin.faces.is_empty(), "{label}: empty faces");
    assert_eq!(skin.faces.len(), skin.on.len(), "{label}: face/on mismatch");
    for p in &skin.points {
        assert!(
            p.x.is_finite() && p.y.is_finite() && p.z.is_finite(),
            "{label}: non-finite vertex {p:?}"
        );
    }
    for &on in &skin.on {
        assert!(
            on < skin.surfaces.len(),
            "{label}: surface index out of bounds"
        );
    }

    let mut edges: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    let mut used = vec![false; skin.points.len()];
    for &[a, b, c] in &skin.faces {
        assert!(a != b && b != c && c != a, "{label}: degenerate face");
        assert!(
            a < skin.points.len() && b < skin.points.len() && c < skin.points.len(),
            "{label}: face index out of bounds"
        );
        for v in [a, b, c] {
            if let Some(slot) = used.get_mut(v) {
                *slot = true;
            }
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            let entry = edges.entry(key).or_insert((0, 0));
            if u < v {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }

    for (edge, &(fwd, rev)) in &edges {
        assert_eq!(
            (fwd, rev),
            (1, 1),
            "{label}: non-manifold or misoriented edge {edge:?} counts=({fwd},{rev})"
        );
    }

    let v_count = i64::try_from(used.iter().filter(|flag| **flag).count()).unwrap_or(0);
    let e_count = i64::try_from(edges.len()).unwrap_or(0);
    let f_count = i64::try_from(skin.faces.len()).unwrap_or(0);
    let euler = v_count - e_count + f_count;
    assert_eq!(
        euler, expected_euler,
        "{label}: V={v_count} E={e_count} F={f_count} euler={euler} != {expected_euler}"
    );
    let weight = skin.weight();
    assert!(
        weight.volume > 0.0,
        "{label}: expected positive signed volume, got {}",
        weight.volume
    );
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1].mul_add(b[2], -(a[2] * b[1])),
        a[2].mul_add(b[0], -(a[0] * b[2])),
        a[0].mul_add(b[1], -(a[1] * b[0])),
    ]
}

fn len3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

fn rot_matrix(axis: [f64; 3], angle: f64) -> [[f64; 3]; 3] {
    let n = len3(axis);
    let [x, y, z] = [axis[0] / n, axis[1] / n, axis[2] / n];
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

fn xform(rot: [[f64; 3]; 3], shift: [f64; 3], p: [f64; 3]) -> [f64; 3] {
    [
        dot3(rot[0], p) + shift[0],
        dot3(rot[1], p) + shift[1],
        dot3(rot[2], p) + shift[2],
    ]
}

fn xform_spine(spine: &Spine, rot: [[f64; 3]; 3], shift: [f64; 3]) -> Spine {
    let segments = spine
        .segments
        .iter()
        .map(|seg| match *seg {
            SpineSeg::Line { to } => SpineSeg::Line {
                to: xform(rot, shift, to),
            },
            SpineSeg::Arc3 { mid, to } => SpineSeg::Arc3 {
                mid: xform(rot, shift, mid),
                to: xform(rot, shift, to),
            },
            SpineSeg::Cubic { c1, c2, to } => SpineSeg::Cubic {
                c1: xform(rot, shift, c1),
                c2: xform(rot, shift, c2),
                to: xform(rot, shift, to),
            },
        })
        .collect();
    Spine {
        start: xform(rot, shift, spine.start),
        segments,
        closed: spine.closed,
    }
}

fn straight_bar_spec(radius: f64, length: f64, sides: usize) -> SweepSpec {
    SweepSpec {
        profile: SweepProfile::Circle { radius, sides },
        spine: Spine {
            start: [0.0, 0.0, 0.0],
            segments: vec![SpineSeg::Line {
                to: [length, 0.0, 0.0],
            }],
            closed: false,
        },
        scale_end: 1.0,
        twist_rad: 0.0,
    }
}

fn elbow_spine(bend_r: f64) -> Spine {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    Spine {
        start: [bend_r, 0.0, 0.0],
        segments: vec![SpineSeg::Arc3 {
            mid: [bend_r * s, bend_r * s, 0.0],
            to: [0.0, bend_r, 0.0],
        }],
        closed: false,
    }
}

fn torus_spine(major_r: f64) -> Spine {
    Spine {
        start: [major_r, 0.0, 0.0],
        segments: vec![
            SpineSeg::Arc3 {
                mid: [0.0, major_r, 0.0],
                to: [-major_r, 0.0, 0.0],
            },
            SpineSeg::Arc3 {
                mid: [0.0, -major_r, 0.0],
                to: [major_r, 0.0, 0.0],
            },
        ],
        closed: true,
    }
}

fn s_curve_spine() -> Spine {
    Spine {
        start: [0.0, 0.0, 0.0],
        segments: vec![SpineSeg::Cubic {
            c1: [35.0, 55.0, 0.0],
            c2: [65.0, -55.0, 0.0],
            to: [100.0, 0.0, 0.0],
        }],
        closed: false,
    }
}

#[test]
fn manifold_and_euler_characteristic_across_all_sweeps() {
    let tol = 0.05;

    let straight = sweep_skin(&straight_bar_spec(8.0, 60.0, 32), tol).unwrap();
    check_manifold(&straight, 2, "straight_bar");

    let elbow = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Circle {
                radius: 8.0,
                sides: 32,
            },
            spine: elbow_spine(50.0),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        tol,
    )
    .unwrap();
    check_manifold(&elbow, 2, "elbow_90");

    let conduit = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Circle {
                radius: 5.0,
                sides: 24,
            },
            spine: s_curve_spine(),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        tol,
    )
    .unwrap();
    check_manifold(&conduit, 2, "s_curve_conduit");

    let torus = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Circle {
                radius: 10.0,
                sides: 32,
            },
            spine: torus_spine(50.0),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        tol,
    )
    .unwrap();
    check_manifold(&torus, 0, "closed_torus");

    let limb = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Rect {
                width: 14.0,
                height: 10.0,
                fillet_r: 3.0,
            },
            spine: Spine {
                start: [0.0, 0.0, 0.0],
                segments: vec![SpineSeg::Cubic {
                    c1: [30.0, 12.0, 5.0],
                    c2: [70.0, -8.0, 12.0],
                    to: [110.0, 0.0, 18.0],
                }],
                closed: false,
            },
            scale_end: 0.65,
            twist_rad: 0.4,
        },
        tol,
    )
    .unwrap();
    check_manifold(&limb, 2, "tapered_rounded_rect_limb");

    let hollow_curved = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Tube {
                outer_r: 10.0,
                inner_r: 6.0,
                sides: 32,
            },
            spine: elbow_spine(50.0),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        tol,
    )
    .unwrap();
    check_manifold(&hollow_curved, 0, "hollow_curved_tube");

    let twisted_poly = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Polygon {
                points: vec![
                    [8.0, -5.0],
                    [8.0, 5.0],
                    [0.0, 9.0],
                    [-8.0, 5.0],
                    [-8.0, -5.0],
                ],
            },
            spine: Spine {
                start: [0.0, 0.0, 0.0],
                segments: vec![SpineSeg::Line {
                    to: [80.0, 0.0, 0.0],
                }],
                closed: false,
            },
            scale_end: 1.0,
            twist_rad: PI * 0.5,
        },
        0.5,
    )
    .unwrap();
    check_manifold(&twisted_poly, 2, "twisted_polygon_bar");
}

#[test]
fn straight_cylinder_matches_analytical_volume_and_area() {
    let r = 12.0;
    let length = 85.0;
    let sides = 128;
    let skin = sweep_skin(&straight_bar_spec(r, length, sides), 0.1).unwrap();
    let weight = skin.weight();
    let expected_vol = PI * r * r * length;
    let expected_area = 2.0 * PI * r * length + 2.0 * PI * r * r;
    let vol_err = (weight.volume / expected_vol - 1.0).abs();
    let area_err = (weight.area / expected_area - 1.0).abs();
    assert!(vol_err < 0.002, "cylinder vol err={vol_err}");
    assert!(area_err < 0.002, "cylinder area err={area_err}");

    let (poly_area, poly_perim) = polygon_area_and_perimeter(r, sides);
    let exact_poly_vol = poly_area * length;
    let exact_poly_area = poly_perim * length + 2.0 * poly_area;
    assert!((weight.volume / exact_poly_vol - 1.0).abs() < 1e-12);
    assert!((weight.area / exact_poly_area - 1.0).abs() < 1e-12);
}

#[test]
fn elbow_pipe_matches_pappus_volume() {
    let bend_r = 60.0;
    let pipe_r = 10.0;
    let sides = 64;
    let skin = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Circle {
                radius: pipe_r,
                sides,
            },
            spine: elbow_spine(bend_r),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        0.02,
    )
    .unwrap();
    check_manifold(&skin, 2, "pappus_elbow");
    let weight = skin.weight();
    let expected_vol = PI * pipe_r * pipe_r * (FRAC_PI_2 * bend_r);
    let err = (weight.volume / expected_vol - 1.0).abs();
    assert!(
        err < 0.01,
        "elbow volume {} vs Pappus {expected_vol} (err={err})",
        weight.volume
    );
}

#[test]
fn closed_torus_matches_pappus_volume_and_area() {
    let major_r = 55.0;
    let minor_r = 12.0;
    let sides = 64;
    let skin = sweep_skin(
        &SweepSpec {
            profile: SweepProfile::Circle {
                radius: minor_r,
                sides,
            },
            spine: torus_spine(major_r),
            scale_end: 1.0,
            twist_rad: 0.0,
        },
        0.02,
    )
    .unwrap();
    check_manifold(&skin, 0, "pappus_torus");
    let weight = skin.weight();
    let expected_vol = 2.0 * PI * PI * major_r * minor_r * minor_r;
    let expected_area = 4.0 * PI * PI * major_r * minor_r;
    let vol_err = (weight.volume / expected_vol - 1.0).abs();
    let area_err = (weight.area / expected_area - 1.0).abs();
    assert!(vol_err < 0.01, "torus vol err={vol_err}");
    assert!(area_err < 0.01, "torus area err={area_err}");
}

#[test]
fn hollow_tube_volume_equals_outer_minus_inner() {
    let tol = 0.05;
    let outer_r = 12.0;
    let inner_r = 7.0;
    let sides = 48;

    for (label, spine) in [
        (
            "straight_tube",
            Spine {
                start: [0.0, 0.0, 0.0],
                segments: vec![SpineSeg::Line {
                    to: [70.0, 0.0, 0.0],
                }],
                closed: false,
            },
        ),
        ("curved_tube", elbow_spine(55.0)),
    ] {
        let tube = sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Tube {
                    outer_r,
                    inner_r,
                    sides,
                },
                spine: spine.clone(),
                scale_end: 1.0,
                twist_rad: 0.0,
            },
            tol,
        )
        .unwrap();
        let outer = sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Circle {
                    radius: outer_r,
                    sides,
                },
                spine: spine.clone(),
                scale_end: 1.0,
                twist_rad: 0.0,
            },
            tol,
        )
        .unwrap();
        let inner = sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Circle {
                    radius: inner_r,
                    sides,
                },
                spine,
                scale_end: 1.0,
                twist_rad: 0.0,
            },
            tol,
        )
        .unwrap();
        check_manifold(&tube, 0, label);
        let diff = outer.weight().volume - inner.weight().volume;
        let rel_err = (tube.weight().volume - diff).abs() / diff;
        assert!(
            rel_err < 1e-11,
            "{label}: tube vol {} != outer-inner {diff} (rel={rel_err})",
            tube.weight().volume
        );
    }
}

#[test]
fn bishop_frame_continuity_through_inflection_point() {
    let frames = s_curve_spine().bishop_frames(0.05).unwrap();
    assert!(frames.len() >= 16, "expected dense sampling on S-curve");
    for frame in &frames {
        assert!((len3(frame.tangent) - 1.0).abs() < 1e-12);
        assert!((len3(frame.normal) - 1.0).abs() < 1e-12);
        assert!((len3(frame.binormal) - 1.0).abs() < 1e-12);
        assert!(dot3(frame.tangent, frame.normal).abs() < 1e-12);
        assert!(dot3(frame.tangent, frame.binormal).abs() < 1e-12);
        assert!(dot3(frame.normal, frame.binormal).abs() < 1e-12);
        let expected_b = cross3(frame.tangent, frame.normal);
        assert!(
            len3([
                expected_b[0] - frame.binormal[0],
                expected_b[1] - frame.binormal[1],
                expected_b[2] - frame.binormal[2],
            ]) < 1e-12
        );
    }
    for pair in frames.windows(2) {
        if let [a, b] = pair {
            let align = dot3(a.normal, b.normal);
            assert!(
                align > 0.9,
                "bishop normal jumped across inflection: dot={align}"
            );
        }
    }
}

#[test]
fn se3_rigid_motion_preserves_volume_and_area() {
    let base_spine = Spine {
        start: [0.0, 0.0, 0.0],
        segments: vec![
            SpineSeg::Line {
                to: [30.0, 0.0, 0.0],
            },
            SpineSeg::Arc3 {
                mid: [50.0, 20.0, 0.0],
                to: [30.0, 40.0, 0.0],
            },
            SpineSeg::Cubic {
                c1: [0.0, 40.0, 15.0],
                c2: [-20.0, 70.0, 35.0],
                to: [10.0, 90.0, 50.0],
            },
        ],
        closed: false,
    };
    let shift = [500.0, -300.0, 200.0];
    let rot = rot_matrix([0.3, -0.7, 0.6], 1.23);
    let moved_spine = xform_spine(&base_spine, rot, shift);
    let profile = SweepProfile::Circle {
        radius: 6.0,
        sides: 32,
    };
    let base = sweep_skin(
        &SweepSpec {
            profile: profile.clone(),
            spine: base_spine,
            scale_end: 0.8,
            twist_rad: 0.3,
        },
        0.05,
    )
    .unwrap();
    let moved = sweep_skin(
        &SweepSpec {
            profile,
            spine: moved_spine,
            scale_end: 0.8,
            twist_rad: 0.3,
        },
        0.05,
    )
    .unwrap();
    let wb = base.weight();
    let wm = moved.weight();
    let vol_rel = (wm.volume - wb.volume).abs() / wb.volume;
    let area_rel = (wm.area - wb.area).abs() / wb.area;
    assert!(
        vol_rel < 1e-9,
        "SE(3) volume drift: base={} moved={} rel={vol_rel}",
        wb.volume,
        wm.volume
    );
    assert!(
        area_rel < 1e-9,
        "SE(3) area drift: base={} moved={} rel={area_rel}",
        wb.area,
        wm.area
    );
}

#[test]
fn self_intersecting_tight_bend_is_rejected() {
    let spec = SweepSpec {
        profile: SweepProfile::Circle {
            radius: 20.0,
            sides: 32,
        },
        spine: elbow_spine(10.0),
        scale_end: 1.0,
        twist_rad: 0.0,
    };
    let err = sweep_skin(&spec, 0.05).unwrap_err();
    assert!(
        matches!(err, SweepError::SelfIntersectingBend { bend_radius, profile_radius }
            if bend_radius < 10.5 && (profile_radius - 20.0).abs() < 1e-9),
        "unexpected error: {err:?}"
    );
}

#[test]
fn invalid_inputs_return_typed_errors() {
    let empty = Spine {
        start: [0.0, 0.0, 0.0],
        segments: Vec::new(),
        closed: false,
    };
    assert_eq!(empty.sample(0.1), Err(SweepError::EmptySpine));

    let non_finite = Spine {
        start: [f64::NAN, 0.0, 0.0],
        segments: vec![SpineSeg::Line {
            to: [1.0, 0.0, 0.0],
        }],
        closed: false,
    };
    assert_eq!(non_finite.sample(0.1), Err(SweepError::NonFinite));

    let zero_seg = Spine {
        start: [1.0, 2.0, 3.0],
        segments: vec![SpineSeg::Line {
            to: [1.0, 2.0, 3.0],
        }],
        closed: false,
    };
    assert_eq!(zero_seg.sample(0.1), Err(SweepError::DegenerateSegment));

    let open_loop = Spine {
        start: [0.0, 0.0, 0.0],
        segments: vec![
            SpineSeg::Line {
                to: [10.0, 0.0, 0.0],
            },
            SpineSeg::Line {
                to: [10.0, 10.0, 0.0],
            },
        ],
        closed: true,
    };
    assert_eq!(open_loop.sample(0.1), Err(SweepError::OpenClosedLoop));

    assert_eq!(
        elbow_spine(20.0).sample(0.0),
        Err(SweepError::InvalidTolerance)
    );
    assert!(matches!(
        sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Tube {
                    outer_r: 5.0,
                    inner_r: 5.0,
                    sides: 16,
                },
                spine: elbow_spine(40.0),
                scale_end: 1.0,
                twist_rad: 0.0,
            },
            0.1,
        ),
        Err(SweepError::InvalidProfile(_))
    ));
    assert_eq!(
        sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Circle {
                    radius: 4.0,
                    sides: 16,
                },
                spine: elbow_spine(40.0),
                scale_end: 0.0,
                twist_rad: 0.0,
            },
            0.1,
        ),
        Err(SweepError::InvalidScale)
    );
    assert_eq!(
        sweep_skin(
            &SweepSpec {
                profile: SweepProfile::Circle {
                    radius: 4.0,
                    sides: 16,
                },
                spine: elbow_spine(40.0),
                scale_end: 1.0,
                twist_rad: f64::INFINITY,
            },
            0.1,
        ),
        Err(SweepError::InvalidTwist)
    );
}
