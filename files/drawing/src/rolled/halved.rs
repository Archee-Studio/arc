use std::collections::BTreeSet;

use arc_geom::sheet::Item;
use arc_syntax::Lines as _;

use super::flat::Flat;
use super::mate::Lie;
use super::teeth::Cut;
use super::twin::halves;
use super::{Row, plain};

pub(super) fn told(
    out: &mut String,
    (items, all, cuts): (&[Item], &[Flat], &[Cut]),
    known: &BTreeSet<&str>,
) {
    let mut lines: Vec<String> = Vec::new();
    for (pair, lies) in halves(cuts, all) {
        let [first, last] = pair.each_ref().map(|own| Row::of(items, all, own));
        let held = |own: &Row| own.handles.iter().any(|name| known.contains(name.as_str()));
        if first.handles.is_empty() || last.handles.is_empty() || held(&first) || held(&last) {
            continue;
        }
        let ([x0, y0, x1, y1], [a0, b0, a1, b1]) = (first.area.map(plain), last.area.map(plain));
        let (near, far) = (first.handles.join(" "), last.handles.join(" "));
        let line = if lies == Lie::Upright {
            format!(" y{y0}..{y1}: left x{x0}..{x1} {near}; right x{a0}..{a1} {far}")
        } else {
            format!(" x{x0}..{x1}: upper y{b0}..{b1} {far}; lower y{y0}..{y1} {near}")
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return;
    }
    out.line(format_args!(
        "hatched halves that mirror each other about a line drawn midway, {}; most often one round part cut open, each half with its own items:",
        lines.len()
    ));
    for line in lines {
        out.line(format_args!("{line}"));
    }
}
