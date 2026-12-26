use std::f64::consts::{PI, TAU};

use super::{
    CAST_IRON_MIN_WALL_MM, CastIssue, DEFAULT_HOT_SPOT_RATIO, DEFAULT_MAX_TILT_DEG,
    HEAVY_ASSEMBLY_KG, InertiaTensor, LiftingIssue, ManifoldIssue, MassPart, SumpIssue, SumpSpec,
    WallSample, prove_castability, prove_lifting, prove_lifting_default, prove_manifold,
    prove_sump, prove_sump_with_spec,
};
use crate::body::{Body, Leaf, Trim};
use crate::outline::{Outline, Vertex};
use crate::shape::Shape;
use crate::vector::{Box3, Pose, V3};

fn rect_block(path: &str, w: f64, d: f64, h: f64) -> Body {
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (w, 0.0), (w, d), (0.0, d)]),
        length: h,
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(path, shape, Pose::default())],
    }
}

fn rod_shape(radius: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    }
}

fn angled_normal(draft_deg: f64, pull: V3, side: V3) -> V3 {
    let rad = draft_deg.to_radians();
    (side * rad.cos() + pull * rad.sin()).unit()
}

#[test]
fn manifold_passes_extruded_box_and_hole() {
    let solid = Leaf::new(
        "box",
        Shape::Extrude {
            outline: Outline::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)]),
            length: 40.0,
        },
        Pose::default(),
    );
    let hole = Leaf::new(
        "bore",
        Shape::Extrude {
            outline: Outline::circle(50.0, 25.0, 10.0),
            length: 40.0,
        },
        Pose::default(),
    )
    .hole();
    let body = Body {
        path: "housing".to_owned(),
        leaves: vec![solid, hole],
    };

    let report = prove_manifold(&body);
    assert!(report.passed);
    assert!(report.watertight);
    assert_eq!(report.leaf_count, 2);
    assert_eq!(report.solid_leaf_count, 1);
    assert_eq!(report.cut_leaf_count, 1);
    assert_eq!(report.non_finite_count, 0);
    assert!(report.issues.is_empty());
    assert!((report.solid_volume - 200_000.0).abs() < 1e-6);
    assert!((report.cut_volume - PI * 100.0 * 40.0).abs() < 1e-3);
    assert!(report.bounds.is_some());
}

#[test]
fn manifold_passes_turned_cylinder_and_partial_turn() {
    let full = Body {
        path: "shaft".to_owned(),
        leaves: vec![Leaf::new("rod", rod_shape(20.0, 100.0), Pose::default())],
    };
    let report = prove_manifold(&full);
    assert!(report.passed);
    assert!((report.solid_volume - PI * 400.0 * 100.0).abs() < 1e-3);

    let ring = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 10.0), (30.0, 10.0), (30.0, 20.0), (0.0, 20.0)]),
        sweep: PI,
    };
    let half_ring = Body {
        path: "collar".to_owned(),
        leaves: vec![Leaf::new("half", ring, Pose::default())],
    };
    let half_report = prove_manifold(&half_ring);
    assert!(half_report.passed);
    assert!((half_report.solid_volume - 0.5 * PI * (400.0 - 100.0) * 30.0).abs() < 1e-3);
}

#[test]
fn manifold_passes_bulged_turn_profile() {
    let semi = Shape::Turn {
        outline: Outline {
            vertices: vec![
                Vertex {
                    x: -10.0,
                    y: 0.0,
                    bulge: 0.0,
                },
                Vertex {
                    x: 10.0,
                    y: 0.0,
                    bulge: 1.0,
                },
            ],
        },
        sweep: TAU,
    };
    let sphere = Body {
        path: "ball".to_owned(),
        leaves: vec![Leaf::new("s", semi, Pose::default())],
    };
    let report = prove_manifold(&sphere);
    assert!(report.passed);
    let expected = (4.0 / 3.0) * PI * 1000.0;
    assert!(
        (report.solid_volume - expected).abs() < 1e-2,
        "got {} expected {}",
        report.solid_volume,
        expected
    );
}

