use std::time::Duration;

use super::{BUDGET, MAX_BUDGET_MS, MOST, PAIRS, RepairLimits};

fn lookup_from<'a>(entries: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |key| {
        entries
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| (*value).to_owned())
    }
}

#[test]
fn repair_limits_keep_defaults_when_unset() {
    let limits = RepairLimits::from_lookup(lookup_from(&[]));
    assert_eq!(limits.budget, BUDGET);
    assert_eq!(limits.budget, Duration::from_millis(1800));
    assert_eq!(limits.most, MOST);
    assert_eq!(limits.pairs, PAIRS);
}

#[test]
fn repair_limits_parse_valid_env_overrides() {
    let limits = RepairLimits::from_lookup(lookup_from(&[
        ("ARC_REPAIR_BUDGET_MS", "5000"),
        ("ARC_REPAIR_MOST", "24"),
        ("ARC_REPAIR_PAIRS", "12"),
    ]));
    assert_eq!(limits.budget, Duration::from_millis(5000));
    assert_eq!(limits.most, 24);
    assert_eq!(limits.pairs, 12);
}

#[test]
fn repair_limits_accept_zero_and_whitespace() {
    let limits = RepairLimits::from_lookup(lookup_from(&[
        ("ARC_REPAIR_BUDGET_MS", " 0 "),
        ("ARC_REPAIR_MOST", "0"),
        ("ARC_REPAIR_PAIRS", "0"),
    ]));
    assert_eq!(limits.budget, Duration::ZERO);
    assert_eq!(limits.most, 0);
    assert_eq!(limits.pairs, 0);
}

#[test]
fn repair_limits_ignore_invalid_and_clamp_huge_budget() {
    let invalid = RepairLimits::from_lookup(lookup_from(&[
        ("ARC_REPAIR_BUDGET_MS", "-10"),
        ("ARC_REPAIR_MOST", "abc"),
        ("ARC_REPAIR_PAIRS", ""),
    ]));
    assert_eq!(invalid, RepairLimits::default());

    let huge = RepairLimits::from_lookup(lookup_from(&[(
        "ARC_REPAIR_BUDGET_MS",
        "18446744073709551615",
    )]));
    assert_eq!(huge.budget, Duration::from_millis(MAX_BUDGET_MS));
}
