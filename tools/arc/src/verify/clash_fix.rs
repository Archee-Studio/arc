use arc_design::Library;
use arc_syntax::{DIM_STEP, Expr, ExprKind, Join, MachineFix, Member, Source, format_number};

use crate::body::clash::Clash;

const LENGTH_DIMS: [i16; 5] = [DIM_STEP, 0, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EscapeDelta {
    pub(crate) axis: char,
    pub(crate) delta_mm: f64,
}

pub(crate) fn parse_escape_hint(hint: &str) -> Option<EscapeDelta> {
    let (_, after_by) = hint.split_once(" by ")?;
    let (delta_str, after_mm) = after_by.split_once(" mm along ")?;
    let mag: f64 = delta_str.trim().trim_start_matches('+').parse().ok()?;
    let axis_tok = after_mm.split_whitespace().next()?;
    let (sign, axis) = match axis_tok {
        "+X" => (1.0, 'X'),
        "-X" => (-1.0, 'X'),
        "+Y" => (1.0, 'Y'),
        "-Y" => (-1.0, 'Y'),
        "+Z" => (1.0, 'Z'),
        "-Z" => (-1.0, 'Z'),
        _ => return None,
    };
    let delta_mm = sign * mag;
    delta_mm
        .is_finite()
        .then_some(EscapeDelta { axis, delta_mm })
}

fn join_axis(join: &Join) -> Option<char> {
    for field in &join.fields {
        if field.name.text == "along"
            && let ExprKind::Text(val) = &field.value.kind
        {
            return match val.as_str() {
                "x" | "X" => Some('X'),
                "y" | "Y" => Some('Y'),
                "z" | "Z" => Some('Z'),
                _ => None,
            };
        }
    }
    if let Some((_, host)) = &join.host
        && let Some(face) = host.names.last()
    {
        return match face.text.as_str() {
            "left" | "right" => Some('X'),
            "front" | "back" => Some('Y'),
            "top" | "bottom" | "start" | "end" => Some('Z'),
            _ => None,
        };
    }
    None
}

fn split_member_path(path: &str) -> (Option<&str>, &str) {
    let base = path.split('#').next().unwrap_or(path);
    match base.rsplit_once('.') {
        Some((parent, leaf)) => {
            let part = parent.rsplit('.').next();
            (part, leaf)
        }
        None => (None, base),
    }
}

fn join_targets_member(join: &Join, member_name: &str) -> bool {
    join.chain.iter().any(|path| {
        path.names.last().is_some_and(|n| n.text == member_name)
            || path.names.first().is_some_and(|n| n.text == member_name)
    })
}

fn find_join_in_members<'a>(members: &'a [Member], member_name: &str) -> Option<&'a Join> {
    for member in members {
        match member {
            Member::Join(join) if join_targets_member(join, member_name) => return Some(join),
            Member::When { members: inner, .. } => {
                if let Some(found) = find_join_in_members(inner, member_name) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn length_literal(expr: &Expr) -> Option<(f64, String, f64)> {
    match &expr.kind {
        ExprKind::Number {
            value,
            unit: Some(unit),
            ..
        } if unit.dims == LENGTH_DIMS => Some((*value, unit.name.clone(), unit.factor)),
        ExprKind::Number {
            value, unit: None, ..
        } if value.abs() <= 1e-12 => Some((0.0, "mm".to_owned(), 1.0)),
        ExprKind::Negate(inner) => {
            let (val, name, factor) = length_literal(inner)?;
            Some((-val, name, factor))
        }
        _ => None,
    }
}

fn patch_for_target(
    file: &str,
    source: &Source,
    join: &Join,
    target: &str,
    delta: EscapeDelta,
) -> Option<MachineFix> {
    if let Some(axis) = join_axis(join)
        && axis != delta.axis
    {
        return None;
    }
    let at_field = join.fields.iter().find(|f| f.name.text == "at")?;
    let (current_val, unit_name, factor) = length_literal(&at_field.value)?;
    if !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let delta_in_unit = delta.delta_mm / factor;
    let next_val = current_val + delta_in_unit;
    if !next_val.is_finite() {
        return None;
    }
    let formatted = format_number(next_val);
    let span = at_field.value.span;
    if span.start >= span.end || span.end > source.text.len() {
        return None;
    }
    Some(MachineFix {
        title: format!(
            "shift `{target}` join `at` by {:+.1} mm along {}",
            delta.delta_mm, delta.axis
        ),
        file: file.to_owned(),
        start: span.start,
        end: span.end,
        replacement: format!("{formatted} {unit_name}"),
    })
}

fn try_target(library: &Library, target: &str, delta: EscapeDelta) -> Option<MachineFix> {
    let (owner_part, member_name) = split_member_path(target);
    for loaded in &library.files {
        for part in &loaded.file.parts {
            if let Some(owner) = owner_part
                && part.name.text != owner
            {
                continue;
            }
            if let Some(join) = find_join_in_members(&part.members, member_name)
                && let Some(fix) =
                    patch_for_target(&loaded.source.name, &loaded.source, join, target, delta)
            {
                return Some(fix);
            }
        }
    }
    if owner_part.is_some() {
        for loaded in &library.files {
            for part in &loaded.file.parts {
                if let Some(join) = find_join_in_members(&part.members, member_name)
                    && let Some(fix) =
                        patch_for_target(&loaded.source.name, &loaded.source, join, target, delta)
                {
                    return Some(fix);
                }
            }
        }
    }
    None
}

pub(crate) fn fix_for_clash(library: &Library, clash: &Clash) -> Option<MachineFix> {
    let hint = clash.escape_hint()?;
    let delta = parse_escape_hint(hint)?;
    if let Some(fix) = try_target(library, &clash.a, delta) {
        return Some(fix);
    }
    let flipped = EscapeDelta {
        axis: delta.axis,
        delta_mm: -delta.delta_mm,
    };
    try_target(library, &clash.b, flipped)
}

pub(crate) fn fixes_for_clashes(library: &Library, clashes: &[Clash]) -> Vec<MachineFix> {
    clashes
        .iter()
        .filter_map(|clash| fix_for_clash(library, clash))
        .collect()
}

#[cfg(test)]
#[path = "clash_fix.test.rs"]
mod tests;
