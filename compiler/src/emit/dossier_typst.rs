use crate::emit::dossier_model::{
    BeamStationRow, CalcCheck, CalcEquation, CalcTable, CalculationBook, DossierLedger,
    SafetyMarginRow, ShopOpRow, escape_typst, escape_typst_string, format_decimal,
    format_decimal_str, sanitize_typst_math, validate_calculation_book, validate_dossier_ledger,
};
use crate::emit::error::EmitError;

fn status_label(passed: usize, total: usize) -> &'static str {
    if total == 0 {
        "NO CHECKS"
    } else if passed == total {
        "PASS"
    } else {
        "FAIL"
    }
}

fn push_typst_norm_ref(out: &mut String, norm_ref: Option<&str>) {
    match norm_ref {
        Some(r) if !r.trim().is_empty() => {
            out.push_str(&format!("per \\\"{}\\\"", escape_typst(r)));
        }
        _ => out.push('-'),
    }
}

fn push_typst_equation(out: &mut String, eq: &CalcEquation, decimal_comma: bool) {
    let val = format_decimal_str(&eq.value_display, decimal_comma);
    out.push_str("#block(breakable: false, inset: (y: 4pt))[\n");
    out.push_str(&format!("  *{}*", escape_typst(&eq.name)));
    if let Some(r) = eq.norm_ref.as_deref()
        && !r.trim().is_empty()
    {
        out.push_str(&format!(
            " #h(1fr) #text(size: 8pt, style: \"italic\")[per \\\"{}\\\"]",
            escape_typst(r)
        ));
    }
    out.push_str(" \\\n  ");
    let expr = eq.typst_expr.trim();
    if !expr.is_empty() {
        out.push_str(&format!("${}$ #h(0.6em) = #h(0.4em) ", sanitize_typst_math(expr)));
    }
    out.push_str(&escape_typst(&val));
    if !eq.unit.trim().is_empty() {
        out.push_str(&format!(" {}", escape_typst(&eq.unit)));
    }
    out.push_str("\n]\n\n");
}

fn push_typst_table(out: &mut String, table: &CalcTable) {
    if table.headers.is_empty() {
        return;
    }
    let col_count = table.headers.len();
    if !table.caption.trim().is_empty() {
        out.push_str(&format!("*{}*\n\n", escape_typst(&table.caption)));
    }
    out.push_str(&format!("#table(\n  columns: {col_count},\n"));
    out.push_str("  stroke: 0.4pt + luma(160),\n");
    out.push_str("  inset: 5pt,\n");
    out.push_str("  table.header(");
    for (idx, header) in table.headers.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("[*{}*]", escape_typst(header)));
    }
    out.push_str("),\n");
    for row in &table.rows {
        out.push_str("  ");
        for col in 0..col_count {
            if col > 0 {
                out.push_str(", ");
            }
            let cell = row.get(col).map(String::as_str).unwrap_or("");
            out.push_str(&format!("[{}]", escape_typst(cell)));
        }
        out.push_str(",\n");
    }
    out.push_str(")\n\n");
}

fn push_typst_checks_table(out: &mut String, checks: &[&CalcCheck], decimal_comma: bool) {
    out.push_str("#table(\n");
    out.push_str("  columns: (auto, 1fr, auto, auto, auto, auto, auto),\n");
    out.push_str("  stroke: 0.4pt + luma(160),\n");
    out.push_str("  inset: 5pt,\n");
    out.push_str("  table.header([*ID*], [*Description*], [*Actual*], [*Limit*], [*Margin %*], [*Status*], [*Standard Ref*]),\n");
    for check in checks {
        let actual = format_decimal_str(&check.actual_display, decimal_comma);
        let limit = format_decimal_str(&check.limit_display, decimal_comma);
        let margin = format_decimal(check.margin_pct, 2, decimal_comma);
        let verdict = if check.pass { "PASS" } else { "FAIL" };
        out.push_str(&format!(
            "  [{}], [{}], [{}], [{}], [{}], [*{}*], [",
            escape_typst(&check.id),
            escape_typst(&check.description),
            escape_typst(&actual),
            escape_typst(&limit),
            escape_typst(&margin),
            verdict
        ));
        push_typst_norm_ref(out, check.norm_ref.as_deref());
        out.push_str("],\n");
    }
    out.push_str(")\n\n");
}

