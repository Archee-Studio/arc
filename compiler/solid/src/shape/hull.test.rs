use std::f64::consts::TAU;

use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Chord, ChordTree, Hull, SAG, Shape, in_sweep};
use crate::outline::{Outline, Vertex};
use crate::vector::V3;

fn bits(spans: &[(f64, f64)]) -> Vec<(u64, u64)> {
    spans
        .iter()
        .map(|&(a, b)| (a.to_bits(), b.to_bits()))
        .collect()
}

fn star(sides: usize, inner: f64, outer: f64, bulge: f64) -> Outline {
    let count = sides * 2;
    let vertices = (0..count)
        .map(|i| {
            let angle = TAU * f64::from(u32::try_from(i).unwrap_or(0))
                / f64::from(u32::try_from(count).unwrap_or(1));
            let r = if i % 2 == 0 { outer } else { inner };
            Vertex {
                x: r * angle.cos(),
                y: r * angle.sin(),
                bulge: if i % 2 == 0 { bulge } else { -bulge },
            }
        })
        .collect();
    Outline { vertices }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x6875_6c6c),
        ..ProptestConfig::default()
    })]

    #[test]
    fn half_plane_in_sweep_matches_atan2_rem_euclid(
        sweep in 0.01_f64..(TAU - 0.01),
        y in -50.0_f64..50.0,
        z in -50.0_f64..50.0,
    ) {
        let (sin_s, cos_s) = sweep.sin_cos();
        let angle = z.atan2(y).rem_euclid(TAU);
        if (angle - sweep).abs() > 1e-11 && angle.abs() > 1e-11 && (TAU - angle).abs() > 1e-11 {
            prop_assert_eq!(in_sweep(y, z, sweep, sin_s, cos_s), angle < sweep);
        }
    }

    #[test]
    fn spans_into_matches_spans_across_reused_buffers(
        sides in 3_usize..=8,
        inner in 2.0_f64..8.0,
        gap in 2.0_f64..10.0,
        bulge in -0.5_f64..0.5,
        length in 5.0_f64..40.0,
        turned in 0_u8..=1,
        rays in vec(
            (
                -40.0_f64..40.0,
                -40.0_f64..40.0,
                -40.0_f64..40.0,
                -1.0_f64..1.0,
                -1.0_f64..1.0,
                -1.0_f64..1.0,
            ),
            1..=16,
        ),
    ) {
        let shape = if turned == 0 {
            Shape::Extrude {
                outline: star(sides, inner, inner + gap, bulge),
                length,
            }
        } else {
            Shape::Turn {
                outline: Outline::polygon(&[
                    (0.0, inner),
                    (length * 0.4, inner),
                    (length * 0.6, inner + gap * 0.5),
                    (length, inner + gap),
                    (length, inner + gap + 3.0),
                    (0.0, inner + gap + 3.0),
                ]),
                sweep: TAU,
            }
        };
        let hull = Hull::new(&shape);
        let mut hits = Vec::new();
        let mut out = Vec::new();
        for (fx, fy, fz, wx, wy, wz) in rays {
            let raw = V3::new(wx, wy, wz);
            if raw.size() < 1e-3 {
                continue;
            }
            let (from, way) = (V3::new(fx, fy, fz), raw.unit());
            hull.spans_into(from, way, &mut hits, &mut out);
            let fresh = hull.spans(from, way);
            prop_assert_eq!(bits(&out), bits(&fresh));
            for &(a, b) in &out {
                let mid = from + way * f64::midpoint(a, b);
                proptest::prelude::prop_assert!(hull.contains(mid));
            }
        }
    }
}

#[test]
fn cached_hull_shares_arc_for_equal_shapes_and_separates_distinct() {
    let a = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]),
        length: 12.0,
    };
    let b = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]),
        length: 12.0,
    };
    let c = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]),
        length: 14.0,
    };
    let ha = Hull::cached(&a);
    let hb = Hull::cached(&b);
    let hc = Hull::cached(&c);
    assert!(std::sync::Arc::ptr_eq(&ha, &hb));
    assert!(!std::sync::Arc::ptr_eq(&ha, &hc));
}

