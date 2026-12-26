use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Box3, Pose, RayInv, V3};

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5241_5949),
        ..ProptestConfig::default()
    })]

    #[test]
    fn arvo_moved_box_encloses_every_transformed_corner(
        lx in -20.0_f64..10.0,
        ly in -20.0_f64..10.0,
        lz in -20.0_f64..10.0,
        sx in 0.1_f64..20.0,
        sy in 0.1_f64..20.0,
        sz in 0.1_f64..20.0,
        ax in -std::f64::consts::PI..std::f64::consts::PI,
        ay in -std::f64::consts::PI..std::f64::consts::PI,
        ox in -30.0_f64..30.0,
        oy in -30.0_f64..30.0,
        oz in -30.0_f64..30.0,
    ) {
        let b = Box3 {
            low: V3::new(lx, ly, lz),
            high: V3::new(lx + sx, ly + sy, lz + sz),
        };
        let rot_y = Pose::new(V3::default(), V3::new(ay.cos(), 0.0, ay.sin()), V3::Y);
        let pose = Pose::shift(V3::new(ox, oy, oz))
            .then(&Pose::about_x(ax))
            .then(&rot_y);
        let moved = b.moved(&pose);
        let expected = Box3::around(b.corners().map(|p| pose.apply(p))).unwrap_or(b);
        prop_assert!((moved.low.x - expected.low.x).abs() < 1e-9);
        prop_assert!((moved.low.y - expected.low.y).abs() < 1e-9);
        prop_assert!((moved.low.z - expected.low.z).abs() < 1e-9);
        prop_assert!((moved.high.x - expected.high.x).abs() < 1e-9);
        prop_assert!((moved.high.y - expected.high.y).abs() < 1e-9);
        prop_assert!((moved.high.z - expected.high.z).abs() < 1e-9);
    }

    #[test]
    fn ray_inv_hit_span_never_misses_interior_ray_point(
        lx in -20.0_f64..10.0,
        ly in -20.0_f64..10.0,
        lz in -20.0_f64..10.0,
        sx in 1.0_f64..20.0,
        sy in 1.0_f64..20.0,
        sz in 1.0_f64..20.0,
        fx in 0.05_f64..0.95,
        fy in 0.05_f64..0.95,
        fz in 0.05_f64..0.95,
        wx in -1.0_f64..1.0,
        wy in -1.0_f64..1.0,
        wz in -1.0_f64..1.0,
        t in -40.0_f64..40.0,
    ) {
        let way = V3::new(wx, wy, wz);
        if way.size() < 1e-3 {
            return Ok(());
        }
        let way = way.unit();
        let b = Box3 {
            low: V3::new(lx, ly, lz),
            high: V3::new(lx + sx, ly + sy, lz + sz),
        };
        let p = V3::new(lx + sx * fx, ly + sy * fy, lz + sz * fz);
        let from = p - way * t;
        let inv = RayInv::new(way);
        let span = b.hit_span(from, &inv);
        prop_assert!(span.is_some());
        if let Some((near, far)) = span {
            prop_assert!(near <= t + 1e-6 && t <= far + 1e-6);
        }
        prop_assert_eq!(b.hit(from, way), true);
    }
}

#[test]
fn box3_hit_span_rejects_nan_rays() {
    let b = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(10.0, 10.0, 10.0),
    };
    let nan = V3::new(f64::NAN, f64::NAN, f64::NAN);
    assert!(
        b.hit_span(V3::new(5.0, 5.0, 5.0), &RayInv::new(nan))
            .is_none()
    );
    assert!(!b.hit(V3::new(5.0, 5.0, 5.0), nan));
    assert!(b.hit_span(nan, &RayInv::new(V3::X)).is_none());
}
