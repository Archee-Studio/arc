use super::{at_an_angle, turned};

#[test]
fn a_long_thin_piece_lies_across_the_bed() {
    assert!(turned(290.0, 10.0, 220.0, 220.0));
    assert!(!turned(305.0, 10.0, 220.0, 220.0));
    assert!(!turned(230.0, 200.0, 220.0, 220.0));
}

#[test]
fn only_the_bed_is_turned() {
    assert!(at_an_angle([10.0, 290.0, 240.0], [220.0, 220.0, 250.0]));
    assert!(!at_an_angle([10.0, 290.0, 260.0], [220.0, 220.0, 250.0]));
}

#[test]
fn each_fit_has_a_single_angle_witness() {
    for p in 1..=14 {
        for q in 1..=p {
            for a in 1..=12 {
                for b in 1..=a {
                    let [p, q, a, b] = [p, q, a, b].map(f64::from);
                    let theta = if p <= a {
                        0.0
                    } else {
                        q.atan2(p) + (a / p.hypot(q)).acos()
                    };
                    let (s, c) = theta.sin_cos();
                    let fits = q <= b && p * c + q * s <= a + 1e-9 && p * s + q * c <= b + 1e-9;
                    assert_eq!(turned(p, q, a, b), fits, "{p} {q} in {a} {b}");
                }
            }
        }
    }
}

#[test]
fn empty_solid_body_and_invalid_shop_fields_are_guarded() {
    use arc_solid::{Body, Leaf, Outline, Pose, Shape};

    let cut_only = Body {
        path: "empty".to_owned(),
        leaves: vec![
            Leaf::new(
                "cut",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (0.0, 0.0),
                        (10.0, 0.0),
                        (10.0, 10.0),
                        (0.0, 10.0),
                    ]),
                    length: 5.0,
                },
                Pose::default(),
            )
            .hole(),
        ],
    };
    assert_eq!(super::sides(&cut_only, &Pose::default()), None);
    assert_eq!(
        super::tightest([10.0, 20.0, 30.0], [0.0, 10.0, 10.0]),
        (10.0, 0.0)
    );

    let bad_radius = crate::Shop {
        tool_radius: Some(-0.5),
        ..crate::Shop::default()
    };
    assert!(bad_radius.wrong().is_some());

    let bad_ratio = crate::Shop {
        depth_ratio: Some(f64::NAN),
        ..crate::Shop::default()
    };
    assert!(bad_ratio.wrong().is_some());

    let nan_csv =
        "material*,min_wall_mm,source,edition,clause,row,access\nsteel,NaN,s,1,1,1,public\n";
    assert!(crate::limits::LimitTable::load("bad", nan_csv).is_err());

    let seg_nan = crate::geometry::Segment {
        a: [f64::NAN, f64::NAN],
        b: [f64::NAN, f64::NAN],
    };
    let seg_ok = crate::geometry::Segment {
        a: [0.0, 1.0],
        b: [1.0, 1.0],
    };
    assert!(crate::geometry::segment_distance(seg_nan, seg_ok).is_infinite());

    let zero_bend_part = crate::part::Part {
        name: "b".to_owned(),
        bends: vec![crate::part::Bend {
            feature: "b1".to_owned(),
            inside_radius_mm: 1.0,
            thickness_mm: 0.0,
        }],
        ..crate::part::Part::new("b")
    };
    let shop = crate::Shop {
        process: Some(crate::Process::SheetMetal),
        tool_radius: Some(1.0),
        ..crate::Shop::default()
    };
    let limits = crate::limits::Limits::shipped().unwrap();
    let known = crate::shop::thresholds(&shop, crate::Process::SheetMetal, limits, &zero_bend_part);
    assert!(known.thresholds.min_bend_radius_ratio.is_finite());
}