#[test]
fn manifold_rejects_empty_and_cut_only_bodies() {
    let empty = Body {
        path: "empty".to_owned(),
        leaves: Vec::new(),
    };
    let r_empty = prove_manifold(&empty);
    assert!(!r_empty.passed);
    assert!(!r_empty.watertight);
    assert!(r_empty.issues.contains(&ManifoldIssue::EmptyBody));

    let cut_only = Body {
        path: "cut".to_owned(),
        leaves: vec![Leaf::new("c", rod_shape(10.0, 20.0), Pose::default()).hole()],
    };
    let r_cut = prove_manifold(&cut_only);
    assert!(!r_cut.passed);
    assert!(r_cut.issues.contains(&ManifoldIssue::NoSolidLeaf));
    assert!(r_cut.issues.contains(&ManifoldIssue::InvalidBounds));
}

#[test]
fn manifold_rejects_nan_and_inf_coordinates() {
    let mut bad_pose = rect_block("nan_pose", 10.0, 10.0, 10.0);
    if let Some(leaf) = bad_pose.leaves.first_mut() {
        leaf.pose.at.x = f64::NAN;
    }
    let report = prove_manifold(&bad_pose);
    assert!(!report.passed);
    assert!(report.non_finite_count > 0);
    assert!(report.issues.contains(&ManifoldIssue::NonFiniteCoord));

    let inf_shape = Body {
        path: "inf".to_owned(),
        leaves: vec![Leaf::new(
            "l",
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (f64::INFINITY, 0.0), (10.0, 10.0)]),
                length: 5.0,
            },
            Pose::default(),
        )],
    };
    let r_inf = prove_manifold(&inf_shape);
    assert!(!r_inf.passed);
    assert!(r_inf.non_finite_count > 0);
    assert!(r_inf.issues.contains(&ManifoldIssue::NonFiniteCoord));
}

#[test]
fn manifold_rejects_degenerate_shapes_and_negative_turn_radius() {
    let zero_len = Body {
        path: "flat".to_owned(),
        leaves: vec![Leaf::new(
            "f",
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]),
                length: 0.0,
            },
            Pose::default(),
        )],
    };
    let r_flat = prove_manifold(&zero_len);
    assert!(!r_flat.passed);
    assert!(r_flat.issues.contains(&ManifoldIssue::NonPositiveVolume));

    let open = Body {
        path: "open".to_owned(),
        leaves: vec![Leaf::new(
            "o",
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0)]),
                length: 5.0,
            },
            Pose::default(),
        )],
    };
    let r_open = prove_manifold(&open);
    assert!(!r_open.passed);
    assert!(r_open.issues.contains(&ManifoldIssue::OpenOutline));

    let bad_sweep = Body {
        path: "sweep".to_owned(),
        leaves: vec![Leaf::new(
            "s",
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 1.0), (5.0, 1.0), (5.0, 3.0), (0.0, 3.0)]),
                sweep: TAU + 1.0,
            },
            Pose::default(),
        )],
    };
    let r_sweep = prove_manifold(&bad_sweep);
    assert!(!r_sweep.passed);
    assert!(r_sweep.issues.contains(&ManifoldIssue::InvalidSweep));

    let neg_r = Body {
        path: "neg_r".to_owned(),
        leaves: vec![Leaf::new(
            "n",
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, -2.0), (5.0, -2.0), (5.0, 3.0), (0.0, 3.0)]),
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let r_neg = prove_manifold(&neg_r);
    assert!(!r_neg.passed);
    assert!(r_neg.issues.contains(&ManifoldIssue::NegativeTurnRadius));

    let bad_trim = Leaf::new(
        "parent",
        Shape::Extrude {
            outline: Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]),
            length: 10.0,
        },
        Pose::default(),
    )
    .trimmed(&[Trim {
        shape: Shape::Extrude {
            outline: Outline::polygon(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)]),
            length: 0.0,
        },
        pose: Pose::default(),
        kind: crate::kind::FeatureKind::Plain,
    }]);
    let r_trim = prove_manifold(&Body {
        path: "trimmed".to_owned(),
        leaves: vec![bad_trim],
    });
    assert!(!r_trim.passed);
    assert!(r_trim.issues.contains(&ManifoldIssue::NonPositiveVolume));
}

