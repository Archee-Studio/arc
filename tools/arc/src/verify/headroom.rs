use std::path::Path;

use arc_design::{Check, Design};
use arc_rules::Verdict;
use arc_syntax::{Lines as _, Source};
use serde::Serialize;

use crate::ask::note::Note;

const TOP: usize = 3;
const RANK_TOP: usize = 10;
const TIGHT_PCT: f64 = 50.0;
const EPS: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct RankedMargin {
    pub(crate) rank: usize,
    pub(crate) path: String,
    pub(crate) detail: String,
    pub(crate) lhs: String,
    pub(crate) op: String,
    pub(crate) rhs: String,
    pub(crate) unit: String,
    pub(crate) margin_pct: f64,
    pub(crate) delta: f64,
    pub(crate) delta_text: String,
    pub(crate) source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) rel_diff_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tol_pct: Option<f64>,
}

struct Margin<'a> {
    path: &'a str,
    detail: &'a str,
    pct: f64,
    abs: f64,
}

fn split_cmp(text: &str) -> Option<(&str, &str, &str)> {
    let bytes = text.as_bytes();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut in_str = false;
    let mut escape = false;
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b' ' if paren == 0 && bracket == 0 => {
                let rest = text.get(i..)?;
                for op in [" >= ", " <= ", " == ", " != ", " > ", " < "] {
                    if rest.starts_with(op) {
                        let lhs = text.get(..i)?.trim();
                        let rhs = rest.get(op.len()..)?.trim();
                        return Some((lhs, op.trim(), rhs));
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_value(side: &str) -> (&str, bool) {
    let trimmed = side.trim();
    if !trimmed.ends_with(')') {
        return (trimmed, true);
    }
    let bytes = trimmed.as_bytes();
    let mut depth = 0usize;
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        let Some(&b) = bytes.get(i) else {
            break;
        };
        match b {
            b')' => depth += 1,
            b'(' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let prefix = trimmed.get(..i).unwrap_or("").trim();
                    let inside = trimmed
                        .get(i + 1..trimmed.len().saturating_sub(1))
                        .unwrap_or("")
                        .trim();
                    if prefix.is_empty() || inside.is_empty() {
                        return (trimmed, true);
                    }
                    return (inside, false);
                }
            }
            _ => {}
        }
    }
    (trimmed, true)
}

fn parse_measure(raw: &str) -> Option<(f64, &str)> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i = 0usize;
    if matches!(bytes.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let start_digits = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    if i == start_digits || (i == start_digits + 1 && bytes.get(start_digits) == Some(&b'.')) {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let exp_start = i;
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let exp_digits = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == exp_digits {
            i = exp_start;
        }
    }
    let num: f64 = trimmed.get(..i)?.parse().ok()?;
    if !num.is_finite() {
        return None;
    }
    let unit = trimmed.get(i..)?.trim();
    if !unit.is_empty() {
        let mut chars = unit.chars();
        let first = chars.next()?;
        if !(first.is_alphabetic() || matches!(first, '°' | 'µ' | 'μ' | '%')) {
            return None;
        }
        if !chars.all(|c| {
            c.is_alphanumeric() || matches!(c, '/' | '^' | '°' | 'µ' | 'μ' | '·' | '-' | '_')
        }) {
            return None;
        }
    }
    Some((num, unit))
}

fn margin_of(check: &Check) -> Option<Margin<'_>> {
    if !check.pass {
        return None;
    }
    let (lhs_raw, op, rhs_raw) = split_cmp(&check.detail)?;
    let (lv, _) = extract_value(lhs_raw);
    let (rv, _) = extract_value(rhs_raw);
    let (lhs, lu) = parse_measure(lv)?;
    let (rhs, ru) = parse_measure(rv)?;
    if lu != ru {
        return None;
    }
    let raw_slack = match op {
        ">=" | ">" => lhs - rhs,
        "<=" | "<" => rhs - lhs,
        _ => return None,
    };
    if raw_slack < -EPS {
        return None;
    }
    let slack = raw_slack.max(0.0);
    let pct = if rhs.abs() > 1e-12 {
        (slack / rhs.abs()) * 100.0
    } else if slack <= 1e-12 {
        0.0
    } else {
        100.0
    };
    Some(Margin {
        path: &check.path,
        detail: &check.detail,
        pct,
        abs: slack,
    })
}

