use super::ALIKE;

fn ranked(own: f64, others: &[f64], low: &str, high: &str) -> Option<String> {
    let under = others.iter().filter(|at| **at < own - ALIKE).count();
    let over = others.iter().filter(|at| **at > own + ALIKE).count();
    let all = under + over + 1;
    match (under, over) {
        (0, 0) => None,
        (0, _) => Some(format!("the {low} of {all}")),
        (_, 0) => Some(format!("the {high} of {all}")),
        _ => Some(format!("number {} of {all} from the {high}", over + 1)),
    }
}

pub(super) fn stands(own: [f64; 2], all: &[[f64; 2]]) -> String {
    let [x, y] = own;
    let across = |keep: usize, at: f64, take: usize| -> Vec<f64> {
        let same = all
            .iter()
            .filter(|other| other.get(keep).is_some_and(|to| (to - at).abs() <= ALIKE));
        same.filter_map(|other| other.get(take).copied()).collect()
    };
    let up = ranked(y, &across(0, x, 1), "lowest", "highest");
    let side = ranked(x, &across(1, y, 0), "leftmost", "rightmost");
    let told = [
        up.map(|own| format!(", {own} on the upright line x{}", super::plain(x))),
        side.map(|own| format!(", {own} on the level line y{}", super::plain(y))),
    ];
    told.into_iter().flatten().collect()
}