#[test]
fn manifold_rejects_degenerate_pose_and_duplicate_vertex() {
    let mut bad_pose = rect_block("deg_pose", 10.0, 10.0, 10.0);
    if let Some(leaf) = bad_pose.leaves.first_mut() {
        leaf.pose = Pose {
            at: V3::default(),
            x: V3::X,
            y: V3::X,
            z: V3::new(0.0, 0.0, 0.0),
        };
    }
    let r_pose = prove_manifold(&bad_pose);
    assert!(!r_pose.passed);
    assert!(r_pose.issues.contains(&ManifoldIssue::InvalidPose));

    let dup_vert = Body {
        path: "dup".to_owned(),
        leaves: vec![Leaf::new(
            "d",
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]),
                length: 5.0,
            },
            Pose::default(),
        )],
    };
    let r_dup = prove_manifold(&dup_vert);
    assert!(!r_dup.passed);
    assert!(r_dup.issues.contains(&ManifoldIssue::DegenerateEdge));
}

#[test]
fn lifting_passes_exact_cg_parallel_axis_and_tilt() {
    let p1 = MassPart::box_part(
        "left",
        20.0,
        V3::new(-0.5, 0.0, 0.0),
        V3::new(1.0, 2.0, 3.0),
    );
    let p2 = MassPart::box_part(
        "right",
        20.0,
        V3::new(0.5, 0.0, 0.0),
        V3::new(1.0, 2.0, 3.0),
    );
    let report = prove_lifting_default(&[p1, p2], V3::new(0.0, 0.0, 2.0));

    assert!(report.passed);
    assert!(report.requires_lifting_lug);
    assert!(report.total_mass_kg > HEAVY_ASSEMBLY_KG);
    assert!((report.total_mass_kg - 40.0).abs() < 1e-12);
    assert!(report.cg.size() < 1e-12);
    assert!(report.tilt_deg < 1e-12);
    assert!((report.max_tilt_deg - DEFAULT_MAX_TILT_DEG).abs() < 1e-12);
    assert!(report.issues.is_empty());

    let local = InertiaTensor::box_about_cg(20.0, V3::new(1.0, 2.0, 3.0));
    let expected_ixx = 2.0 * local.ixx;
    let expected_iyy = 2.0 * (local.iyy + 20.0 * 0.25);
    let expected_izz = 2.0 * (local.izz + 20.0 * 0.25);
    assert!((report.inertia.ixx - expected_ixx).abs() < 1e-12);
    assert!((report.inertia.iyy - expected_iyy).abs() < 1e-12);
    assert!((report.inertia.izz - expected_izz).abs() < 1e-12);
    assert!(report.inertia.ixy.abs() < 1e-12);
    assert!(report.inertia.ixz.abs() < 1e-12);
    assert!(report.inertia.iyz.abs() < 1e-12);
}

#[test]
fn lifting_computes_products_of_inertia_and_light_assembly_flag() {
    let a = MassPart::point("a", 10.0, V3::new(1.0, 2.0, 0.0));
    let b = MassPart::point("b", 10.0, V3::new(-1.0, -2.0, 0.0));
    let lug = V3::new(0.05, 0.0, 1.0);
    let report = prove_lifting(&[a, b], lug, 5.0);

    assert!(report.passed);
    assert!(!report.requires_lifting_lug);
    assert!((report.inertia.ixx - 80.0).abs() < 1e-12);
    assert!((report.inertia.iyy - 20.0).abs() < 1e-12);
    assert!((report.inertia.izz - 100.0).abs() < 1e-12);
    assert!((report.inertia.ixy + 40.0).abs() < 1e-12);
    let expected_tilt = 0.05_f64.atan2(1.0).to_degrees();
    assert!((report.tilt_deg - expected_tilt).abs() < 1e-9);
}