#[test]
fn cached_hull_holds_ten_thousand_shapes_without_flushing() {
    let base = Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
    let sentinel = Shape::Extrude {
        outline: base.clone(),
        length: 100.0,
    };
    let first = Hull::cached(&sentinel);
    for idx in 1..=10_000_u32 {
        let shape = Shape::Extrude {
            outline: base.clone(),
            length: 100.0 + f64::from(idx) * 0.01,
        };
        let _hull = Hull::cached(&shape);
    }
    let again = Hull::cached(&sentinel);
    assert!(std::sync::Arc::ptr_eq(&first, &again));
}

#[test]
fn analytic_fast_paths_match_general_hull_on_box_cylinder_and_tube() {
    let shapes = [
        Shape::Extrude {
            outline: Outline::polygon(&[(-4.0, -3.0), (8.0, -3.0), (8.0, 5.0), (-4.0, 5.0)]),
            length: 15.0,
        },
        Shape::Extrude {
            outline: Outline::circle(2.0, -1.0, 6.0),
            length: 12.0,
        },
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 7.0), (0.0, 7.0)]),
            sweep: TAU,
        },
        Shape::Turn {
            outline: Outline::polygon(&[(2.0, 3.0), (18.0, 3.0), (18.0, 9.0), (2.0, 9.0)]),
            sweep: TAU,
        },
    ];
    for shape in shapes {
        let fast = Hull::new(&shape);
        assert!(fast.analytic.is_some());
        let mut slow = Hull::new(&shape);
        slow.analytic = None;
        if let Shape::Turn { .. } = &shape {
            let chords: Vec<Chord> = shape
                .outline()
                .chords(SAG)
                .into_iter()
                .map(Chord::new)
                .collect();
            slow.chords = ChordTree::new(chords);
        }
        for ix in -2..=4 {
            for iy in -2..=2 {
                for iz in -2..=2 {
                    let p = V3::new(
                        f64::from(ix) * 4.3,
                        f64::from(iy) * 3.1,
                        f64::from(iz) * 2.9,
                    );
                    assert_eq!(fast.contains(p), slow.contains(p), "{p:?}");
                }
            }
        }
        let rays = [
            (V3::new(-10.0, 1.0, 0.5), V3::new(1.0, 0.15, -0.1).unit()),
            (V3::new(10.0, -20.0, 4.0), V3::new(0.05, 1.0, -0.1).unit()),
            (V3::new(5.0, 4.5, -20.0), V3::new(0.1, -0.05, 1.0).unit()),
            (V3::new(7.0, 0.0, -20.0), V3::Z),
        ];
        for (from, way) in rays {
            let a = fast.spans(from, way);
            let b = slow.spans(from, way);
            assert_eq!(a.len(), b.len(), "ray ({from:?}, {way:?}): {a:?} vs {b:?}");
            for (&(a0, a1), &(b0, b1)) in a.iter().zip(&b) {
                assert!(
                    (a0 - b0).abs() < 1e-6 && (a1 - b1).abs() < 1e-6,
                    "ray ({from:?}, {way:?}): ({a0}, {a1}) vs ({b0}, {b1})"
                );
            }
        }
    }
}

fn ribbed_turn(ribs: usize) -> Outline {
    let mut vertices = Vec::with_capacity(ribs * 4 + 2);
    let dx = 40.0 / f64::from(u32::try_from(ribs * 2 + 1).unwrap_or(1));
    let mut x = 0.0;
    vertices.push(Vertex {
        x: 0.0,
        y: 2.0,
        bulge: 0.0,
    });
    for i in 0..ribs {
        let r_out = 10.0 + f64::from(u32::try_from(i % 5).unwrap_or(0)) * 1.4;
        let r_in = 5.0 + f64::from(u32::try_from(i % 3).unwrap_or(0)) * 0.7;
        vertices.push(Vertex {
            x,
            y: r_out,
            bulge: 0.0,
        });
        x += dx * 0.8;
        vertices.push(Vertex {
            x,
            y: r_out - 0.5,
            bulge: 0.0,
        });
        x += dx * 0.2;
        vertices.push(Vertex {
            x,
            y: r_in,
            bulge: 0.0,
        });
        x += dx;
        vertices.push(Vertex {
            x,
            y: r_in + 0.4,
            bulge: 0.0,
        });
    }
    vertices.push(Vertex {
        x,
        y: 2.0,
        bulge: 0.0,
    });
    Outline { vertices }
}

