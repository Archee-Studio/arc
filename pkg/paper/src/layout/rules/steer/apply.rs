use arc_kernel::solid::{Box3, V3};
use arc_machine::{Node, Value};

use crate::ink::flat::P2;
use crate::layout::deal::grounded;
use crate::layout::draft::plain;
use crate::layout::marks::Size;
use crate::layout::rules::steer::{CutKind, DimRule, Side, SpanAxis, SpanFact, SpanRole};
use crate::layout::sheet::View;

fn beyond(rules: &[DimRule], label: &str, (from, to): (P2, P2)) -> Option<f64> {
    let label = label.trim_start_matches('\u{2300}');
    let ends = |rule: &DimRule| {
        let way = match rule.steer.side.filter(|_| rule.names(label))? {
            Side::Left => P2::new(-1.0, 0.0),
            Side::Right => P2::new(1.0, 0.0),
            Side::Above => P2::new(0.0, 1.0),
            Side::Below => P2::new(0.0, -1.0),
        };
        let along = from.way(to).dot(way);
        (along.abs() > 0.999).then_some(f64::INFINITY * along.signum())
    };
    rules.iter().find_map(ends)
}

pub(crate) fn asked(root: &Node, mut spans: Vec<(V3, V3)>) -> Vec<(V3, V3)> {
    let items = match root.hint("cad", "dims") {
        Some(Value::List(items)) => items.as_slice(),
        _ => &[],
    };
    let rules: Vec<DimRule> = items
        .iter()
        .filter_map(|value| DimRule::read(value).ok().flatten())
        .collect();
    spans.retain(|(a, b)| {
        let label = format!("{:.0}", (*b - *a).size());
        rules.iter().any(|rule| rule.names(&label))
    });
    spans
}

pub(crate) fn steer_sizes(root: &Node, views: &mut [View], (count, reach): (usize, &Box3)) {
    let limit = if count > 1 { 1 } else { usize::MAX };
    let mut rules = Vec::new();
    for node in root.walk().take(limit) {
        let Some(Value::List(items)) = node.hint("cad", "dims") else {
            continue;
        };
        for value in items {
            if let Ok(Some(rule)) = DimRule::read(value) {
                rules.push(rule);
            }
        }
    }
    if rules.is_empty() {
        return;
    }
    for view in views {
        for size in &mut view.sizes {
            if let Size::Round { from, to, label, at, .. } = size
                && count > 1
            {
                let ends = (view.camera.flat(*from), view.camera.flat(*to));
                let past = beyond(&rules, label, ends);
                *at = at.or(past);
                continue;
            }
            let Size::Span {
                a,
                b,
                label,
                cut,
                base,
                ..
            } = size
            else {
                continue;
            };
            let (fa, fb) = (view.camera.flat(*a), view.camera.flat(*b));
            let axis = if (fa.y - fb.y).abs() < 1e-6 && (fa.x - fb.x).abs() > 1e-6 {
                SpanAxis::Horizontal
            } else if (fa.x - fb.x).abs() < 1e-6 && (fa.y - fb.y).abs() > 1e-6 {
                SpanAxis::Vertical
            } else {
                SpanAxis::Other
            };
            let fact = SpanFact {
                cut: if *cut { CutKind::Cut } else { CutKind::Solid },
                axis,
                role: match base.centres {
                    (true, true) if grounded(*a, *b, reach) => SpanRole::Feet,
                    (true, true) => SpanRole::Centres,
                    _ => SpanRole::Other,
                },
            };
            let own = rules.iter().filter(|rule| rule.matches_view(&view.name));
            let own: Vec<_> = own.filter(|rule| rule.matches_span(label, fact)).collect();
            for rule in own {
                if rule.steer.side.is_some() {
                    base.side = rule.steer.side;
                    base.stated = true;
                }
                if let Some(limits) = rule.limits.as_ref().filter(|_| plain(label)) {
                    label.push_str(limits);
                }
            }
        }
    }
}