fn push_typst_safety_margins(out: &mut String, rows: &[SafetyMarginRow], decimal_comma: bool) {
    out.push_str("= Safety-Margin Ledger\n\n");
    out.push_str("#table(\n");
    out.push_str("  columns: (1fr, auto, auto, auto, auto, auto, auto),\n");
    out.push_str("  stroke: 0.4pt + luma(160),\n");
    out.push_str("  inset: 5pt,\n");
    out.push_str(
        "  table.header([*Mode*], [*Demand*], [*Capacity*], [*SF*], [*Req. SF*], [*Status*], [*Norm*]),\n",
    );
    for row in rows {
        let demand = format_decimal(row.demand, 2, decimal_comma);
        let capacity = format_decimal(row.capacity, 2, decimal_comma);
        let sf = format_decimal(row.sf, 2, decimal_comma);
        let req_sf = format_decimal(row.required_sf, 2, decimal_comma);
        out.push_str(&format!(
            "  [{}], [{}], [{}], [{}], [{}], [*{}*], [{}],\n",
            escape_typst(&row.mode),
            escape_typst(&demand),
            escape_typst(&capacity),
            escape_typst(&sf),
            escape_typst(&req_sf),
            escape_typst(&row.status),
            escape_typst(&row.norm)
        ));
    }
    out.push_str(")\n\n");
}

fn push_typst_beam_stations(out: &mut String, rows: &[BeamStationRow], decimal_comma: bool) {
    out.push_str("= Beam1D Shaft Summary\n\n");
    out.push_str("#table(\n");
    out.push_str("  columns: (1fr, auto, auto, auto, auto, auto, auto),\n");
    out.push_str("  stroke: 0.4pt + luma(160),\n");
    out.push_str("  inset: 5pt,\n");
    out.push_str(
        "  table.header([*Station*], [*x (mm)*], [*Mx (Nm)*], [*My (Nm)*], [*T (Nm)*], [*Mtd (Nm)*], [*d min (mm)*]),\n",
    );
    for row in rows {
        let x = format_decimal(row.x_mm, 1, decimal_comma);
        let mx = format_decimal(row.mx_nm, 2, decimal_comma);
        let my = format_decimal(row.my_nm, 2, decimal_comma);
        let tq = format_decimal(row.torque_nm, 2, decimal_comma);
        let mtd = format_decimal(row.m_td_nm, 2, decimal_comma);
        let dmin = format_decimal(row.d_min_mm, 2, decimal_comma);
        out.push_str(&format!(
            "  [{}], [{}], [{}], [{}], [{}], [{}], [{}],\n",
            escape_typst(&row.label),
            escape_typst(&x),
            escape_typst(&mx),
            escape_typst(&my),
            escape_typst(&tq),
            escape_typst(&mtd),
            escape_typst(&dmin)
        ));
    }
    out.push_str(")\n\n");
}

fn push_typst_shop_ops(out: &mut String, rows: &[ShopOpRow]) {
    out.push_str("= Shop Traveler\n\n");
    out.push_str("#table(\n");
    out.push_str("  columns: (auto, auto, auto, 1fr, auto),\n");
    out.push_str("  stroke: 0.4pt + luma(160),\n");
    out.push_str("  inset: 5pt,\n");
    out.push_str(
        "  table.header([*Op*], [*Stage*], [*Workcenter*], [*Spec*], [*Hold Point*]),\n",
    );
    for row in rows {
        out.push_str(&format!(
            "  [{}], [{}], [{}], [{}], [{}],\n",
            escape_typst(&row.op_code),
            escape_typst(&row.stage),
            escape_typst(&row.workcenter),
            escape_typst(&row.spec),
            escape_typst(&row.hold_point)
        ));
    }
    out.push_str(")\n\n");
}

pub fn emit_typst_dossier(book: &CalculationBook) -> Result<String, EmitError> {
    emit_typst_dossier_with_ledger(book, &DossierLedger::default())
}

