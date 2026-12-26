#![cfg(test)]

use arc_dossier::rule::{Verdict, Way, order, percent, places};
use proptest::prelude::*;

const WAYS: [Way; 4] = [Way::Below, Way::AtMost, Way::Above, Way::AtLeast];

fn graph() -> impl Strategy<Value = Vec<Vec<usize>>> {
    (1_usize..9)
        .prop_flat_map(|size| prop::collection::vec(prop::collection::vec(0..size, 0..4), size))
}

proptest! {
    #[test]
    fn each_step_stands_once_and_after_its_needs_or_a_loop_is_named(needs in graph()) {
        let wanted: Vec<usize> = (0..needs.len()).collect();
        let found = order(&needs, &wanted);
        let mut sorted = found.steps.clone();
        sorted.sort_unstable();
        prop_assert_eq!(sorted, wanted);
        let place = |step: usize| found.steps.iter().position(|one| *one == step);
        for (step, needs) in needs.iter().enumerate() {
            for need in needs {
                let before = place(*need) < place(step);
                prop_assert!(before || found.loops.contains(&(step, *need)));
            }
        }
    }

    #[test]
    fn order_keeps_the_lean_rules_for_any_wanted_list(
        needs in prop::collection::vec(prop::collection::vec(0_usize..12, 0..4), 1..9),
        wanted in prop::collection::vec(0_usize..12, 0..6),
    ) {
        let found = order(&needs, &wanted);
        let size = needs.len();
        let mut seen = found.steps.clone();
        seen.sort_unstable();
        seen.dedup();
        prop_assert_eq!(seen.len(), found.steps.len());
        prop_assert!(found.steps.iter().all(|step| *step < size));
        prop_assert!(wanted.iter().filter(|one| **one < size).all(|one| found.steps.contains(one)));
        for (at, step) in found.steps.iter().enumerate() {
            let (before, _) = found.steps.split_at(at);
            for need in needs[*step].iter().filter(|need| **need < size) {
                prop_assert!(found.steps.contains(need));
                prop_assert!(before.contains(need) || found.loops.contains(&(*step, *need)));
            }
        }
    }

    #[test]
    fn a_failing_value_never_prints_as_a_pass(
        limit in prop_oneof![1e-6..1e9_f64, -1e9..-1e-6_f64],
        share in prop_oneof![-2.0..2.0_f64, -1e-6..1e-6_f64, Just(0.0)],
        way in prop::sample::select(WAYS.to_vec()),
    ) {
        let value = limit + share * limit.abs();
        let pass = way.holds(value, limit);
        let text = percent(way.room(value, limit), pass.into());
        prop_assert_eq!(text.starts_with('\u{2212}'), !pass, "{}", text);
    }

    #[test]
    fn the_printed_margin_brackets_the_true_margin(room in -1e3..1e3_f64, pass: bool) {
        let text = percent(room, pass.into());
        let shown = text.trim_end_matches(" %").replace('\u{2212}', "-");
        let share = room * 100.0;
        if let Some(bound) = shown.strip_prefix("> ") {
            prop_assert!(pass && share > bound.parse::<f64>().unwrap(), "{}", text);
        } else if let Some(bound) = shown.strip_prefix("< ") {
            let bound: f64 = bound.parse().unwrap();
            prop_assert!(share < bound && (bound < 0.0) != pass, "{}", text);
        } else {
            let low: f64 = shown.parse().unwrap();
            let step = if shown.contains('.') { 0.1 } else { 1.0 };
            let floor = if pass { share.max(0.0) } else { share.min(-0.1) };
            prop_assert!(low <= floor + 1e-9 && floor < low + step + 1e-9, "{} for {}", text, share);
        }
    }

    #[test]
    fn printed_numbers_agree_with_the_verdict_they_are_accepted_for(
        value in -1e6..1e6_f64,
        limit in -1e6..1e6_f64,
        digits in 0_usize..4,
        way in prop::sample::select(WAYS.to_vec()),
    ) {
        let (a, b) = (format!("{value:.digits$}"), format!("{limit:.digits$}"));
        let pass = Verdict::from(way.holds(value, limit));
        if places(&a, &b, way, pass) {
            let shown = way.holds(a.parse().unwrap(), b.parse().unwrap());
            prop_assert_eq!(Verdict::from(shown), pass);
        }
    }
}