#[test]
fn ribbed_turn_chord_tree_and_partial_sweep_match_containment() {
    let outline = ribbed_turn(16);
    let full = Hull::new(&Shape::Turn {
        outline: outline.clone(),
        sweep: TAU,
    });
    let partial = Hull::new(&Shape::Turn {
        outline,
        sweep: TAU * 0.75,
    });
    let rays = [
        (V3::new(-5.0, 0.0, 0.0), V3::X),
        (V3::new(10.0, -25.0, 0.0), V3::Y),
        (V3::new(20.0, 0.0, -25.0), V3::Z),
        (V3::new(-2.0, -18.0, 3.0), V3::new(1.0, 0.7, -0.15).unit()),
        (V3::new(12.0, 8.0, 8.0), V3::new(-0.3, -0.8, -0.6).unit()),
        (V3::new(5.0, 14.5, 0.0), V3::new(0.4, -0.2, 0.9).unit()),
        (V3::new(15.0, 0.0, 3.5), V3::X),
    ];
    for hull in [&full, &partial] {
        let mut hits = Vec::new();
        let mut out = Vec::new();
        for &(from, way) in &rays {
            hull.spans_into(from, way, &mut hits, &mut out);
            for &(a, b) in &out {
                assert!(b - a >= 1e-10);
                let mid = from + way * f64::midpoint(a, b);
                assert!(hull.contains(mid), "mid not inside: {mid:?}");
            }
            for pair in out.windows(2) {
                if let [(_, a1), (b0, _)] = *pair {
                    let gap_mid = from + way * f64::midpoint(a1, b0);
                    assert!(!hull.contains(gap_mid), "gap mid inside: {gap_mid:?}");
                }
            }
        }
    }
    assert!(full.spans(V3::new(-2.0, 30.0, 0.0), V3::X).is_empty());
    assert!(full.spans(V3::new(-2.0, 0.0, 0.0), V3::X).is_empty());
    assert!(partial.spans(V3::new(12.0, 7.0, -7.0), V3::X).is_empty());
}

#[test]
fn extruded_bulge_parity_matches_containment_and_handles_degenerate_rays() {
    let hull = Hull::new(&Shape::Extrude {
        outline: star(16, 6.0, 12.0, 0.2),
        length: 30.0,
    });
    let rays = [
        (V3::new(-5.0, 0.0, 0.0), V3::X),
        (V3::new(15.0, -20.0, 0.0), V3::Y),
        (V3::new(15.0, 0.0, -20.0), V3::Z),
        (V3::new(15.0, 2.0, 1.0), V3::new(0.2, 0.9, -0.35).unit()),
        (V3::new(-4.0, -15.0, 7.0), V3::new(0.8, 0.5, -0.25).unit()),
        (V3::new(35.0, 1.0, 1.0), V3::new(-1.0, 0.0, 0.0)),
    ];
    for (from, way) in rays {
        let spans = hull.spans(from, way);
        for &(a, b) in &spans {
            let mid = from + way * f64::midpoint(a, b);
            assert!(hull.contains(mid), "mid not inside: {mid:?}");
        }
        for pair in spans.windows(2) {
            if let [(_, a1), (b0, _)] = *pair {
                let gap_mid = from + way * f64::midpoint(a1, b0);
                assert!(!hull.contains(gap_mid), "gap mid inside: {gap_mid:?}");
            }
        }
    }
    assert!(hull.spans(V3::new(15.0, 25.0, 0.0), V3::Z).is_empty());
    assert!(hull.spans(V3::new(-10.0, 0.0, 0.0), V3::Y).is_empty());
}