#[test]
fn lifting_rejects_excessive_tilt_and_lug_below_cg() {
    let parts = [MassPart::box_part(
        "block",
        50.0,
        V3::new(0.0, 0.0, 0.0),
        V3::new(0.5, 0.5, 0.5),
    )];

    let r_tilt = prove_lifting(&parts, V3::new(0.2, 0.0, 1.0), 5.0);
    assert!(!r_tilt.passed);
    assert!(r_tilt.tilt_deg > 5.0);
    assert!(r_tilt.issues.contains(&LiftingIssue::TiltExceeded));

    let r_below = prove_lifting(&parts, V3::new(0.0, 0.0, -0.5), 5.0);
    assert!(!r_below.passed);
    assert!(r_below.issues.contains(&LiftingIssue::LugNotAboveCg));
    assert!((r_below.tilt_deg - 180.0).abs() < 1e-9);

    let r_level = prove_lifting(&parts, V3::new(0.5, 0.0, 0.0), 5.0);
    assert!(!r_level.passed);
    assert!(r_level.issues.contains(&LiftingIssue::LugNotAboveCg));
}

#[test]
fn lifting_rejects_invalid_inputs() {
    let r_empty = prove_lifting(&[], V3::new(0.0, 0.0, 1.0), 5.0);
    assert!(!r_empty.passed);
    assert!(r_empty.issues.contains(&LiftingIssue::EmptyAssembly));

    let neg_mass = [MassPart::point("m", -5.0, V3::default())];
    let r_mass = prove_lifting(&neg_mass, V3::new(0.0, 0.0, 1.0), 5.0);
    assert!(!r_mass.passed);
    assert!(r_mass.issues.contains(&LiftingIssue::NonPositiveMass));

    let nan_part = [MassPart::point("n", 10.0, V3::new(f64::NAN, 0.0, 0.0))];
    let r_nan = prove_lifting(&nan_part, V3::new(0.0, 0.0, 1.0), 5.0);
    assert!(!r_nan.passed);
    assert!(r_nan.issues.contains(&LiftingIssue::NonFiniteInput));

    let bad_inertia = [MassPart {
        name: "bad".to_owned(),
        mass_kg: 10.0,
        cg: V3::default(),
        local_inertia: InertiaTensor {
            ixx: -1.0,
            ..InertiaTensor::default()
        },
    }];
    let r_in = prove_lifting(&bad_inertia, V3::new(0.0, 0.0, 1.0), 5.0);
    assert!(!r_in.passed);
    assert!(r_in.issues.contains(&LiftingIssue::NegativeLocalInertia));

    let ok_part = [MassPart::point("ok", 10.0, V3::default())];
    let r_lim = prove_lifting(&ok_part, V3::new(0.0, 0.0, 1.0), 0.0);
    assert!(!r_lim.passed);
    assert!(r_lim.issues.contains(&LiftingIssue::InvalidTiltLimit));
}