pub fn emit_typst_dossier_with_ledger(
    book: &CalculationBook,
    ledger: &DossierLedger,
) -> Result<String, EmitError> {
    validate_calculation_book(book)?;
    validate_dossier_ledger(ledger)?;

    let (passed, total) = book.check_counts();
    let overall = status_label(passed, total);
    let decimal_label = if book.decimal_comma {
        "Decimal comma"
    } else {
        "Decimal point"
    };

    let mut out = String::with_capacity(4096);
    out.push_str(&format!(
        "#set document(title: \"{}\", author: \"{}\")\n",
        escape_typst_string(&book.title),
        escape_typst_string(&book.author_org)
    ));
    out.push_str("#set page(\n");
    out.push_str("  paper: \"a4\",\n");
    out.push_str("  margin: (top: 20mm, bottom: 20mm, left: 18mm, right: 18mm),\n");
    out.push_str(&format!(
        "  header: align(right)[#text(size: 8pt, fill: luma(90))[{} | Rev {}]],\n",
        escape_typst(&book.document_id),
        escape_typst(&book.revision)
    ));
    out.push_str("  footer: context [\n");
    out.push_str("    #grid(\n");
    out.push_str("      columns: (1fr, 1fr),\n");
    out.push_str(&format!(
        "      align(left)[#text(size: 8pt, fill: luma(90))[{} | {}]],\n",
        escape_typst(&book.author_org),
        escape_typst(&book.standard_profile)
    ));
    out.push_str(
        "      align(right)[#text(size: 8pt, fill: luma(90))[Page #counter(page).display(\"1 / 1\", both: true)]],\n",
    );
    out.push_str("    )\n");
    out.push_str("  ],\n");
    out.push_str(")\n");
    out.push_str("#set text(size: 10pt)\n");
    out.push_str("#set heading(numbering: \"1.1\")\n\n");

    out.push_str("#rect(width: 100%, inset: 12pt, stroke: 0.8pt + luma(60))[\n");
    out.push_str(&format!(
        "  #text(size: 18pt, weight: \"bold\")[{}]\n\n",
        escape_typst(&book.title)
    ));
    out.push_str("  #grid(\n");
    out.push_str("    columns: (auto, 1fr, auto, 1fr),\n");
    out.push_str("    gutter: 6pt,\n");
    out.push_str(&format!(
        "    [*Document ID:*], [{}], [*Revision:*], [{}],\n",
        escape_typst(&book.document_id),
        escape_typst(&book.revision)
    ));
    out.push_str(&format!(
        "    [*Standard:*], [{}], [*Organization:*], [{}],\n",
        escape_typst(&book.standard_profile),
        escape_typst(&book.author_org)
    ));
    out.push_str(&format!(
        "    [*Notation:*], [{}], [*Status:*], [*{} ({}/{})*],\n",
        decimal_label, overall, passed, total
    ));
    out.push_str("  )\n");
    out.push_str("]\n\n");

    out.push_str("= Verification Matrix\n\n");
    let mut all_checks: Vec<&CalcCheck> = Vec::new();
    for chapter in &book.chapters {
        for check in &chapter.checks {
            all_checks.push(check);
        }
    }
    if all_checks.is_empty() {
        out.push_str("_No verification checks supplied._\n\n");
    } else {
        push_typst_checks_table(&mut out, &all_checks, book.decimal_comma);
        out.push_str(&format!(
            "Summary: *{passed} \\/ {total}* checks passed (overall: *{overall}*).\n\n"
        ));
    }

    for chapter in &book.chapters {
        out.push_str(&format!("= {}\n\n", escape_typst(&chapter.heading)));
        if !chapter.summary.trim().is_empty() {
            out.push_str(&format!("{}\n\n", escape_typst(&chapter.summary)));
        }
        if !chapter.equations.is_empty() {
            out.push_str("== Equations\n\n");
            for eq in &chapter.equations {
                push_typst_equation(&mut out, eq, book.decimal_comma);
            }
        }
        if !chapter.tables.is_empty() {
            out.push_str("== Tables\n\n");
            for table in &chapter.tables {
                push_typst_table(&mut out, table);
            }
        }
        if !chapter.checks.is_empty() {
            out.push_str("== Verification Checks\n\n");
            let chapter_checks: Vec<&CalcCheck> = chapter.checks.iter().collect();
            push_typst_checks_table(&mut out, &chapter_checks, book.decimal_comma);
        }
    }

    out.push_str("= Bill of Materials\n\n");
    if book.bom_rows.is_empty() {
        out.push_str("_No BOM entries supplied._\n\n");
    } else {
        out.push_str("#table(\n");
        out.push_str("  columns: (auto, auto, 1fr, auto, auto, auto),\n");
        out.push_str("  stroke: 0.4pt + luma(160),\n");
        out.push_str("  inset: 5pt,\n");
        out.push_str(
            "  table.header([*Item*], [*Code*], [*Name*], [*Qty*], [*Material*], [*Mass (kg)*]),\n",
        );
        for row in &book.bom_rows {
            let mass = format_decimal(row.mass_kg, 3, book.decimal_comma);
            out.push_str(&format!(
                "  [{}], [{}], [{}], [{}], [{}], [{}],\n",
                row.item_no,
                escape_typst(&row.code),
                escape_typst(&row.name),
                row.qty,
                escape_typst(&row.material),
                escape_typst(&mass)
            ));
        }
        let total_mass = format_decimal(book.total_bom_mass_kg(), 3, book.decimal_comma);
        out.push_str("  table.hline(),\n");
        out.push_str(&format!(
            "  table.cell(colspan: 5)[*Total Mass (kg)*], [*{}*],\n",
            escape_typst(&total_mass)
        ));
        out.push_str(")\n\n");
    }

    if !ledger.safety_margins.is_empty() {
        push_typst_safety_margins(&mut out, &ledger.safety_margins, book.decimal_comma);
    }
    if !ledger.beam_stations.is_empty() {
        push_typst_beam_stations(&mut out, &ledger.beam_stations, book.decimal_comma);
    }
    if !ledger.shop_ops.is_empty() {
        push_typst_shop_ops(&mut out, &ledger.shop_ops);
    }

    out.push_str("= Scope Disclosures (not\\_checked)\n\n");
    if book.scope_disclosures.is_empty() {
        out.push_str("_No scope disclosures recorded._\n");
    } else {
        for item in &book.scope_disclosures {
            out.push_str(&format!("- {}\n", escape_typst(item)));
        }
    }

    Ok(out)
}
