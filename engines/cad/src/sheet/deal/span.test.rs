use arc_solid::{Box3, V3};

use super::{dedup, label_rank, same_axial_span, uncovered};
use crate::marks::{Base, Role, Size};

fn span(a: V3, b: V3, label: &str, seen: [u8; 6], role: Role) -> Size {
    let value = (b - a).size();
    Size::Span {
        a,
        b,
        around: Box3 {
            low: V3::new(0.0, 0.0, 0.0),
            high: V3::new(196.0, 10.0, 10.0),
        },
        label: label.to_owned(),
        value,
        cut: false,
        base: Base {
            role,
            seen,
            ..Base::default()
        },
    }
}

#[test]
fn dedup_collapses_bare_and_toleranced_196() {
    assert_eq!(label_rank("196"), 0);
    assert_eq!(label_rank("196 H7"), 1);
    assert_eq!(label_rank("196 ±0.1"), 2);
    let mut sizes = vec![
        span(
            V3::new(0.0, 0.0, 85.0),
            V3::new(196.0, 0.0, 85.0),
            "196",
            [1, 0, 0, 0, 0, 0],
            Role::Own,
        ),
        span(
            V3::new(0.0, 0.0, 0.0),
            V3::new(196.0, 0.0, 0.0),
            "196 ±0.1",
            [0, 1, 0, 0, 0, 0],
            Role::Place,
        ),
    ];
    dedup(&mut sizes);
    assert_eq!(sizes.len(), 1);
    let Size::Span { label, base, .. } = &sizes[0] else {
        panic!("expected span");
    };
    assert_eq!(label, "196 ±0.1");
    assert_eq!(base.seen, [1, 1, 0, 0, 0, 0]);
}

#[test]
fn uncovered_skips_equal_coaxial_overall_span() {
    let existing = vec![span(
        V3::new(0.0, 0.0, 0.0),
        V3::new(196.0, 0.0, 0.0),
        "196 ±0.1",
        [1, 0, 0, 0, 0, 0],
        Role::Own,
    )];
    let extra = vec![
        span(
            V3::new(0.0, 10.0, 5.0),
            V3::new(196.0, 10.0, 5.0),
            "196",
            [0; 6],
            Role::Own,
        ),
        span(
            V3::new(0.0, 0.0, 0.0),
            V3::new(0.0, 80.0, 0.0),
            "80",
            [0; 6],
            Role::Own,
        ),
    ];
    let kept = uncovered(extra, &existing);
    assert_eq!(kept.len(), 1);
    let Size::Span { label, .. } = &kept[0] else {
        panic!("expected span");
    };
    assert_eq!(label, "80");
}

#[test]
fn same_axial_span_requires_nonzero_length_and_coaxial_lines() {
    assert!(!same_axial_span(
        (V3::new(0.0, 0.0, 0.0), V3::new(0.0, 0.0, 0.0)),
        (V3::new(0.0, 0.0, 0.0), V3::new(0.0, 0.0, 0.0)),
    ));
    assert!(!same_axial_span(
        (V3::new(0.0, 0.0, 0.0), V3::new(40.0, 0.0, 0.0)),
        (V3::new(0.0, 0.0, 10.0), V3::new(40.0, 0.0, 10.0)),
    ));
    assert!(same_axial_span(
        (V3::new(0.0, 0.0, 0.0), V3::new(40.0, 0.0, 0.0)),
        (V3::new(40.0, 0.0, 0.0), V3::new(0.0, 0.0, 0.0)),
    ));
}

#[test]
fn dedup_preserves_distinct_tolerances_and_fit_class_rejects_threads() {
    let mut sizes = vec![
        span(
            V3::new(0.0, 0.0, 0.0),
            V3::new(40.0, 0.0, 0.0),
            "40 ±0.05",
            [1, 0, 0, 0, 0, 0],
            Role::Own,
        ),
        span(
            V3::new(0.0, 0.0, 10.0),
            V3::new(40.0, 0.0, 10.0),
            "40 ±0.2",
            [0, 1, 0, 0, 0, 0],
            Role::Own,
        ),
    ];
    dedup(&mut sizes);
    assert_eq!(sizes.len(), 2);
    assert_eq!(label_rank("40 M12"), 0);
    assert_eq!(label_rank("40 M6"), 0);
    assert_eq!(label_rank("40 m6"), 1);
    assert_eq!(label_rank("40 H7/m6"), 1);
    assert_eq!(label_rank("40 za7"), 1);
    assert_eq!(label_rank("40 h18"), 1);
    assert_eq!(label_rank("40 h19"), 0);
}