#[test]
fn sump_passes_valid_volume_immersion_and_drain() {
    let cavity = Box3 {
        low: V3::new(0.0, 0.0, -50.0),
        high: V3::new(300.0, 200.0, 150.0),
    };
    let report = prove_sump(cavity, 10.0, -2.0, 10.0, -50.0);
    assert!(report.passed);
    assert!((report.oil_volume_liters - 3.6).abs() < 1e-9);
    assert!((report.cavity_volume_liters - 12.0).abs() < 1e-9);
    assert!((report.immersion_mm - 12.0).abs() < 1e-9);
    assert!((report.immersion_ratio - 1.2).abs() < 1e-9);
    assert!(report.drain_offset_mm.abs() < 1e-9);
    assert!(report.issues.is_empty());

    let spec = SumpSpec {
        min_oil_liters: 3.0,
        min_immersion_ratio: 0.7,
        max_immersion_ratio: 2.0,
        drain_tol_mm: 0.5,
    };
    let r_spec = prove_sump_with_spec(cavity, 10.0, -2.0, 10.0, -49.6, spec);
    assert!(r_spec.passed);
}

#[test]
fn sump_rejects_under_over_immersion_low_volume_and_high_drain() {
    let cavity = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(200.0, 200.0, 150.0),
    };

    let r_under = prove_sump(cavity, 50.0, 45.0, 10.0, 0.0);
    assert!(!r_under.passed);
    assert!(r_under.issues.contains(&SumpIssue::GearUnderImmersed));

    let r_over = prove_sump(cavity, 80.0, 50.0, 10.0, 0.0);
    assert!(!r_over.passed);
    assert!(r_over.issues.contains(&SumpIssue::GearOverImmersed));

    let r_drain = prove_sump(cavity, 50.0, 40.0, 10.0, 5.0);
    assert!(!r_drain.passed);
    assert!(r_drain.issues.contains(&SumpIssue::DrainNotAtLowestZ));

    let r_drain_below = prove_sump(cavity, 50.0, 40.0, 10.0, -5.0);
    assert!(!r_drain_below.passed);
    assert!(r_drain_below.issues.contains(&SumpIssue::DrainNotAtLowestZ));

    let spec = SumpSpec {
        min_oil_liters: 5.0,
        ..SumpSpec::default()
    };
    let r_vol = prove_sump_with_spec(cavity, 50.0, 40.0, 10.0, 0.0, spec);
    assert!(!r_vol.passed);
    assert!(r_vol.issues.contains(&SumpIssue::InsufficientOilVolume));

    let r_out = prove_sump(cavity, 200.0, 190.0, 10.0, 0.0);
    assert!(!r_out.passed);
    assert!(r_out.issues.contains(&SumpIssue::OilOutsideCavity));

    let r_nan = prove_sump(cavity, f64::NAN, 40.0, 10.0, 0.0);
    assert!(!r_nan.passed);
    assert!(r_nan.issues.contains(&SumpIssue::NonFiniteInput));
}

#[test]
fn sump_rejects_invalid_cavity_tooth_and_spec() {
    let flat = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(100.0, 100.0, 0.0),
    };
    let r_flat = prove_sump(flat, 0.0, 0.0, 10.0, 0.0);
    assert!(!r_flat.passed);
    assert!(r_flat.issues.contains(&SumpIssue::InvalidCavity));

    let ok_box = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(100.0, 100.0, 100.0),
    };
    let r_tooth = prove_sump(ok_box, 50.0, 40.0, 0.0, 0.0);
    assert!(!r_tooth.passed);
    assert!(r_tooth.issues.contains(&SumpIssue::InvalidToothHeight));

    let bad_spec = SumpSpec {
        min_oil_liters: -1.0,
        min_immersion_ratio: 2.5,
        max_immersion_ratio: 1.0,
        drain_tol_mm: -0.1,
    };
    let r_spec = prove_sump_with_spec(ok_box, 50.0, 40.0, 10.0, 0.0, bad_spec);
    assert!(!r_spec.passed);
    assert!(r_spec.issues.contains(&SumpIssue::InvalidSpec));
}

