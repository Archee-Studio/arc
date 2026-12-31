use arc_machine::{Node, Value};

use crate::layout::marks::{Size, shows};
use crate::layout::rules::steer::DimRule;
use crate::layout::sheet::View;

pub(crate) fn repeat_requested(root: &Node, views: &mut [View]) {
    let Some(Value::List(items)) = root.hint("cad", "dims") else {
        return;
    };
    let rules: Vec<DimRule> = items
        .iter()
        .filter_map(|v| DimRule::read(v).ok().flatten())
        .filter(|r| r.steer.view.is_some() && r.label.is_some())
        .collect();
    if rules.is_empty() {
        return;
    }
    let pool: Vec<Size> = views
        .iter()
        .flat_map(|v| v.sizes.iter().cloned())
        .filter(|s| matches!(s, Size::Span { .. }))
        .collect();
    if pool.is_empty() {
        return;
    }
    for rule in rules {
        let Some(target) = rule.steer.view.as_deref() else {
            continue;
        };
        let Some(wanted) = rule.label.as_deref() else {
            continue;
        };
        let norm = |s: &str| {
            s.trim()
                .replace(',', ".")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let wanted_norm = norm(wanted);
        let Some(view) = views.iter_mut().find(|v| v.name == target) else {
            continue;
        };
        let already = view.sizes.iter().any(|s| match s {
            Size::Span { label, .. } => norm(label) == wanted_norm,
            _ => false,
        });
        if already {
            continue;
        }
        let matching = pool.iter().find(|s| match s {
            Size::Span { label, .. } => {
                norm(label) == wanted_norm && shows(s, &view.camera, &view.name) > 0
            }
            _ => false,
        });
        if let Some(mut cloned) = matching.cloned() {
            if let Size::Span { base, .. } = &mut cloned
                && rule.steer.side.is_some()
            {
                base.side = rule.steer.side;
                base.stated = true;
            }
            view.sizes.push(cloned);
        }
    }
}
