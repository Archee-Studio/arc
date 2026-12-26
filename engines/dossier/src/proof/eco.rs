use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::Lines as _;

const PARAM_EPS: f64 = 1e-12;

#[derive(Clone, Debug, PartialEq)]
pub struct ParamValue {
    pub value: f64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomLine {
    pub part_number: String,
    pub description: String,
    pub qty: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RevisionSnapshot {
    pub params: BTreeMap<String, ParamValue>,
    pub mass_kg: f64,
    pub bom: Vec<BomLine>,
    pub checks: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParamChange {
    pub key: String,
    pub old: Option<f64>,
    pub new: Option<f64>,
    pub unit: String,
    pub delta_pct: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BomChangeKind {
    Added,
    Removed,
    QtyChanged,
}

impl BomChangeKind {
    const fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::QtyChanged => "Qty changed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomChange {
    pub part_number: String,
    pub description: String,
    pub kind: BomChangeKind,
    pub old_qty: Option<u32>,
    pub new_qty: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    NewlyPassing,
    Regression,
    AddedPassing,
    AddedFailing,
    RemovedPassing,
    RemovedFailing,
}

impl CheckOutcome {
    const fn label(self) -> &'static str {
        match self {
            Self::NewlyPassing => "Newly passing",
            Self::Regression => "Regression!",
            Self::AddedPassing => "Added (pass)",
            Self::AddedFailing => "Added (fail)",
            Self::RemovedPassing => "Removed (was pass)",
            Self::RemovedFailing => "Removed (was fail)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckChange {
    pub check_id: String,
    pub outcome: CheckOutcome,
    pub old_pass: Option<bool>,
    pub new_pass: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EcoReport {
    pub rev_from: String,
    pub rev_to: String,
    pub param_changes: Vec<ParamChange>,
    pub mass_old_kg: f64,
    pub mass_new_kg: f64,
    pub mass_delta_kg: f64,
    pub mass_delta_pct: Option<f64>,
    pub bom_changes: Vec<BomChange>,
    pub check_changes: Vec<CheckChange>,
    pub has_regression: bool,
}

fn delta_pct(old: f64, new: f64) -> Option<f64> {
    if old.is_finite() && new.is_finite() && old.abs() > 0.0 {
        Some((new - old) / old.abs() * 100.0)
    } else {
        None
    }
}

fn aggregate_bom(lines: &[BomLine]) -> BTreeMap<&str, (&str, u32)> {
    let mut map: BTreeMap<&str, (&str, u32)> = BTreeMap::new();
    for line in lines {
        let entry = map
            .entry(line.part_number.as_str())
            .or_insert((line.description.as_str(), 0));
        if entry.0.is_empty() && !line.description.is_empty() {
            entry.0 = line.description.as_str();
        }
        entry.1 = entry.1.saturating_add(line.qty);
    }
    map
}

fn diff_params(
    old: &BTreeMap<String, ParamValue>,
    new: &BTreeMap<String, ParamValue>,
) -> Vec<ParamChange> {
    let keys: BTreeSet<&str> = old.keys().chain(new.keys()).map(String::as_str).collect();
    let mut out = Vec::new();
    for key in keys {
        match (old.get(key), new.get(key)) {
            (Some(a), Some(b)) => {
                let unit_changed = a.unit != b.unit;
                let value_changed = (a.value - b.value).abs() > PARAM_EPS;
                if unit_changed || value_changed {
                    let pct = if unit_changed {
                        None
                    } else {
                        delta_pct(a.value, b.value)
                    };
                    let unit = if unit_changed {
                        format!("{} -> {}", a.unit, b.unit)
                    } else {
                        b.unit.clone()
                    };
                    out.push(ParamChange {
                        key: key.to_owned(),
                        old: Some(a.value),
                        new: Some(b.value),
                        unit,
                        delta_pct: pct,
                    });
                }
            }
            (None, Some(b)) => out.push(ParamChange {
                key: key.to_owned(),
                old: None,
                new: Some(b.value),
                unit: b.unit.clone(),
                delta_pct: None,
            }),
            (Some(a), None) => out.push(ParamChange {
                key: key.to_owned(),
                old: Some(a.value),
                new: None,
                unit: a.unit.clone(),
                delta_pct: None,
            }),
            (None, None) => {}
        }
    }
    out
}

fn diff_bom(old: &[BomLine], new: &[BomLine]) -> Vec<BomChange> {
    let old_bom = aggregate_bom(old);
    let new_bom = aggregate_bom(new);
    let keys: BTreeSet<&str> = old_bom.keys().chain(new_bom.keys()).copied().collect();
    let mut out = Vec::new();
    for part in keys {
        match (old_bom.get(part), new_bom.get(part)) {
            (None, Some(&(desc, qty))) => out.push(BomChange {
                part_number: part.to_owned(),
                description: desc.to_owned(),
                kind: BomChangeKind::Added,
                old_qty: None,
                new_qty: Some(qty),
            }),
            (Some(&(desc, qty)), None) => out.push(BomChange {
                part_number: part.to_owned(),
                description: desc.to_owned(),
                kind: BomChangeKind::Removed,
                old_qty: Some(qty),
                new_qty: None,
            }),
            (Some(&(old_desc, old_qty)), Some(&(new_desc, new_qty))) if old_qty != new_qty => {
                let desc = if new_desc.is_empty() {
                    old_desc
                } else {
                    new_desc
                };
                out.push(BomChange {
                    part_number: part.to_owned(),
                    description: desc.to_owned(),
                    kind: BomChangeKind::QtyChanged,
                    old_qty: Some(old_qty),
                    new_qty: Some(new_qty),
                });
            }
            _ => {}
        }
    }
    out
}

fn diff_checks(
    old: &BTreeMap<String, bool>,
    new: &BTreeMap<String, bool>,
) -> (Vec<CheckChange>, bool) {
    let keys: BTreeSet<&str> = old.keys().chain(new.keys()).map(String::as_str).collect();
    let mut out = Vec::new();
    let mut has_regression = false;
    for id in keys {
        let old_pass = old.get(id).copied();
        let new_pass = new.get(id).copied();
        let outcome = match (old_pass, new_pass) {
            (Some(false), Some(true)) => Some(CheckOutcome::NewlyPassing),
            (Some(true), Some(false)) => {
                has_regression = true;
                Some(CheckOutcome::Regression)
            }
            (None, Some(true)) => Some(CheckOutcome::AddedPassing),
            (None, Some(false)) => Some(CheckOutcome::AddedFailing),
            (Some(true), None) => Some(CheckOutcome::RemovedPassing),
            (Some(false), None) => Some(CheckOutcome::RemovedFailing),
            _ => None,
        };
        if let Some(outcome) = outcome {
            out.push(CheckChange {
                check_id: id.to_owned(),
                outcome,
                old_pass,
                new_pass,
            });
        }
    }
    (out, has_regression)
}

#[must_use]
pub fn build_eco(
    rev_from: &str,
    rev_to: &str,
    old: &RevisionSnapshot,
    new: &RevisionSnapshot,
) -> EcoReport {
    let param_changes = diff_params(&old.params, &new.params);
    let bom_changes = diff_bom(&old.bom, &new.bom);
    let (check_changes, has_regression) = diff_checks(&old.checks, &new.checks);
    let mass_delta_kg = new.mass_kg - old.mass_kg;
    let mass_delta_pct = delta_pct(old.mass_kg, new.mass_kg);

    EcoReport {
        rev_from: rev_from.to_owned(),
        rev_to: rev_to.to_owned(),
        param_changes,
        mass_old_kg: old.mass_kg,
        mass_new_kg: new.mass_kg,
        mass_delta_kg,
        mass_delta_pct,
        bom_changes,
        check_changes,
        has_regression,
    }
}

fn fmt_opt_num(value: Option<f64>) -> String {
    value.map_or_else(|| "\u{2013}".to_owned(), |v| format!("{v:.4}"))
}

fn fmt_opt_pct(value: Option<f64>) -> String {
    value.map_or_else(|| "\u{2013}".to_owned(), |v| format!("{v:+.2}%"))
}

fn fmt_opt_qty(value: Option<u32>) -> String {
    value.map_or_else(|| "\u{2013}".to_owned(), |v| v.to_string())
}

fn fmt_opt_pass(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Pass",
        Some(false) => "Fail",
        None => "\u{2013}",
    }
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn typ_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn typ_cell(text: &str) -> String {
    format!("[#{}]", typ_str(text))
}

fn ln(out: &mut String, text: &str) {
    out.push_str(text);
    out.push('\n');
}

fn md_params(out: &mut String, changes: &[ParamChange]) {
    ln(out, "## Parameter Changes");
    out.push('\n');
    if changes.is_empty() {
        ln(out, "No parameter changes.");
        return;
    }
    ln(out, "| Parameter | Old | New | Unit | Delta (%) |");
    ln(out, "| --- | ---: | ---: | --- | ---: |");
    for ch in changes {
        out.line(format_args!(
            "| {} | {} | {} | {} | {} |",
            md_cell(&ch.key),
            fmt_opt_num(ch.old),
            fmt_opt_num(ch.new),
            md_cell(&ch.unit),
            fmt_opt_pct(ch.delta_pct)
        ));
    }
}

fn md_bom(out: &mut String, changes: &[BomChange]) {
    ln(out, "## BOM Changes");
    out.push('\n');
    if changes.is_empty() {
        ln(out, "No BOM changes.");
        return;
    }
    ln(
        out,
        "| Part Number | Description | Change | Old Qty | New Qty |",
    );
    ln(out, "| --- | --- | --- | ---: | ---: |");
    for ch in changes {
        out.line(format_args!(
            "| {} | {} | {} | {} | {} |",
            md_cell(&ch.part_number),
            md_cell(&ch.description),
            ch.kind.label(),
            fmt_opt_qty(ch.old_qty),
            fmt_opt_qty(ch.new_qty)
        ));
    }
}

fn md_checks(out: &mut String, changes: &[CheckChange]) {
    ln(out, "## Verification Check Changes");
    out.push('\n');
    if changes.is_empty() {
        ln(out, "No verification check changes.");
        return;
    }
    ln(out, "| Check | Old | New | Outcome |");
    ln(out, "| --- | --- | --- | --- |");
    for ch in changes {
        let label = if ch.outcome == CheckOutcome::Regression {
            format!("**{}**", ch.outcome.label())
        } else {
            ch.outcome.label().to_owned()
        };
        out.line(format_args!(
            "| {} | {} | {} | {} |",
            md_cell(&ch.check_id),
            fmt_opt_pass(ch.old_pass),
            fmt_opt_pass(ch.new_pass),
            label
        ));
    }
}

#[must_use]
pub fn render_eco_markdown(report: &EcoReport) -> String {
    let mut out = String::new();
    ln(&mut out, "# Engineering Change Order");
    out.push('\n');
    out.line(format_args!(
        "Revision: `{}` -> `{}`",
        report.rev_from, report.rev_to
    ));
    let status = if report.has_regression {
        "Regression! Review required"
    } else {
        "No check regressions"
    };
    out.line(format_args!("Status: **{status}**"));
    out.push('\n');
    ln(&mut out, "## Mass Summary");
    out.push('\n');
    ln(
        &mut out,
        "| Previous (kg) | Revised (kg) | Delta (kg) | Delta (%) |",
    );
    ln(&mut out, "| ---: | ---: | ---: | ---: |");
    out.line(format_args!(
        "| {:.4} | {:.4} | {:+.4} | {} |",
        report.mass_old_kg,
        report.mass_new_kg,
        report.mass_delta_kg,
        fmt_opt_pct(report.mass_delta_pct)
    ));
    out.push('\n');
    md_params(&mut out, &report.param_changes);
    out.push('\n');
    md_bom(&mut out, &report.bom_changes);
    out.push('\n');
    md_checks(&mut out, &report.check_changes);
    out
}

fn typ_params(out: &mut String, changes: &[ParamChange]) {
    ln(out, "== Parameter Changes");
    if changes.is_empty() {
        ln(out, "No parameter changes.");
        return;
    }
    ln(out, "#table(");
    ln(out, "  columns: (2fr, 1fr, 1fr, 1fr, 1fr),");
    ln(
        out,
        "  [*Parameter*], [*Old*], [*New*], [*Unit*], [*Delta (%)*],",
    );
    for ch in changes {
        out.line(format_args!(
            "  {}, {}, {}, {}, {},",
            typ_cell(&ch.key),
            typ_cell(&fmt_opt_num(ch.old)),
            typ_cell(&fmt_opt_num(ch.new)),
            typ_cell(&ch.unit),
            typ_cell(&fmt_opt_pct(ch.delta_pct))
        ));
    }
    ln(out, ")");
}

fn typ_bom(out: &mut String, changes: &[BomChange]) {
    ln(out, "== BOM Changes");
    if changes.is_empty() {
        ln(out, "No BOM changes.");
        return;
    }
    ln(out, "#table(");
    ln(out, "  columns: (1.5fr, 2.5fr, 1.2fr, 0.8fr, 0.8fr),");
    ln(
        out,
        "  [*Part Number*], [*Description*], [*Change*], [*Old Qty*], [*New Qty*],",
    );
    for ch in changes {
        out.line(format_args!(
            "  {}, {}, {}, {}, {},",
            typ_cell(&ch.part_number),
            typ_cell(&ch.description),
            typ_cell(ch.kind.label()),
            typ_cell(&fmt_opt_qty(ch.old_qty)),
            typ_cell(&fmt_opt_qty(ch.new_qty))
        ));
    }
    ln(out, ")");
}

fn typ_checks(out: &mut String, changes: &[CheckChange]) {
    ln(out, "== Verification Check Changes");
    if changes.is_empty() {
        ln(out, "No verification check changes.");
        return;
    }
    ln(out, "#table(");
    ln(out, "  columns: (2fr, 0.8fr, 0.8fr, 1.4fr),");
    ln(out, "  [*Check*], [*Old*], [*New*], [*Outcome*],");
    for ch in changes {
        let outcome = if ch.outcome == CheckOutcome::Regression {
            format!("[*#{}*]", typ_str(ch.outcome.label()))
        } else {
            typ_cell(ch.outcome.label())
        };
        out.line(format_args!(
            "  {}, {}, {}, {},",
            typ_cell(&ch.check_id),
            typ_cell(fmt_opt_pass(ch.old_pass)),
            typ_cell(fmt_opt_pass(ch.new_pass)),
            outcome
        ));
    }
    ln(out, ")");
}

#[must_use]
pub fn render_eco_typst(report: &EcoReport) -> String {
    let mut out = String::new();
    ln(&mut out, "#let ink = luma(28)");
    ln(&mut out, "#let faint = luma(105)");
    ln(&mut out, "#let rule = 0.45pt + luma(165)");
    ln(&mut out, "#let strong-rule = 0.8pt + luma(75)");
    ln(&mut out, "#let tint = luma(242)");
    ln(&mut out, "#set page(paper: \"a4\", margin: 20mm)");
    ln(&mut out, "#set text(size: 9.5pt, fill: ink)");
    ln(
        &mut out,
        "#set table(stroke: (x, y) => if y == 0 { (top: strong-rule, bottom: rule) } else { (bottom: rule) }, inset: (x: 6pt, y: 4.5pt), fill: (x, y) => if y == 0 { tint } else { none })",
    );
    out.push('\n');
    ln(&mut out, "= Engineering Change Order");
    out.push('\n');
    out.line(format_args!(
        "#text(fill: faint)[Revision #{} #sym.arrow #{}]",
        typ_str(&report.rev_from),
        typ_str(&report.rev_to)
    ));
    out.push('\n');
    let status = if report.has_regression {
        "Regression! Review required."
    } else {
        "No verification regressions."
    };
    out.line(format_args!("*Status:* #{}", typ_str(status)));
    out.push('\n');
    ln(&mut out, "#line(length: 100%, stroke: strong-rule)");
    out.push('\n');
    ln(&mut out, "== Mass Summary");
    ln(&mut out, "#table(");
    ln(&mut out, "  columns: (1fr, 1fr, 1fr, 1fr),");
    ln(
        &mut out,
        "  [*Previous (kg)*], [*Revised (kg)*], [*Delta (kg)*], [*Delta (%)*],",
    );
    out.line(format_args!(
        "  {}, {}, {}, {},",
        typ_cell(&format!("{:.4}", report.mass_old_kg)),
        typ_cell(&format!("{:.4}", report.mass_new_kg)),
        typ_cell(&format!("{:+.4}", report.mass_delta_kg)),
        typ_cell(&fmt_opt_pct(report.mass_delta_pct))
    ));
    ln(&mut out, ")");
    out.push('\n');
    typ_params(&mut out, &report.param_changes);
    out.push('\n');
    typ_bom(&mut out, &report.bom_changes);
    out.push('\n');
    typ_checks(&mut out, &report.check_changes);
    out.push('\n');
    ln(&mut out, "== Review and Approval");
    ln(&mut out, "#table(");
    ln(&mut out, "  columns: (1.2fr, 2fr, 1.5fr, 1fr),");
    ln(&mut out, "  [*Role*], [*Name*], [*Signature*], [*Date*],");
    ln(&mut out, "  [Originator], [], [], [],");
    ln(&mut out, "  [Checker], [], [], [],");
    ln(&mut out, "  [Approver], [], [], [],");
    ln(&mut out, ")");
    out
}
