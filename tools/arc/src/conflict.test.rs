use std::collections::BTreeMap;

use arc_design::{Line, Spot};

use super::proven;

fn line(base: f64, slopes: &[(usize, f64)]) -> Vec<Line> {
    let slopes = slopes.iter();
    vec![Line {
        base,
        slopes: slopes
            .map(|(start, slope)| {
                (
                    Spot {
                        file: 0,
                        start: *start,
                    },
                    *slope,
                )
            })
            .collect(),
    }]
}

#[test]
fn later_assignments_cannot_invalidate_an_earlier_bound() {
    let first = line(0., &[(0, -1.)]);
    let second = line(-1., &[(0, 1.)]);
    assert_eq!(
        proven(0, &[(0, &first), (1, &second)], &BTreeMap::new()),
        Some(vec![0, 1])
    );
}

#[test]
fn direct_neighbors_precede_earlier_transitive_rows() {
    let target = line(-2., &[(0, 1.)]);
    let bridge = line(0., &[(1, 1.), (0, -1.)]);
    let indirect = line(1., &[(1, -1.)]);
    let spare = line(3., &[(0, -1.)]);
    let direct = line(1., &[(0, -1.)]);
    let mut all = vec![(0, &*target), (1, &*indirect), (2, &*bridge)];
    all.extend((3..=14).map(|i| (i, &*spare)));
    all.push((15, &direct));
    assert_eq!(proven(0, &all, &BTreeMap::new()), Some(vec![0, 15]));
    all.swap(14, 15);
    assert_eq!(proven(0, &all, &BTreeMap::new()), Some(vec![0, 15]));
    all.truncate(3);
    assert_eq!(proven(0, &all, &BTreeMap::new()), Some(vec![0, 2, 1]));
}

#[test]
fn three_limits_that_cross_are_proven_and_a_loose_one_is_left_out() {
    let wall = line(-8.0, &[(1, 0.5), (2, -0.5)]);
    let most = line(30.0, &[(1, -1.0)]);
    let least = line(-20.0, &[(2, 1.0)]);
    let spare = line(500.0, &[(1, -1.0)]);
    let all = [(0, &*wall), (1, &*spare), (2, &*most), (3, &*least)];
    assert_eq!(proven(0, &all, &BTreeMap::new()), Some(vec![0, 2, 3]));
    let wider = line(40.0, &[(1, -1.0)]);
    let all = [(0, &*wall), (2, &*wider), (3, &*least)];
    assert_eq!(proven(0, &all, &BTreeMap::new()), None);
}

#[test]
fn damaged_certificate_cannot_claim_a_contradiction() {
    let inputs = [line(-2., &[(0, 1.)]), line(1., &[(0, -1.)])]
        .map(|v| super::Row::new(&v[0], &BTreeMap::new()).unwrap());
    for (a, b, expected) in [
        (1, 1, true),
        (1, 0, false),
        (-1, -1, false),
        (0, 0, false),
        (2, 1, false),
    ] {
        let weights = [
            (0, super::Exact::from_integer(a.into())),
            (1, super::Exact::from_integer(b.into())),
        ]
        .into();
        assert_eq!(super::certifies(&inputs.each_ref(), &weights), expected);
    }
}

#[test]
fn interval_contradictions_match_integer_bounds() {
    for lo in -8..=8 {
        for hi in -8..=8 {
            for scale in [0.5, 1.0, 2.0] {
                let lower = line(-f64::from(lo) * scale, &[(0, scale)]);
                let upper = line(f64::from(hi), &[(0, -1.0)]);
                let pair = [(0, &*lower), (1, &*upper)];
                assert_eq!(proven(0, &pair, &BTreeMap::new()).is_some(), lo > hi);
            }
        }
    }
}

#[test]
fn feasible_near_parallel_rows_never_prove_a_conflict() {
    for bits in 40..=52 {
        let lower = line(0., &[(0, 1.), (1, -1.)]);
        let upper = line(
            -2f64.powi(9 - bits),
            &[(0, -1.), (1, 1. + 2f64.powi(-bits))],
        );
        for row in lower.iter().chain(&upper) {
            assert!(row.base + row.slopes.values().sum::<f64>() * 1024. >= 0.);
        }
        assert_eq!(
            proven(0, &[(0, &lower), (1, &upper)], &BTreeMap::new()),
            None
        );
    }
    assert_eq!(
        proven(0, &[(0, &line(f64::NEG_INFINITY, &[]))], &BTreeMap::new()),
        None
    );
}
