use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Body, Leaf, Mark, merged_into, overlap};
use crate::curve::Curve;
use crate::outline::Outline;
use crate::shape::Shape;
use crate::trace::seams;
use crate::vector::{Box3, Pose, V3};

fn rod(d: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, d / 2.0), (0.0, d / 2.0)]),
        sweep: std::f64::consts::TAU,
    }
}

fn body(leaves: Vec<Leaf>) -> Body {
    Body {
        path: "t".to_owned(),
        leaves,
    }
}

fn merged_reference(marks: &mut [Mark]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    marks.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let (mut add, mut cut) = (0, 0);
    let mut start = 0.0;
    for &(t, da, dc) in marks.iter() {
        if add > 0 && cut == 0 && t - start > 1e-9 {
            match out.last_mut() {
                Some(last) if start - last.1 < 1e-7 => last.1 = t,
                _ => out.push((start, t)),
            }
        }
        add += da;
        cut += dc;
        start = t;
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 96,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x4d45_5247),
        ..ProptestConfig::default()
    })]

    #[test]
    fn merged_into_small_sorting_networks_match_reference(
        spans in vec((-50.0_f64..50.0, 0.01_f64..20.0, 0_u8..2), 0..=4),
    ) {
        let mut marks: Vec<Mark> = Vec::new();
        for (a, len, is_cut) in spans {
            let b = a + len;
            if is_cut == 0 {
                marks.push((a, 1, 0));
                marks.push((b, -1, 0));
            } else {
                marks.push((a, 0, 1));
                marks.push((b, 0, -1));
            }
        }
        let mut m1 = marks.clone();
        let mut m2 = marks;
        let mut got = Vec::new();
        merged_into(&mut m1, &mut got);
        let want = merged_reference(&mut m2);
        prop_assert_eq!(got, want);
    }

    #[test]
    fn near_box_matches_body_contains_inside_box(
        px in -20.0_f64..120.0,
        py in -25.0_f64..25.0,
        pz in -25.0_f64..25.0,
    ) {
        let upright = Pose::new(V3::new(50.0, 0.0, -50.0), V3::Z, V3::Y);
        let drilled = body(vec![
            Leaf::new("rod", rod(40.0, 100.0), Pose::default()),
            Leaf::new("hole", rod(10.0, 100.0), upright).hole(),
        ]);
        let p = V3::new(px, py, pz);
        let area = Box3 {
            low: p - V3::new(2.0, 2.0, 2.0),
            high: p + V3::new(2.0, 2.0, 2.0),
        };
        let near = drilled.near_box(area);
        prop_assert_eq!(near.contains(p), drilled.contains(p));
    }
}

#[test]
fn a_body_reads_back_whole_from_the_store() {
    let upright = Pose::new(V3::new(50.0, 0.0, -50.0), V3::Z, V3::Y);
    let drilled = body(vec![
        Leaf::new("rod", rod(40.0, 100.0), Pose::default()).filling(),
        Leaf::new("hole", rod(10.0, 100.0), upright).hole(),
    ]);
    let bytes = arc_syntax::store::write(&drilled).unwrap_or_default();
    let back: Option<Body> = arc_syntax::store::read(&bytes).ok();
    assert_eq!(back.as_ref(), Some(&drilled));
    assert!(back.is_some_and(|back| back.leaves[0].fill));
}

#[test]
fn a_hole_opens_the_ray() {
    let upright = Pose::new(V3::new(50.0, 0.0, -50.0), V3::Z, V3::Y);
    let drilled = body(vec![
        Leaf::new("rod", rod(40.0, 100.0), Pose::default()),
        Leaf::new("hole", rod(10.0, 100.0), upright).hole(),
    ]);
    let down = V3::new(0.0, 0.0, -1.0);
    assert!(!drilled.blocks(V3::new(50.0, 1.0, 90.0), down));
    assert!(drilled.blocks(V3::new(56.0, 1.0, 90.0), down));
    let spans = drilled.spans(V3::new(-5.0, 0.0, 0.0), V3::X);
    assert_eq!(spans.len(), 2);
    assert!((spans[0].1 - 50.0).abs() < 1e-9);
}

