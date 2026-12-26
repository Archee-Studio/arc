use std::f64::consts::TAU;

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use crate::body::{Body, Leaf, Trim};
use crate::outline::Outline;
use crate::shape::Shape;
use crate::vector::{Pose, V3};

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5349_4d44),
        ..ProptestConfig::default()
    })]

    #[test]
    fn batch4_contains_matches_scalar_across_shapes_poses_trims_and_cuts(
        kind in 0_u8..4,
        angle in -std::f64::consts::PI..std::f64::consts::PI,
        ox in -10.0_f64..10.0,
        oy in -10.0_f64..10.0,
        oz in -10.0_f64..10.0,
        p0 in (-25.0_f64..25.0, -25.0_f64..25.0, -25.0_f64..25.0),
        p1 in (-25.0_f64..25.0, -25.0_f64..25.0, -25.0_f64..25.0),
        p2 in (-25.0_f64..25.0, -25.0_f64..25.0, -25.0_f64..25.0),
        p3 in (-25.0_f64..25.0, -25.0_f64..25.0, -25.0_f64..25.0),
    ) {
        let shape = match kind {
            0 => Shape::Extrude {
                outline: Outline::polygon(&[(-5.0, -4.0), (7.0, -4.0), (7.0, 6.0), (-5.0, 6.0)]),
                length: 14.0,
            },
            1 => Shape::Extrude {
                outline: Outline::circle(1.0, -2.0, 6.5),
                length: 12.0,
            },
            2 => Shape::Turn {
                outline: Outline::polygon(&[(0.0, 2.0), (16.0, 2.0), (16.0, 8.0), (0.0, 8.0)]),
                sweep: TAU,
            },
            _ => Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (12.0, 7.0), (3.0, 9.0), (-2.0, 5.0)]),
                length: 11.0,
            },
        };
        let pose = Pose::shift(V3::new(ox, oy, oz)).then(&Pose::about_x(angle));
        let trim = Trim {
            shape: Shape::Extrude {
                outline: Outline::circle(0.0, 0.0, 2.0),
                length: 6.0,
            },
            pose: Pose::shift(V3::new(3.0, 0.0, 0.0)),
            kind: crate::FeatureKind::Plain,
        };
        let solid = Leaf::new("s", shape, pose).trimmed(&[trim]);
        let cut = Leaf::new(
            "c",
            Shape::Extrude {
                outline: Outline::circle(0.0, 0.0, 2.5),
                length: 20.0,
            },
            Pose::shift(V3::new(ox + 1.0, oy, oz)),
        )
        .hole();
        let pts = [
            V3::new(p0.0, p0.1, p0.2),
            V3::new(p1.0, p1.1, p1.2),
            V3::new(p2.0, p2.1, p2.2),
            V3::new(p3.0, p3.1, p3.2),
        ];
        prop_assert_eq!(solid.contains_batch4(pts), pts.map(|p| solid.contains(p)));
        let body = Body {
            path: "b".to_owned(),
            leaves: vec![solid, cut],
        };
        let near = body.near(pts[0], 60.0);
        prop_assert_eq!(near.contains_batch4(pts), pts.map(|p| near.contains(p)));
    }

    #[test]
    fn obb_and_capsule_disjoint_never_has_false_negatives_on_overlapping_leaves(
        k1 in 0_u8..3,
        k2 in 0_u8..3,
        ax1 in -std::f64::consts::PI..std::f64::consts::PI,
        ay1 in -std::f64::consts::PI..std::f64::consts::PI,
        ax2 in -std::f64::consts::PI..std::f64::consts::PI,
        dx in -18.0_f64..18.0,
        dy in -18.0_f64..18.0,
        dz in -18.0_f64..18.0,
    ) {
        let mk = |k: u8| match k {
            0 => Shape::Extrude {
                outline: Outline::polygon(&[(-4.0, -3.0), (5.0, -3.0), (5.0, 4.0), (-4.0, 4.0)]),
                length: 10.0,
            },
            1 => Shape::Extrude {
                outline: Outline::circle(0.5, -0.5, 4.5),
                length: 12.0,
            },
            _ => Shape::Turn {
                outline: Outline::polygon(&[(0.0, 3.0), (12.0, 3.0), (12.0, 6.0), (0.0, 6.0)]),
                sweep: TAU,
            },
        };
        let rot_y = Pose::new(V3::default(), V3::new(ay1.cos(), 0.0, ay1.sin()), V3::Y);
        let la = Leaf::new("a", mk(k1), Pose::about_x(ax1).then(&rot_y));
        let lb = Leaf::new(
            "b",
            mk(k2),
            Pose::shift(V3::new(dx, dy, dz)).then(&Pose::about_x(ax2)),
        );
        if super::leaves_disjoint(&la, &lb, 0.0) {
            for ix in -6..=6 {
                for iy in -6..=6 {
                    let p = V3::new(f64::from(ix) * 1.5, f64::from(iy) * 1.5, dz * 0.5);
                    proptest::prelude::prop_assert!(!(la.contains(p) && lb.contains(p)));
                }
            }
        }
    }
}

#[test]
fn overlap_detects_straddle_across_abutting_solid_leaves() {
    let slab = |x0: f64, x1: f64| Shape::Extrude {
        outline: Outline::polygon(&[(x0, 0.0), (x1, 0.0), (x1, 10.0), (x0, 10.0)]),
        length: 10.0,
    };
    let a = Body {
        path: "a".to_owned(),
        leaves: vec![
            Leaf::new("a.left", slab(0.0, 10.0), Pose::default()),
            Leaf::new("a.right", slab(10.0, 20.0), Pose::default()),
        ],
    };
    let b = Body {
        path: "b".to_owned(),
        leaves: vec![Leaf::new("b.pin", slab(9.96, 10.04), Pose::default())],
    };
    assert!(super::overlap(&a, &b, 0.05).is_some());
}

