use arc_compiler::syntax::JoinKind;

use super::stand::{Base, Look};
use super::types::RawJoin;
use super::way::Way;

const FLAT: [(&str, [Way; 2]); 6] = [
    ("front", [Way::Left, Way::Bottom]),
    ("back", [Way::Left, Way::Bottom]),
    ("left", [Way::Front, Way::Bottom]),
    ("right", [Way::Front, Way::Bottom]),
    ("top", [Way::Front, Way::Left]),
    ("bottom", [Way::Front, Way::Left]),
];

pub(super) fn reword(join: &RawJoin, hosts: &[Base]) -> String {
    let look = hosts.first().map(|host| host.look);
    let enters = join.kind == JoinKind::In && !join.hosts.is_empty();
    let last = match look {
        Some(Look::Side(way)) => way.name(),
        Some(Look::Whole) if enters => "top",
        _ => "",
    };
    let face = FLAT.iter().find(|(name, _)| *name == last);
    let [across, at] = face.map_or([Way::Front, Way::Left], |(_, ways)| *ways);
    let sides = hosts.iter().filter_map(|host| match host.look {
        Look::Side(way) => Some(way),
        _ => None,
    });
    let entered = (last == "top").then_some(Way::Top);
    let named = join.options.keys().filter_map(|name| Way::named(name));
    let mut taken: Vec<usize> = sides.chain(entered).chain(named).map(Way::axis).collect();
    let pitched = join.options.contains_key("pitch");
    let mut fields = Vec::new();
    let mut moved = None;
    for (own, value) in &join.options {
        let ways = match own.as_str() {
            "at" => [at, across],
            "across" => [across, at],
            "around" | "centre" | "flip" | "centred" => continue,
            "count" if !pitched => continue,
            _ => {
                fields.push(format!("{own} = {value}"));
                continue;
            }
        };
        if matches!(look, Some(Look::Face)) {
            continue;
        }
        if let Some(way) = ways.into_iter().find(|way| !taken.contains(&way.axis())) {
            taken.push(way.axis());
            fields.push(format!("{} = {value}", way.name()));
            moved = moved.or(Some(way.name()));
        }
    }
    if (0..3).any(|axis| !taken.contains(&axis)) {
        fields.push("centred = true".to_owned());
    }
    let mut names: Vec<String> = hosts.iter().map(|host| host.name.clone()).collect();
    if let (Some(first), Some(Look::Whole), true) = (names.first_mut(), look, enters) {
        first.push_str(".top");
    }
    let line = format!(
        "`join {} {} {} {{ {} }}`",
        join.targets.join(", "),
        if enters { "in" } else { "on" },
        names.join(", "),
        fields.join(", ")
    );
    moved.map_or_else(
        || format!("write {line}"),
        |way| format!("write {line}; `{way}` counts from the {way} side of the host"),
    )
}