#[test]
fn seams_lie_on_both_surfaces() {
    let upright = Pose::new(V3::new(50.0, 0.0, -50.0), V3::Z, V3::Y);
    let a = Leaf::new("rod", rod(40.0, 100.0), Pose::default());
    let b = Leaf::new("hole", rod(10.0, 100.0), upright).hole();
    let found = seams(&a, &b);
    assert!(!found.is_empty());
    for curve in &found {
        for step in 0..=10 {
            let p = curve.at(f64::from(step) / 10.0);
            assert!((p.y.hypot(p.z) - 20.0).abs() < 0.02, "{p:?}");
        }
    }
}

#[test]
fn touching_is_not_overlap() {
    let ring = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 20.0), (30.0, 20.0), (30.0, 40.0), (0.0, 40.0)]),
        sweep: std::f64::consts::TAU,
    };
    let shaft = body(vec![Leaf::new("a", rod(40.0, 100.0), Pose::default())]);
    let hub = |x: f64, y: f64| {
        let pose = Pose::shift(V3::new(x, y, 0.0));
        body(vec![Leaf::new("b", ring.clone(), pose)])
    };
    assert_eq!(overlap(&shaft, &hub(10.0, 0.0), 0.05), None);
    assert!(overlap(&shaft, &hub(10.0, 1.0), 0.05).is_some());
    let curve = Curve::Line {
        a: V3::default(),
        b: V3::X,
    };
    assert!((curve.length() - 1.0).abs() < 1e-12);
}

#[test]
fn cut_before_solid_matches_solid_before_cut() {
    use crate::shade::{Last, Shade};

    let upright = Pose::new(V3::new(50.0, 0.0, -50.0), V3::Z, V3::Y);
    let solid_leaf = Leaf::new("rod", rod(40.0, 100.0), Pose::default());
    let cut_leaf = Leaf::new("hole", rod(10.0, 100.0), upright).hole();
    let normal = body(vec![solid_leaf.clone(), cut_leaf.clone()]);
    let reversed = body(vec![cut_leaf, solid_leaf]);

    let down = V3::new(0.0, 0.0, -1.0);
    let probe_in_hole = V3::new(50.0, 0.0, 0.0);
    let probe_solid = V3::new(50.0, 15.0, 0.0);
    assert_eq!(
        normal.contains(probe_in_hole),
        reversed.contains(probe_in_hole)
    );
    assert!(!reversed.contains(probe_in_hole));
    assert!(reversed.contains(probe_solid));

    let ray_from = V3::new(50.0, 0.0, 90.0);
    assert_eq!(normal.spans(ray_from, down), reversed.spans(ray_from, down));
    assert!(!reversed.blocks(ray_from, down));

    let shade_normal = Shade::new(std::slice::from_ref(&normal), down);
    let shade_reversed = Shade::new(std::slice::from_ref(&reversed), down);
    assert_eq!(
        shade_normal.blocks(ray_from, None, &Last::default()),
        shade_reversed.blocks(ray_from, None, &Last::default())
    );
    assert!(!shade_reversed.blocks(ray_from, None, &Last::default()));
    assert_eq!(
        shade_normal.front(0, ray_from),
        shade_reversed.front(0, ray_from)
    );
    assert!(!shade_reversed.front(0, ray_from));

    let other = body(vec![Leaf::new(
        "pin",
        rod(6.0, 80.0),
        Pose::new(V3::new(50.0, 0.0, -40.0), V3::Z, V3::Y),
    )]);
    assert_eq!(
        overlap(&normal, &other, 0.05),
        overlap(&reversed, &other, 0.05)
    );
    assert_eq!(overlap(&reversed, &other, 0.05), None);
}
