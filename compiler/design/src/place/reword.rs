use arc_syntax::{Join, Place};

use super::Placer;
use super::stand::{Base, Look};
use super::way::Way;
use crate::eval::Found;

const FLAT: [(&str, [Way; 2]); 6] = [
    ("front", [Way::Left, Way::Bottom]),
    ("back", [Way::Left, Way::Bottom]),
    ("left", [Way::Front, Way::Bottom]),
    ("right", [Way::Front, Way::Bottom]),
    ("top", [Way::Front, Way::Left]),
    ("bottom", [Way::Front, Way::Left]),
];

impl Placer<'_, '_> {
    pub(super) fn reword(&self, file: usize, join: &Join, hosts: &[Base]) -> Found<String> {
        let source = self.engine.source(file);
        let words = |span: arc_syntax::Span| source.text.get(span.start..span.end).unwrap_or("");
        let look = hosts.first().map(|host| host.look);
        let enters = matches!(join.host, Some((Place::In, _)));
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
        let named = join.fields.iter();
        let named = named.filter_map(|field| Way::named(&field.name.text));
        let mut taken: Vec<usize> = sides.chain(entered).chain(named).map(Way::axis).collect();
        let pitched = join.fields.iter().any(|field| field.name.text == "pitch");
        let mut fields = Vec::new();
        let mut moved = None;
        for field in &join.fields {
            let own = field.name.text.as_str();
            let ways = match own {
                "at" => [at, across],
                "across" => [across, at],
                "around" | "centre" | "flip" | "centred" => continue,
                "count" if !pitched => continue,
                _ => {
                    fields.push(words(field.name.span.to(field.value.span)).to_owned());
                    continue;
                }
            };
            if matches!(look, Some(Look::Face)) {
                continue;
            }
            if let Some(way) = ways.into_iter().find(|way| !taken.contains(&way.axis())) {
                taken.push(way.axis());
                fields.push(format!("{} = {}", way.name(), words(field.value.span)));
                moved = moved.or(Some(way.name()));
            }
        }
        if (0..3).any(|axis| !taken.contains(&axis)) {
            fields.push("centred = true".to_owned());
        }
        let chain: Vec<String> = join.chain.iter().map(arc_syntax::Path::text).collect();
        let mut names: Vec<String> = hosts.iter().map(|host| host.name.clone()).collect();
        if let (Some(first), Some(Look::Whole), true) = (names.first_mut(), look, enters) {
            first.push_str(".top");
        }
        let line = format!(
            "`join {} {} {} {{ {} }}`",
            chain.join(", "),
            if enters { "in" } else { "on" },
            names.join(", "),
            fields.join(", ")
        );
        Ok(moved.map_or_else(
            || format!("write {line}"),
            |way| format!("write {line}; `{way}` counts from the {way} side of the host"),
        ))
    }
}
