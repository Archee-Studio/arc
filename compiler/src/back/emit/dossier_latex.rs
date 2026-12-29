use crate::back::emit::dossier_model::{
    CalcCheck, CalcEquation, CalcTable, CalculationBook, escape_latex, format_decimal,
    format_decimal_str, sanitize_latex_math, validate_calculation_book,
};
use crate::back::emit::error::EmitError;

fn status_label(passed: usize, total: usize) -> &'static str {
    if total == 0 {
        "NO CHECKS"
    } else if passed == total {
        "PASS"
    } else {
        "FAIL"
    }
}

fn push_latex_norm_ref(out: &mut String, norm_ref: Option<&str>) {
    match norm_ref {
        Some(r) if !r.trim().is_empty() => {
            out.push_str(&format!("per \"{}\"", escape_latex(r)));
        }
        _ => out.push('-'),
    }
}

fn push_latex_equation(out: &mut String, eq: &CalcEquation, decimal_comma: bool) {
    let val = format_decimal_str(&eq.value_display, decimal_comma);
    out.push_str(&format!(
        "\\noindent\\textbf{{{}}}\n\\begin{{equation}}\n  ",
        escape_latex(&eq.name)
    ));
    let expr = eq.latex_expr.trim();
    if !expr.is_empty() {
        out.push_str(&format!("{} = ", sanitize_latex_math(expr)));
    }
    out.push_str(&format!("\\text{{{}}}", escape_latex(&val)));
    if !eq.unit.trim().is_empty() {
        out.push_str(&format!("\\;\\text{{{}}}", escape_latex(&eq.unit)));
    }
    if let Some(r) = eq.norm_ref.as_deref()
        && !r.trim().is_empty()
    {
        out.push_str(&format!(
            " \\quad \\text{{per \"{}\"}}",
            escape_latex(r)
        ));
    }
    out.push_str("\n\\end{equation}\n\n");
}

fn push_latex_table(out: &mut String, table: &CalcTable) {
    if table.headers.is_empty() {
        return;
    }
    let col_count = table.headers.len();
    let spec = "l".repeat(col_count);
    out.push_str(&format!("\\begin{{longtable}}{{@{{}}{spec}@{{}}}}\n"));
    if !table.caption.trim().is_empty() {
        out.push_str(&format!("\\caption{{{}}}\\\\\n", escape_latex(&table.caption)));
    }
    out.push_str("\\toprule\n");
    for (idx, header) in table.headers.iter().enumerate() {
        if idx > 0 {
            out.push_str(" & ");
        }
        out.push_str(&format!("\\textbf{{{}}}", escape_latex(header)));
    }
    out.push_str(" \\\\\n\\midrule\n\\endhead\n");
    out.push_str("\\bottomrule\n\\endfoot\n");
    for row in &table.rows {
        for col in 0..col_count {
            if col > 0 {
                out.push_str(" & ");
            }
            let cell = row.get(col).map(String::as_str).unwrap_or("");
            out.push_str(&escape_latex(cell));
        }
        out.push_str(" \\\\\n");
    }
    out.push_str("\\end{longtable}\n\n");
}

fn push_latex_checks_table(out: &mut String, checks: &[&CalcCheck], decimal_comma: bool) {
    out.push_str("\\begin{longtable}{@{}llp{4.5cm}rrrl@{}}\n");
    out.push_str("\\toprule\n");
    out.push_str("\\textbf{ID} & \\textbf{Status} & \\textbf{Description} & \\textbf{Actual} & \\textbf{Limit} & \\textbf{Margin \\%} & \\textbf{Standard Ref} \\\\\n");
    out.push_str("\\midrule\n\\endhead\n");
    out.push_str("\\bottomrule\n\\endfoot\n");
    for check in checks {
        let actual = format_decimal_str(&check.actual_display, decimal_comma);
        let limit = format_decimal_str(&check.limit_display, decimal_comma);
        let margin = format_decimal(check.margin_pct, 2, decimal_comma);
        let verdict = if check.pass { "PASS" } else { "FAIL" };
        out.push_str(&format!(
            "{} & \\textbf{{{}}} & {} & {} & {} & {} & ",
            escape_latex(&check.id),
            verdict,
            escape_latex(&check.description),
            escape_latex(&actual),
            escape_latex(&limit),
            escape_latex(&margin)
        ));
        push_latex_norm_ref(out, check.norm_ref.as_deref());
        out.push_str(" \\\\\n");
    }
    out.push_str("\\end{longtable}\n\n");
}