#[test]
fn castability_passes_valid_cast_iron_walls_and_draft() {
    let pull = V3::Z;
    let walls = [
        WallSample::new("side_a", 10.0, angled_normal(2.5, pull, V3::X)),
        WallSample::new("side_b", 12.0, angled_normal(3.0, pull, -V3::X)).with_junction(18.0),
        WallSample::new("top", 10.0, V3::Z),
    ];
    let report = prove_castability(&walls, pull, CAST_IRON_MIN_WALL_MM, 1.5);
    assert!(report.passed);
    assert_eq!(report.wall_count, 3);
    assert!((report.min_wall_found_mm - 10.0).abs() < 1e-9);
    assert!((report.max_wall_found_mm - 12.0).abs() < 1e-9);
    assert!((report.min_draft_found_deg - 2.5).abs() < 1e-9);
    assert!(report.max_hot_spot_ratio <= DEFAULT_HOT_SPOT_RATIO);
    assert!(report.thin_walls.is_empty());
    assert!(report.hot_spots.is_empty());
    assert!(report.undercuts.is_empty());
    assert!(report.insufficient_draft.is_empty());
    assert!(report.issues.is_empty());
}

#[test]
fn castability_rejects_thin_wall_hot_spot_undercut_and_shallow_draft() {
    let pull = V3::Z;
    let walls = [
        WallSample::new("thin", 5.0, angled_normal(2.0, pull, V3::X)),
        WallSample::new("boss", 14.0, angled_normal(2.0, pull, V3::Y)),
        WallSample::new("junction", 10.0, angled_normal(2.0, pull, -V3::X)).with_junction(25.0),
        WallSample::new("undercut", 9.0, angled_normal(-3.0, pull, -V3::Y)),
        WallSample::new("shallow", 9.0, angled_normal(0.5, pull, V3::X)),
    ];
    let report = prove_castability(&walls, pull, CAST_IRON_MIN_WALL_MM, 1.5);
    assert!(!report.passed);
    assert_eq!(report.thin_walls, vec!["thin"]);
    assert_eq!(report.undercuts, vec!["undercut"]);
    assert_eq!(report.insufficient_draft, vec!["shallow"]);
    assert!(report.hot_spots.iter().any(|h| h.wall_id == "boss"));
    assert!(report.hot_spots.iter().any(|h| h.wall_id == "junction"));
    assert!(report.issues.contains(&CastIssue::ThinWall));
    assert!(report.issues.contains(&CastIssue::HotSpotJunction));
    assert!(report.issues.contains(&CastIssue::Undercut));
    assert!(report.issues.contains(&CastIssue::InsufficientDraft));
    assert!(report.min_draft_found_deg < 0.0);
    assert!(report.max_hot_spot_ratio > DEFAULT_HOT_SPOT_RATIO);
}

#[test]
fn castability_rejects_invalid_inputs() {
    let r_empty = prove_castability(&[], V3::Z, 8.0, 1.0);
    assert!(!r_empty.passed);
    assert!(r_empty.issues.contains(&CastIssue::EmptyWalls));

    let wall = [WallSample::new("w", 10.0, V3::Z)];
    let r_pull = prove_castability(&wall, V3::default(), 8.0, 1.0);
    assert!(!r_pull.passed);
    assert!(r_pull.issues.contains(&CastIssue::InvalidPullDir));

    let r_nan = prove_castability(&wall, V3::new(f64::NAN, 0.0, 1.0), 8.0, 1.0);
    assert!(!r_nan.passed);
    assert!(r_nan.issues.contains(&CastIssue::NonFiniteInput));

    let zero_norm = [WallSample::new("z", 10.0, V3::default())];
    let r_norm = prove_castability(&zero_norm, V3::Z, 8.0, 1.0);
    assert!(!r_norm.passed);
    assert!(r_norm.issues.contains(&CastIssue::InvalidNormal));

    let r_spec = prove_castability(&wall, V3::Z, 0.0, 95.0);
    assert!(!r_spec.passed);
    assert!(r_spec.issues.contains(&CastIssue::InvalidWallSpec));
    assert!(r_spec.issues.contains(&CastIssue::InvalidDraftSpec));
}
