use super::{STACK_LIMIT, stack_coaxial_fasteners};
use crate::flat::P2;
use crate::sheet::ring::{Tip, Wish};

fn wish(number: usize, x: f64, y: f64) -> Wish {
    Wish {
        numbers: vec![number],
        tips: vec![Tip {
            at: P2::new(x, y),
            beside: Vec::new(),
        }],
    }
}

#[test]
fn sparse_assemblies_stay_ungrouped() {
    let input = vec![
        wish(1, 10.0, 10.0),
        wish(2, 10.5, 10.0),
        wish(3, 50.0, 10.0),
    ];
    let out = stack_coaxial_fasteners(&input, 2.0, 12);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].numbers, vec![1]);
}

#[test]
fn dense_coaxial_fasteners_stack_without_losing_bom_numbers() {
    let mut input = vec![
        wish(45, 20.0, 30.0),
        wish(48, 20.6, 30.2),
        wish(53, 21.1, 30.4),
        wish(58, 20.3, 29.7),
    ];
    for n in 1u32..=10 {
        input.push(wish(
            usize::try_from(n).unwrap(),
            f64::from(n).mul_add(15.0, 40.0),
            80.0,
        ));
    }
    let mut expected: Vec<usize> = input.iter().flat_map(|w| w.numbers.clone()).collect();
    expected.sort_unstable();

    let grouped = stack_coaxial_fasteners(&input, 2.0, 12);
    assert!(grouped.len() < input.len());
    assert_eq!(grouped.len(), 12);
    let stacked = grouped.iter().find(|w| w.numbers.contains(&45)).unwrap();
    assert_eq!(stacked.numbers, vec![45, 48, 53]);
    let overflow = grouped.iter().find(|w| w.numbers.contains(&58)).unwrap();
    assert_eq!(overflow.numbers, vec![58]);

    let mut actual: Vec<usize> = grouped.iter().flat_map(|w| w.numbers.clone()).collect();
    actual.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn stacking_respects_compact_limit_within_4_5_h() {
    assert_eq!(STACK_LIMIT, 3);
    assert!(f64::from(u32::try_from(STACK_LIMIT - 1).unwrap()) * 1.95 <= 4.5);
    let input: Vec<Wish> = (1..=8).map(|n| wish(n, 20.0, 20.0)).collect();
    let grouped = stack_coaxial_fasteners(&input, 2.0, 4);
    assert_eq!(grouped.len(), 3);
    assert_eq!(grouped[0].numbers.len(), STACK_LIMIT);
    assert_eq!(grouped[1].numbers.len(), STACK_LIMIT);
    assert_eq!(grouped[2].numbers.len(), 2);
}

#[test]
fn spatial_grid_groups_separated_and_boundary_clusters() {
    let mut input = vec![
        wish(1, -0.8, 1.9),
        wish(2, 0.8, 2.2),
        wish(3, 50.0, 50.0),
        wish(4, 51.4, 50.0),
        wish(5, 52.8, 50.0),
        wish(6, 120.0, -40.0),
        wish(7, 120.0, -42.5),
        Wish {
            numbers: vec![8],
            tips: vec![
                Tip {
                    at: P2::new(200.0, 200.0),
                    beside: Vec::new(),
                },
                Tip {
                    at: P2::new(220.0, 200.0),
                    beside: Vec::new(),
                },
            ],
        },
        wish(9, 220.5, 200.0),
        wish(10, 221.9, 200.0),
    ];
    input.push(wish(11, 300.0, 0.0));
    input.push(wish(12, 300.0, 1.0));
    let grouped = stack_coaxial_fasteners(&input, 2.0, 4);
    let groups: Vec<Vec<usize>> = grouped.into_iter().map(|w| w.numbers).collect();
    assert_eq!(
        groups,
        vec![
            vec![1, 2],
            vec![3, 4, 5],
            vec![6],
            vec![7],
            vec![8, 9, 10],
            vec![11, 12],
        ]
    );
}