pub fn emit_latex_dossier(book: &CalculationBook) -> Result<String, EmitError> {
    validate_calculation_book(book)?;

    let (passed, total) = book.check_counts();
    let overall = status_label(passed, total);
    let decimal_marker = if book.decimal_comma { "," } else { "." };
    let decimal_label = if book.decimal_comma {
        "Decimal comma"
    } else {
        "Decimal point"
    };

    let mut out = String::with_capacity(4096);
    out.push_str("\\documentclass[11pt,a4paper]{article}\n");
    out.push_str("\\usepackage[T1]{fontenc}\n");
    out.push_str("\\usepackage[utf8]{inputenc}\n");
    out.push_str("\\usepackage[margin=20mm]{geometry}\n");
    out.push_str("\\usepackage{amsmath}\n");
    out.push_str("\\usepackage{amssymb}\n");
    out.push_str("\\usepackage{booktabs}\n");
    out.push_str("\\usepackage{longtable}\n");
    out.push_str("\\usepackage{siunitx}\n");
    out.push_str("\\usepackage{array}\n");
    out.push_str("\\usepackage{hyperref}\n");
    out.push_str(&format!(
        "\\sisetup{{output-decimal-marker={{{decimal_marker}}}}}\n"
    ));
    out.push_str(&format!(
        "\\title{{{}}}\n",
        escape_latex(&book.title)
    ));
    out.push_str(&format!(
        "\\author{{{}}}\n",
        escape_latex(&book.author_org)
    ));
    out.push_str(&format!(
        "\\date{{Rev {} \\quad {}}}\n\n",
        escape_latex(&book.revision),
        escape_latex(&book.standard_profile)
    ));
    out.push_str("\\begin{document}\n");
    out.push_str("\\maketitle\n\n");

    out.push_str("\\begin{center}\n");
    out.push_str("\\begin{tabular}{@{}llll@{}}\n");
    out.push_str("\\toprule\n");
    out.push_str(&format!(
        "\\textbf{{Document ID}} & {} & \\textbf{{Revision}} & {} \\\\\n",
        escape_latex(&book.document_id),
        escape_latex(&book.revision)
    ));
    out.push_str(&format!(
        "\\textbf{{Standard}} & {} & \\textbf{{Organization}} & {} \\\\\n",
        escape_latex(&book.standard_profile),
        escape_latex(&book.author_org)
    ));
    out.push_str(&format!(
        "\\textbf{{Notation}} & {} & \\textbf{{Status}} & \\textbf{{{} ({}/{})}} \\\\\n",
        decimal_label, overall, passed, total
    ));
    out.push_str("\\bottomrule\n");
    out.push_str("\\end{tabular}\n");
    out.push_str("\\end{center}\n\n");

    out.push_str("\\section{Verification Matrix}\n\n");
    let mut all_checks: Vec<&CalcCheck> = Vec::new();
    for chapter in &book.chapters {
        for check in &chapter.checks {
            all_checks.push(check);
        }
    }
    if all_checks.is_empty() {
        out.push_str("\\emph{No verification checks supplied.}\n\n");
    } else {
        push_latex_checks_table(&mut out, &all_checks, book.decimal_comma);
        out.push_str(&format!(
            "Summary: \\textbf{{{passed}/{total}}} checks passed (overall: \\textbf{{{overall}}}).\n\n"
        ));
    }

    for chapter in &book.chapters {
        out.push_str(&format!("\\section{{{}}}\n\n", escape_latex(&chapter.heading)));
        if !chapter.summary.trim().is_empty() {
            out.push_str(&format!("{}\n\n", escape_latex(&chapter.summary)));
        }
        if !chapter.equations.is_empty() {
            out.push_str("\\subsection{Equations}\n\n");
            for eq in &chapter.equations {
                push_latex_equation(&mut out, eq, book.decimal_comma);
            }
        }
        if !chapter.tables.is_empty() {
            out.push_str("\\subsection{Tables}\n\n");
            for table in &chapter.tables {
                push_latex_table(&mut out, table);
            }
        }
        if !chapter.checks.is_empty() {
            out.push_str("\\subsection{Verification Checks}\n\n");
            let chapter_checks: Vec<&CalcCheck> = chapter.checks.iter().collect();
            push_latex_checks_table(&mut out, &chapter_checks, book.decimal_comma);
        }
    }

    out.push_str("\\section{Bill of Materials}\n\n");
    if book.bom_rows.is_empty() {
        out.push_str("\\emph{No BOM entries supplied.}\n\n");
    } else {
        out.push_str("\\begin{longtable}{@{}rlp{4.5cm}rlr@{}}\n");
        out.push_str("\\toprule\n");
        out.push_str("\\textbf{Item} & \\textbf{Code} & \\textbf{Name} & \\textbf{Qty} & \\textbf{Material} & \\textbf{Mass (kg)} \\\\\n");
        out.push_str("\\midrule\n\\endhead\n");
        out.push_str("\\bottomrule\n\\endfoot\n");
        for row in &book.bom_rows {
            let mass = format_decimal(row.mass_kg, 3, book.decimal_comma);
            out.push_str(&format!(
                "{} & {} & {} & {} & {} & {} \\\\\n",
                row.item_no,
                escape_latex(&row.code),
                escape_latex(&row.name),
                row.qty,
                escape_latex(&row.material),
                escape_latex(&mass)
            ));
        }
        let total_mass = format_decimal(book.total_bom_mass_kg(), 3, book.decimal_comma);
        out.push_str("\\midrule\n");
        out.push_str(&format!(
            "\\multicolumn{{5}}{{l}}{{\\textbf{{Total Mass (kg)}}}} & \\textbf{{{}}} \\\\\n",
            escape_latex(&total_mass)
        ));
        out.push_str("\\end{longtable}\n\n");
    }

    out.push_str("\\section{Scope Disclosures (\\texttt{not\\_checked})}\n\n");
    if book.scope_disclosures.is_empty() {
        out.push_str("\\emph{No scope disclosures recorded.}\n\n");
    } else {
        out.push_str("\\begin{itemize}\n");
        for item in &book.scope_disclosures {
            out.push_str(&format!("  \\item {}\n", escape_latex(item)));
        }
        out.push_str("\\end{itemize}\n\n");
    }

    out.push_str("\\end{document}\n");
    Ok(out)
}