#[test]
fn skewed_cylinders_overlap_with_two_step_seg_dist_clamp() {
    let cyl = |p0: V3, p1: V3, r: f64| {
        let axis = p1 - p0;
        let len = axis.size();
        let x = axis * (1.0 / len);
        let ref_up = if x.z.abs() < 0.9 { V3::Z } else { V3::Y };
        let y = ref_up.cross(x).unit();
        let z = x.cross(y).unit();
        let outline = Outline::polygon(&[(0.0, 0.0), (len, 0.0), (len, r), (0.0, r)]);
        Leaf::new(
            "cyl",
            Shape::Turn {
                outline,
                sweep: std::f64::consts::TAU,
            },
            Pose { at: p0, x, y, z },
        )
    };
    let a = Body {
        path: "a".to_owned(),
        leaves: vec![cyl(V3::new(0.0, 0.0, 0.0), V3::new(10.0, 0.0, 0.0), 0.6)],
    };
    let b = Body {
        path: "b".to_owned(),
        leaves: vec![cyl(V3::new(5.0, 3.0, 0.0), V3::new(1.0, 1.0, 0.0), 0.6)],
    };
    assert!(super::overlap(&a, &b, 0.0).is_some());
}

#[test]
fn sat_sqrtfree_matches_naive_over_500_random_rotated_boxes() {
    let mut state = 0xD1B5_4A32_D192_ED03_u64;
    let mut next = || {
        let mut x = state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        state = x;
        x.wrapping_mul(2685821657736338717)
    };
    let mut rf = |lo: f64, hi: f64| {
        let u = f64::from(u32::try_from(next() >> 32).unwrap_or(0)) / f64::from(u32::MAX);
        lo + (hi - lo) * u
    };
    let make_pose = |at: V3, yaw: f64, pitch: f64| {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let x = V3::new(cy * cp, sy * cp, sp);
        let y = V3::new(-sy, cy, 0.0);
        let z = x.cross(y);
        Pose { at, x, y, z }
    };
    for _ in 0..500usize {
        let pa = make_pose(
            V3::new(rf(-1.5, 1.5), rf(-1.5, 1.5), rf(-1.5, 1.5)),
            rf(0.0, std::f64::consts::TAU),
            rf(-1.2, 1.2),
        );
        let pb = make_pose(
            V3::new(rf(-1.5, 1.5), rf(-1.5, 1.5), rf(-1.5, 1.5)),
            rf(0.0, std::f64::consts::TAU),
            rf(-1.2, 1.2),
        );
        let (ax0, ay0, az0) = (rf(0.5, 2.5), rf(0.5, 2.5), rf(0.5, 2.5));
        let (bx0, by0, bz0) = (rf(0.5, 2.5), rf(0.5, 2.5), rf(0.5, 2.5));
        let la = Leaf::new(
            "a",
            Shape::Extrude {
                outline: Outline::polygon(&[(-ay0, -az0), (ay0, -az0), (ay0, az0), (-ay0, az0)]),
                length: ax0,
            },
            pa,
        );
        let lb = Leaf::new(
            "b",
            Shape::Extrude {
                outline: Outline::polygon(&[(-by0, -bz0), (by0, -bz0), (by0, bz0), (-by0, bz0)]),
                length: bx0,
            },
            pb,
        );
        let gap = rf(0.0, 0.05);
        let disjoint = super::leaves_disjoint(&la, &lb, gap);
        let lb_a = la.hull.bounds;
        let lb_b = lb.hull.bounds;
        let ca = la.pose.apply(lb_a.middle());
        let cb = lb.pose.apply(lb_b.middle());
        let ha = (lb_a.high - lb_a.low) * 0.5;
        let hb = (lb_b.high - lb_b.low) * 0.5;
        let ax = [la.pose.x, la.pose.y, la.pose.z];
        let bx = [lb.pose.x, lb.pose.y, lb.pose.z];
        let t = cb - ca;
        let pad = gap + 1e-6;
        let mut ref_disjoint = !la.bounds.meets(&lb.bounds, gap);
        if !ref_disjoint {
            for axis in ax.into_iter().chain(bx) {
                let ra = ax[0].dot(axis).abs() * ha.x
                    + ax[1].dot(axis).abs() * ha.y
                    + ax[2].dot(axis).abs() * ha.z;
                let rb = bx[0].dot(axis).abs() * hb.x
                    + bx[1].dot(axis).abs() * hb.y
                    + bx[2].dot(axis).abs() * hb.z;
                if t.dot(axis).abs() > ra + rb + pad {
                    ref_disjoint = true;
                }
            }
        }
        if !ref_disjoint {
            for u in ax {
                for v in bx {
                    let axis = u.cross(v);
                    let len = axis.size();
                    if len < 1e-9 {
                        continue;
                    }
                    let ra = ax[0].dot(axis).abs() * ha.x
                        + ax[1].dot(axis).abs() * ha.y
                        + ax[2].dot(axis).abs() * ha.z;
                    let rb = bx[0].dot(axis).abs() * hb.x
                        + bx[1].dot(axis).abs() * hb.y
                        + bx[2].dot(axis).abs() * hb.z;
                    if t.dot(axis).abs() > ra + rb + pad * len {
                        ref_disjoint = true;
                    }
                }
            }
        }
        assert_eq!(disjoint, ref_disjoint);
    }
}
