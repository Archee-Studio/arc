use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::syntax::{Expr, ItemKind, UnaryOp, parse};

use crate::knobs::MachineKnobSpec;
use crate::knobs::discover::unit_expr_text;

pub(crate) fn apply_param_overrides(
    source: &str,
    spec: &MachineKnobSpec,
    values: &BTreeMap<String, f64>,
) -> String {
    if values.is_empty() {
        return source.to_owned();
    }
    let knob_units: BTreeMap<&str, &str> = spec
        .knobs
        .iter()
        .map(|k| (k.input.as_str(), k.unit.as_str()))
        .collect();
    let parsed = parse(source);
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut patched_names: BTreeSet<String> = BTreeSet::new();

    for item in &parsed.file.items {
        let ItemKind::Part(part) = &item.kind else {
            continue;
        };
        for param in &part.params {
            let Some(&val) = values.get(&param.name) else {
                continue;
            };
            let Some(default_expr) = &param.default else {
                continue;
            };
            let span = default_expr.span();
            let start = usize::try_from(span.start).unwrap_or(0);
            let end = usize::try_from(span.end).unwrap_or(0);
            if start < end && end <= source.len() {
                let unit = knob_units
                    .get(param.name.as_str())
                    .copied()
                    .filter(|u| !u.is_empty())
                    .map(str::to_owned)
                    .or_else(|| expr_unit_hint(default_expr))
                    .unwrap_or_default();
                let formatted = format_param_literal(val, &unit);
                replacements.push((start, end, formatted));
                let _ = patched_names.insert(param.name.clone());
            }
        }
    }

    let mut patched = if replacements.is_empty() {
        source.to_owned()
    } else {
        replacements.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut buf = source.to_owned();
        for (start, end, rep) in replacements {
            if start <= end
                && end <= buf.len()
                && buf.is_char_boundary(start)
                && buf.is_char_boundary(end)
            {
                buf.replace_range(start..end, &rep);
            }
        }
        buf
    };

    let remaining: BTreeMap<&str, f64> = values
        .iter()
        .filter(|(k, _)| !patched_names.contains(*k))
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    if !remaining.is_empty() {
        patched = patch_in_lines(&patched, &remaining, &knob_units);
    }
    patched
}

fn expr_unit_hint(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Quantity { unit, .. } => Some(unit_expr_text(unit)),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => expr_unit_hint(inner),
        _ => None,
    }
}

fn format_param_literal(val: f64, unit: &str) -> String {
    let clean = if val == 0.0 { 0.0 } else { val };
    if unit.trim().is_empty() {
        format!("{clean}")
    } else {
        format!("{clean} {}", unit.trim())
    }
}

fn patch_in_lines(
    source: &str,
    values: &BTreeMap<&str, f64>,
    knob_units: &BTreeMap<&str, &str>,
) -> String {
    let mut out = String::with_capacity(source.len());
    for (idx, line) in source.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed = line.trim_start();
        if let Some(after_in) = trimmed.strip_prefix("in ")
            && let Some(eq_idx) = line.find('=')
        {
            let ident_end = after_in
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after_in.len());
            let ident = after_in.get(..ident_end).unwrap_or("");
            if let Some(&val) = values.get(ident) {
                let unit = knob_units.get(ident).copied().unwrap_or("");
                let prefix = line.get(..eq_idx).unwrap_or("");
                let rhs = line.get(eq_idx.saturating_add(1)..).unwrap_or("");
                let has_comma = rhs.trim_end().ends_with(',');
                out.push_str(prefix);
                out.push_str("= ");
                out.push_str(&format_param_literal(val, unit));
                if has_comma {
                    out.push(',');
                }
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::patch_in_lines;

    #[test]
    fn patch_in_lines_preserves_trailing_comma() {
        let src = "in width = 10 mm,\nin height = 20 mm\n";
        let vals = BTreeMap::from([("width", 15.0)]);
        let units = BTreeMap::from([("width", "mm")]);
        assert_eq!(patch_in_lines(src, &vals, &units), "in width = 15 mm,\nin height = 20 mm\n");
    }
}