fn told(check: &Check, slack: f64) -> bool {
    slack > EPS || !check.file.starts_with("std/")
}

fn tightest(design: &Design, limit: usize) -> Vec<Margin<'_>> {
    let mut margins: Vec<Margin<'_>> = design
        .checks
        .iter()
        .filter_map(|check| margin_of(check).filter(|one| told(check, one.abs)))
        .filter(|m| m.pct <= TIGHT_PCT + EPS)
        .collect();
    margins.sort_by(|a, b| {
        a.pct
            .total_cmp(&b.pct)
            .then_with(|| a.abs.total_cmp(&b.abs))
            .then_with(|| a.path.cmp(b.path))
    });
    margins.truncate(limit);
    margins
}

fn format_pct(pct: f64) -> String {
    if (pct - pct.round()).abs() < 0.05 {
        format!("+{:.0}%", pct.round())
    } else {
        format!("+{pct:.1}%")
    }
}

fn format_delta(slack: f64, unit: &str) -> String {
    let mag = if slack.abs() < 1e-12 {
        "0".to_owned()
    } else if (slack - slack.round()).abs() < 1e-6 && slack.abs() >= 1.0 {
        format!("{:.0}", slack.round())
    } else {
        let s = format!("{slack:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    if unit.is_empty() {
        format!("+{mag}")
    } else {
        format!("+{mag} {unit}")
    }
}

fn format_val(value: f64, unit: &str) -> String {
    let mag = if (value - value.round()).abs() < 1e-6 && value.abs() >= 1.0 {
        format!("{:.0}", value.round())
    } else {
        let s = format!("{value:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    if unit.is_empty() {
        mag
    } else {
        format!("{mag} {unit}")
    }
}

fn ranked_from_detail(path: &str, detail: &str, source: &'static str) -> Option<RankedMargin> {
    let (lhs_raw, op, rhs_raw) = split_cmp(detail)?;
    let (lv, _) = extract_value(lhs_raw);
    let (rv, _) = extract_value(rhs_raw);
    let (lhs, lu) = parse_measure(lv)?;
    let (rhs, ru) = parse_measure(rv)?;
    if lu != ru {
        return None;
    }
    let raw_slack = match op {
        ">=" | ">" => lhs - rhs,
        "<=" | "<" => rhs - lhs,
        _ => return None,
    };
    if raw_slack < -EPS {
        return None;
    }
    let slack = raw_slack.max(0.0);
    let pct = if rhs.abs() > 1e-12 {
        (slack / rhs.abs()) * 100.0
    } else if slack <= 1e-12 {
        0.0
    } else {
        100.0
    };
    Some(RankedMargin {
        rank: 0,
        path: path.to_owned(),
        detail: detail.to_owned(),
        lhs: format_val(lhs, lu),
        op: op.to_owned(),
        rhs: format_val(rhs, ru),
        unit: lu.to_owned(),
        margin_pct: pct,
        delta: slack,
        delta_text: format_delta(slack, lu),
        source,
        rel_diff_pct: None,
        tol_pct: None,
    })
}

pub(crate) fn rank(design: &Design, verdicts: &[Verdict], limit: usize) -> Vec<RankedMargin> {
    let mut rows = Vec::new();
    for check in design.checks.iter().filter(|c| c.pass) {
        let row = ranked_from_detail(&check.path, &check.detail, "check");
        if let Some(row) = row.filter(|row| told(check, row.delta)) {
            rows.push(row);
        }
    }
    for verdict in verdicts.iter().filter(|v| v.pass) {
        let label = if verdict.on.is_empty() {
            verdict.rule.clone()
        } else {
            format!("{} ({})", verdict.rule, verdict.on.join(", "))
        };
        if let Some(disc) = &verdict.discrepancy {
            let margin_pct = (disc.tol_pct - disc.rel_diff_pct).max(0.0);
            rows.push(RankedMargin {
                rank: 0,
                path: label,
                detail: disc.detail.clone(),
                lhs: format_val(disc.left_value, &disc.unit),
                op: "agrees".to_owned(),
                rhs: format_val(disc.right_value, &disc.unit),
                unit: disc.unit.clone(),
                margin_pct,
                delta: disc.abs_diff,
                delta_text: format!("{:.2}% diff (tol {:.2}%)", disc.rel_diff_pct, disc.tol_pct),
                source: "agrees",
                rel_diff_pct: Some(disc.rel_diff_pct),
                tol_pct: Some(disc.tol_pct),
            });
        } else if let Some(row) = ranked_from_detail(&label, &verdict.detail, "rule") {
            rows.push(row);
        }
    }
    rows.sort_by(|a, b| {
        a.margin_pct
            .total_cmp(&b.margin_pct)
            .then_with(|| a.delta.total_cmp(&b.delta))
            .then_with(|| a.path.cmp(&b.path))
    });
    rows.truncate(limit);
    for (idx, row) in rows.iter_mut().enumerate() {
        row.rank = idx + 1;
    }
    rows
}

pub(crate) fn show_ranked(design: &Design, verdicts: &[Verdict], out: &mut String) {
    let rows = rank(design, verdicts, RANK_TOP);
    if rows.is_empty() {
        out.line(format_args!("headroom: no passing inequality checks"));
        return;
    }
    out.line(format_args!("headroom (tightest checks):"));
    for row in rows {
        if row.source == "agrees" {
            out.line(format_args!(
                "  {}. {:>6}  {}: {} ({})",
                row.rank,
                format!("{:.1}%", row.margin_pct),
                row.path,
                row.detail,
                row.delta_text
            ));
        } else {
            out.line(format_args!(
                "  {}. {:>6}  {}: {} {} {} ({})",
                row.rank,
                format!("+{:.1}%", row.margin_pct),
                row.path,
                row.lhs,
                row.op,
                row.rhs,
                row.delta_text
            ));
        }
    }
}

pub(crate) fn show(design: &Design, out: &mut String) {
    let tight = tightest(design, TOP);
    if tight.is_empty() {
        return;
    }
    let items: Vec<String> = tight
        .into_iter()
        .map(|m| format!("{} {} ({})", m.path, m.detail, format_pct(m.pct)))
        .collect();
    out.line(format_args!("headroom: {}", items.join("; ")));
}

fn same_file(check_file: &str, target_file: &str) -> bool {
    if check_file == target_file {
        return true;
    }
    let a = Path::new(check_file).file_name();
    let b = Path::new(target_file).file_name();
    a.is_some() && a == b
}

fn identical_constant_check(check: &Check) -> bool {
    let Some((lhs_raw, op, rhs_raw)) = split_cmp(&check.detail) else {
        return false;
    };
    if !matches!(op, ">=" | ">" | "<=" | "<" | "==" | "!=") {
        return false;
    }
    let (lv, l_lit) = extract_value(lhs_raw);
    let (rv, r_lit) = extract_value(rhs_raw);
    if !l_lit || !r_lit {
        return false;
    }
    let (Some((lhs, lu)), Some((rhs, ru))) = (parse_measure(lv), parse_measure(rv)) else {
        return false;
    };
    lu == ru && (lhs - rhs).abs() <= 1e-12
}

pub(crate) fn dead_checks(file: &str, design: &Design) -> Vec<Note> {
    let mut out = Vec::new();
    for check in &design.checks {
        if check.file.starts_with("std/") {
            continue;
        }
        if identical_constant_check(check) {
            out.push(Note {
                file: check.file.clone(),
                line: check.line,
                at: check.path.clone(),
                message: format!("dead check `{}` compares identical constants", check.test),
                fix: "compare a design variable or computed value instead of two identical constants",
            });
        }
    }
    out.extend(super::lint::echo::echoes(design));
    if file.starts_with("std/") || !file.ends_with(".arcl") {
        return out;
    }
    let Ok(text) = std::fs::read_to_string(file) else {
        return out;
    };
    let source = Source::new(file, text);
    let (parsed, reports) = arc_syntax::parse(&source);
    if !reports.is_empty() {
        return out;
    }
    out.extend(super::lint::source_lint(
        &source, &parsed, design, &same_file,
    ));
    out
}

#[cfg(test)]
#[path = "headroom.test.rs"]
mod tests;
