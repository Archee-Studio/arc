use super::{Line, Spot, proven};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

fn row(base: f64, terms: &[(usize, f64)]) -> Line {
    Line {
        base,
        slopes: terms
            .iter()
            .map(|&(start, value)| (Spot { file: 0, start }, value))
            .collect(),
    }
}

pub(super) fn measure(case: &str, n: usize, runs: usize) {
    let mut rows = vec![row(-1., &[(0, 1.)])];
    for i in 1..=n {
        rows.push(match case {
            "chain" => row(1., &[(i - 1, -1.), (i, 1.)]),
            "coupled" => row(-1., &[(0, -1.), (i, 1.)]),
            "sparse" => row(0.1, &[(i, 1.01)]),
            "dense" => row(f64::from(u32::try_from(i).unwrap()), &[(0, -1.)]),
            "mixed" => row(f64::from(u32::try_from(i).unwrap()), &[(0, -1.), (i, 1.)]),
            _ => panic!("unknown benchmark"),
        });
    }
    let lines = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (i, std::slice::from_ref(r)))
        .collect::<Vec<_>>();
    let fixed = BTreeMap::new();
    let mut times = Vec::new();
    for _ in 0..runs {
        let start = Instant::now();
        assert_eq!(proven(0, black_box(&lines), &fixed), None);
        times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    println!(
        "{case} {n} {} {}",
        times[runs / 2],
        times[(runs * 95).div_ceil(100) - 1]
    );
}

#[cfg(test)]
#[test]
#[ignore = "manual solver timing in nanoseconds"]
fn solver_costs() {
    for n in [10, 20, 40, 80, 1000] {
        measure("sparse", n, 41);
    }
    for case in ["chain", "dense", "mixed", "coupled"] {
        for n in [4, 8, 14] {
            measure(case, n, 21);
        }
    }
}
