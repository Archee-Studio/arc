use std::f64::consts::TAU;

use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Ring, RingKind};
use crate::outline::{Outline, Vertex};

fn build(radii: &[f64], bulges: &[f64], shift: (f64, f64)) -> Outline {
    let count = radii.len();
    let vertices = radii
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            let angle = TAU * f64::from(u32::try_from(i).unwrap_or(0))
                / f64::from(u32::try_from(count).unwrap_or(1));
            let bulge = bulges.get(i).copied().unwrap_or(0.0);
            Vertex {
                x: r.mul_add(angle.cos(), shift.0),
                y: r.mul_add(angle.sin(), shift.1),
                bulge,
            }
        })
        .collect();
    Outline { vertices }
}

#[test]
fn circle_and_rect_fast_paths_match_outline_contains() {
    let circle = Outline::circle(3.5, -2.0, 7.25);
    let ring = Ring::new(&circle);
    assert!(matches!(ring.kind(), RingKind::Circle { .. }));
    for ix in -12..=20 {
        for iy in -18..=14 {
            let x = f64::from(ix) * 0.73;
            let y = f64::from(iy) * 0.73;
            assert_eq!(ring.contains(x, y), circle.contains(x, y), "({x}, {y})");
        }
    }
    let rect = Outline::polygon(&[(-4.0, 1.0), (9.0, 1.0), (9.0, 6.0), (-4.0, 6.0)]);
    let rring = Ring::new(&rect);
    assert!(matches!(rring.kind(), RingKind::Rect { .. }));
    for x in [-5.0, -4.0, -3.999, 2.0, 8.999, 9.0, 10.0] {
        for y in [0.0, 1.0, 1.001, 3.5, 5.999, 6.0, 7.0] {
            assert_eq!(rring.contains(x, y), rect.contains(x, y), "({x}, {y})");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x7269_6e67),
        ..ProptestConfig::default()
    })]

    #[test]
    fn ring_contains_matches_outline_contains(
        radii in vec(2.0_f64..30.0, 3..=24),
        bulges in vec(-0.8_f64..0.8, 3..=24),
        sx in -15.0_f64..15.0,
        sy in -15.0_f64..15.0,
        points in vec((-50.0_f64..50.0, -50.0_f64..50.0), 1..=32),
    ) {
        let outline = build(&radii, &bulges, (sx, sy));
        let ring = Ring::new(&outline);
        prop_assert_eq!(ring.sides.len(), radii.len());
        prop_assert_eq!(usize::try_from(ring.flat_offsets.last().copied().unwrap_or(0)).ok(), Some(ring.band_flats.len()));
        prop_assert_eq!(usize::try_from(ring.arc_offsets.last().copied().unwrap_or(0)).ok(), Some(ring.band_arcs.len()));
        for (x, y) in &points {
            prop_assert_eq!(ring.contains(*x, *y), outline.contains(*x, *y));
        }
        for &[p0, p1, p2, p3] in points.as_chunks::<4>().0 {
            let xs = [p0.0, p1.0, p2.0, p3.0];
            let ys = [p0.1, p1.1, p2.1, p3.1];
            let expected = [
                outline.contains(p0.0, p0.1),
                outline.contains(p1.0, p1.1),
                outline.contains(p2.0, p2.1),
                outline.contains(p3.0, p3.1),
            ];
            prop_assert_eq!(ring.contains_batch4(xs, ys), expected);
            let same_y = [p0.1; 4];
            let exp_y = xs.map(|x| outline.contains(x, p0.1));
            prop_assert_eq!(ring.contains_batch4(xs, same_y), exp_y);
        }
    }

    #[test]
    fn straight_ring_flat_segs_and_batch4_match_outline_contains(
        radii in vec(2.0_f64..30.0, 3..=28),
        sx in -15.0_f64..15.0,
        sy in -15.0_f64..15.0,
        points in vec((-50.0_f64..50.0, -50.0_f64..50.0), 4..=32),
    ) {
        let zeros = vec![0.0; radii.len()];
        let outline = build(&radii, &zeros, (sx, sy));
        let ring = Ring::new(&outline);
        for &[p0, p1, p2, p3] in points.as_chunks::<4>().0 {
            let xs = [p0.0, p1.0, p2.0, p3.0];
            let ys = [p0.1, p1.1, p2.1, p3.1];
            let expected = [
                outline.contains(p0.0, p0.1),
                outline.contains(p1.0, p1.1),
                outline.contains(p2.0, p2.1),
                outline.contains(p3.0, p3.1),
            ];
            prop_assert_eq!(ring.contains_batch4(xs, ys), expected);
            for i in 0..4 {
                prop_assert_eq!(ring.contains(xs[i], ys[i]), expected[i]);
            }
        }
    }
}
