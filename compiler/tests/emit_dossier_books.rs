use arc_compiler::emit::dossier_latex::emit_latex_dossier;
use arc_compiler::emit::dossier_model::{
    BeamStationRow, CalcChapter, CalcCheck, CalcEquation, CalcTable, CalculationBook,
    DossierBomRow, DossierLedger, SafetyMarginRow, ShopOpRow, escape_latex, escape_typst,
    escape_typst_string, format_decimal, format_decimal_str, sanitize_latex_math,
    sanitize_typst_math,
};
use arc_compiler::emit::dossier_typst::{emit_typst_dossier, emit_typst_dossier_with_ledger};
use arc_compiler::emit::error::EmitError;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(cond: bool, msg: &str) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn sample_book(decimal_comma: bool) -> CalculationBook {
    CalculationBook {
        title: "Compact Hydraulic Actuator Dossier".to_owned(),
        document_id: "DOC-ACT-2026-01".to_owned(),
        revision: "B".to_owned(),
        standard_profile: "ISO".to_owned(),
        author_org: "Archee Engineering".to_owned(),
        decimal_comma,
        chapters: vec![
            CalcChapter {
                heading: "Actuator Force and Pressure".to_owned(),
                summary: "Sizing of the primary cylinder bore and rod seal envelope.".to_owned(),
                equations: vec![CalcEquation {
                    name: "Peak Thrust".to_owned(),
                    latex_expr: "F = p \\cdot \\frac{\\pi d^2}{4}".to_owned(),
                    typst_expr: "F = p (pi d^2) / 4".to_owned(),
                    value_display: "19634.95".to_owned(),
                    unit: "N".to_owned(),
                    norm_ref: Some("ISO 6336-3:2019#5".to_owned()),
                }],
                tables: vec![CalcTable {
                    caption: "Operating Envelope".to_owned(),
                    headers: vec![
                        "Parameter".to_owned(),
                        "Value".to_owned(),
                        "Unit".to_owned(),
                    ],
                    rows: vec![
                        vec!["Bore".to_owned(), "50".to_owned(), "mm".to_owned()],
                        vec!["Pressure".to_owned(), "10".to_owned(), "MPa".to_owned()],
                    ],
                }],
                checks: vec![CalcCheck {
                    id: "CHK-01".to_owned(),
                    description: "Cylinder wall hoop stress".to_owned(),
                    actual_display: "112.5".to_owned(),
                    limit_display: "250.0".to_owned(),
                    margin_pct: 55.0,
                    pass: true,
                    norm_ref: Some("ISO 6336-3:2019#5".to_owned()),
                }],
            },
            CalcChapter {
                heading: "Thermal Dissipation".to_owned(),
                summary: "Continuous duty heat rejection across the housing fins.".to_owned(),
                equations: vec![CalcEquation {
                    name: "Convective Heat Loss".to_owned(),
                    latex_expr: "Q = h A (T_s - T_a)".to_owned(),
                    typst_expr: "Q = h A (T_s - T_a)".to_owned(),
                    value_display: "184.25".to_owned(),
                    unit: "W".to_owned(),
                    norm_ref: Some("ASME BPVC VIII-1".to_owned()),
                }],
                tables: vec![CalcTable {
                    caption: "Thermal Nodes".to_owned(),
                    headers: vec!["Node".to_owned(), "Temp".to_owned()],
                    rows: vec![vec!["Housing".to_owned()]],
                }],
                checks: vec![CalcCheck {
                    id: "CHK-02".to_owned(),
                    description: "Seal continuous temperature limit".to_owned(),
                    actual_display: "92.4".to_owned(),
                    limit_display: "85.0".to_owned(),
                    margin_pct: -8.71,
                    pass: false,
                    norm_ref: None,
                }],
            },
        ],
        scope_disclosures: vec![
            "Transient pressure hammer during emergency dump is not_checked.".to_owned(),
            "Fatigue life beyond 10^6 cycles requires physical endurance test.".to_owned(),
        ],
        bom_rows: vec![
            DossierBomRow {
                item_no: 1,
                code: "ACT-001".to_owned(),
                name: "Cylinder Barrel".to_owned(),
                qty: 1,
                material: "4140 Steel".to_owned(),
                mass_kg: 4.25,
            },
            DossierBomRow {
                item_no: 2,
                code: "ACT-002".to_owned(),
                name: "Mounting Clevis".to_owned(),
                qty: 2,
                material: "6061-T6".to_owned(),
                mass_kg: 0.375,
            },
        ],
    }
}

#[test]
fn escapes_special_characters_in_typst_and_latex() -> TestResult {
    let hostile = "A#fn() $x$ 50% a_b c&d {e} \\input{p} *bold*";
    let t = escape_typst(hostile);
    check(t.contains("\\#"), "typst must escape #")?;
    check(t.contains("\\$"), "typst must escape $")?;
    check(t.contains("\\%"), "typst must escape %")?;
    check(t.contains("\\_"), "typst must escape _")?;
    check(t.contains("\\&"), "typst must escape &")?;
    check(t.contains("\\{"), "typst must escape {")?;
    check(t.contains("\\}"), "typst must escape }")?;
    check(t.contains("\\\\"), "typst must escape \\")?;
    check(t.contains("\\*"), "typst must escape *")?;

    let ts = escape_typst_string("Title \"quoted\" \\path\nnext");
    check(ts == "Title \\\"quoted\\\" \\\\path next", "typst string escape mismatch")?;

    let l = escape_latex(hostile);
    check(l.contains("\\#"), "latex must escape #")?;
    check(l.contains("\\$"), "latex must escape $")?;
    check(l.contains("\\%"), "latex must escape %")?;
    check(l.contains("\\_"), "latex must escape _")?;
    check(l.contains("\\&"), "latex must escape &")?;
    check(l.contains("\\{"), "latex must escape {")?;
    check(l.contains("\\}"), "latex must escape }")?;
    check(l.contains("\\textbackslash{}"), "latex must escape \\")?;
    check(l.contains("\\textasteriskcentered{}"), "latex must escape *")?;

    let mut book = sample_book(false);
    book.title = hostile.to_owned();
    book.author_org = "Lab #1 & Co.".to_owned();
    book.scope_disclosures = vec![hostile.to_owned()];

    let typ = emit_typst_dossier(&book)?;
    let (_, typ_body) = typ
        .split_once("#set page(")
        .ok_or("typst output missing page setup")?;
    check(
        !typ_body.contains("A#fn()"),
        "raw typst injection must not appear in markup body",
    )?;
    check(
        !typ_body.contains("\\input{p}"),
        "raw backslash command must not appear in typst body",
    )?;
    check(
        typ.contains("#set document(title: \"A#fn() $x$ 50% a_b c&d {e} \\\\input{p} *bold*\""),
        "typst document metadata must escape backslash inside string literal",
    )?;
    check(typ_body.contains("A\\#fn()"), "escaped typst hash missing")?;

    let tex = emit_latex_dossier(&book)?;
    check(!tex.contains("\\input{p}"), "raw latex command injection must not appear")?;
    check(tex.contains("\\textbackslash{}input\\{p\\}"), "escaped latex command missing")?;
    check(tex.contains("\\textasteriskcentered{}"), "escaped latex asterisk missing")?;
    Ok(())
}

#[test]
fn emits_deterministic_typst_and_latex_books_with_decimal_comma() -> TestResult {
    let book = sample_book(true);

    let typ_a = emit_typst_dossier(&book)?;
    let typ_b = emit_typst_dossier(&book)?;
    check(typ_a == typ_b, "typst output must be deterministic")?;

    let tex_a = emit_latex_dossier(&book)?;
    let tex_b = emit_latex_dossier(&book)?;
    check(tex_a == tex_b, "latex output must be deterministic")?;

    check(typ_a.contains("#set page(\n  paper: \"a4\""), "typst A4 setup missing")?;
    check(typ_a.contains("= Verification Matrix"), "typst matrix missing")?;
    check(typ_a.contains("per \\\"ISO 6336-3:2019\\#5\\\""), "typst norm citation missing")?;
    check(typ_a.contains("19634,95"), "typst decimal comma equation value missing")?;
    check(typ_a.contains("55,00"), "typst decimal comma margin missing")?;
    check(typ_a.contains("-8,71"), "typst negative decimal comma margin missing")?;
    check(typ_a.contains("*FAIL (1/2)*"), "typst overall fail status missing")?;
    check(typ_a.contains("= Bill of Materials"), "typst BOM missing")?;
    check(typ_a.contains("5,000"), "typst total BOM mass missing")?;
    check(typ_a.contains("not\\_checked"), "typst not_checked disclosure missing")?;
    check(typ_a.contains("10^6 cycles"), "typst disclosure item missing")?;

    check(tex_a.contains("\\documentclass[11pt,a4paper]{article}"), "latex class missing")?;
    check(tex_a.contains("\\usepackage{amsmath}"), "latex amsmath missing")?;
    check(tex_a.contains("\\usepackage{booktabs}"), "latex booktabs missing")?;
    check(tex_a.contains("\\usepackage{siunitx}"), "latex siunitx missing")?;
    check(tex_a.contains("\\usepackage{longtable}"), "latex longtable missing")?;
    check(tex_a.contains("\\sisetup{output-decimal-marker={,}}"), "latex decimal comma setup missing")?;
    check(tex_a.contains("\\text{per \"ISO 6336-3:2019\\#5\"}"), "latex norm citation missing")?;
    check(tex_a.contains("19634,95"), "latex decimal comma equation value missing")?;
    check(tex_a.contains("55,00"), "latex decimal comma margin missing")?;
    check(tex_a.contains("-8,71"), "latex negative decimal comma margin missing")?;
    check(tex_a.contains("\\textbf{FAIL (1/2)}"), "latex overall fail status missing")?;
    check(tex_a.contains("\\section{Bill of Materials}"), "latex BOM missing")?;
    check(tex_a.contains("5,000"), "latex total BOM mass missing")?;
    check(tex_a.contains("not\\_checked"), "latex not_checked disclosure missing")?;
    check(tex_a.contains("10\\textasciicircum{}6 cycles"), "latex caret escape missing")?;
    check(tex_a.contains("\\end{document}"), "latex end document missing")?;

    check(format_decimal(12.5, 2, true) == "12,50", "format_decimal comma mismatch")?;
    check(format_decimal(-0.0, 2, false) == "0.00", "format_decimal neg zero mismatch")?;
    check(
        format_decimal_str("Rev. 1.25 MPa", true) == "Rev. 1,25 MPa",
        "format_decimal_str must only switch numeric dots",
    )?;
    Ok(())
}

#[test]
fn rejects_empty_title_and_non_finite_values() -> TestResult {
    let mut blank = sample_book(false);
    blank.title = "   \t  ".to_owned();
    check(
        emit_typst_dossier(&blank) == Err(EmitError::EmptyDossierTitle),
        "typst must reject blank title",
    )?;
    check(
        emit_latex_dossier(&blank) == Err(EmitError::EmptyDossierTitle),
        "latex must reject blank title",
    )?;

    let mut nan_check = sample_book(false);
    if let Some(ch) = nan_check.chapters.first_mut()
        && let Some(c) = ch.checks.first_mut()
    {
        c.margin_pct = f64::NAN;
    }
    check(
        matches!(
            emit_typst_dossier(&nan_check),
            Err(EmitError::NonFiniteDossierValue(_))
        ),
        "typst must reject non-finite margin",
    )?;
    check(
        matches!(
            emit_latex_dossier(&nan_check),
            Err(EmitError::NonFiniteDossierValue(_))
        ),
        "latex must reject non-finite margin",
    )?;
    Ok(())
}

#[test]
fn handles_inline_math_comments_tabs_lists_and_rounded_negative_zero() -> TestResult {
    let book = sample_book(true);
    let typ = emit_typst_dossier(&book)?;
    check(
        typ.contains("$F = p (pi d^2) / 4$ #h(0.6em) = #h(0.4em) "),
        "typst equation must use inline math delimiters",
    )?;
    check(
        format_decimal(-0.001, 2, false) == "0.00",
        "rounded negative zero must drop minus sign",
    )?;
    check(
        format_decimal(-0.0001, 3, true) == "0,000",
        "rounded negative zero with decimal comma must drop minus sign",
    )?;
    check(
        escape_typst("wall\tthickness") == "wall thickness",
        "escape_typst must preserve tab as space",
    )?;
    check(
        escape_typst_string("a\tb") == "a b",
        "escape_typst_string must preserve tab as space",
    )?;
    check(
        escape_latex("wall\tthickness") == "wall thickness",
        "escape_latex must preserve tab as space",
    )?;
    check(
        sanitize_typst_math("pi\tr") == "pi r",
        "sanitize_typst_math must preserve tab as space",
    )?;
    check(
        sanitize_latex_math("\\alpha\tx") == "\\alpha x",
        "sanitize_latex_math must preserve tab as space",
    )?;
    check(
        escape_typst("- 5 mm") == "\\- 5 mm" && escape_typst("+ 1 mm") == "\\+ 1 mm",
        "escape_typst must escape leading list markers",
    )?;
    check(
        escape_typst("-8,71") == "-8,71",
        "escape_typst must keep negative numbers intact",
    )?;
    check(
        sanitize_typst_math("a \\$ b") == "a \\$ b",
        "sanitize_typst_math must not double backslash before dollar",
    )?;
    check(
        !sanitize_typst_math("F // thrust\n+ 1").contains("//"),
        "sanitize_typst_math must strip line comments before flattening newlines",
    )?;
    check(
        sanitize_typst_math("a \\// b") == "a \\// b",
        "sanitize_typst_math must preserve escaped slashes",
    )?;
    let tex_math = sanitize_latex_math("x % note\n+ y");
    check(
        !tex_math.contains('%') && tex_math.contains("+ y"),
        "sanitize_latex_math must strip comment without swallowing tail",
    )?;
    check(
        sanitize_latex_math("x \\% y") == "x \\% y",
        "sanitize_latex_math must preserve escaped percent",
    )?;
    Ok(())
}

#[test]
fn emits_split_gearbox_ledger_sections_in_typst() -> TestResult {
    let mut book = sample_book(false);
    book.title = "Split Gearbox Single-Stage Reducer Dossier".to_owned();
    book.document_id = "DOC-SG-2026-01".to_owned();

    let empty = DossierLedger::default();
    check(empty.is_empty(), "default ledger must be empty")?;
    let base_typ = emit_typst_dossier(&book)?;
    let empty_typ = emit_typst_dossier_with_ledger(&book, &empty)?;
    check(base_typ == empty_typ, "empty ledger must emit zero extra output")?;
    check(!base_typ.contains("= Safety-Margin Ledger"), "empty ledger omits safety table")?;
    check(!base_typ.contains("= Beam1D Shaft Summary"), "empty ledger omits beam table")?;
    check(!base_typ.contains("= Shop Traveler"), "empty ledger omits shop traveler")?;

    let ledger = DossierLedger {
        safety_margins: vec![
            SafetyMarginRow {
                mode: "Pinion tooth bending".to_owned(),
                demand: 184.2,
                capacity: 420.0,
                sf: 2.28,
                required_sf: 1.5,
                status: "PASS".to_owned(),
                norm: "ISO 6336-3:2019#5".to_owned(),
            },
            SafetyMarginRow {
                mode: "Case split bolt M14x120".to_owned(),
                demand: 48.5,
                capacity: 82.9,
                sf: 1.71,
                required_sf: 1.25,
                status: "PASS".to_owned(),
                norm: "ISO 4014:2022#4".to_owned(),
            },
        ],
        beam_stations: vec![
            BeamStationRow {
                label: "Input brg A".to_owned(),
                x_mm: 0.0,
                mx_nm: 0.0,
                my_nm: 0.0,
                torque_nm: 142.5,
                m_td_nm: 142.5,
                d_min_mm: 24.8,
            },
            BeamStationRow {
                label: "Pinion mesh".to_owned(),
                x_mm: 85.0,
                mx_nm: 118.4,
                my_nm: 43.1,
                torque_nm: 142.5,
                m_td_nm: 190.02,
                d_min_mm: 32.45,
            },
        ],
        shop_ops: vec![
            ShopOpRow {
                op_code: "OP-10".to_owned(),
                stage: "Foundry".to_owned(),
                workcenter: "Sand Cast EN-GJL-250".to_owned(),
                spec: "Stress-relieve 550 C / 4 h".to_owned(),
                hold_point: "HP-1 NDT".to_owned(),
            },
            ShopOpRow {
                op_code: "OP-20".to_owned(),
                stage: "CNC".to_owned(),
                workcenter: "HMC-4Axis".to_owned(),
                spec: "Split face Ra 1.6, bore H7".to_owned(),
                hold_point: "CMM".to_owned(),
            },
            ShopOpRow {
                op_code: "OP-30".to_owned(),
                stage: "Assembly".to_owned(),
                workcenter: "Bench-02".to_owned(),
                spec: "M14x120 8.8 torque 110 Nm, shim axial play".to_owned(),
                hold_point: "Torque log".to_owned(),
            },
            ShopOpRow {
                op_code: "OP-40".to_owned(),
                stage: "ATP".to_owned(),
                workcenter: "TestStand-01".to_owned(),
                spec: "4 h run-in, oil temp <= 75 C, zero leak".to_owned(),
                hold_point: "Release".to_owned(),
            },
        ],
    };

    let typ = emit_typst_dossier_with_ledger(&book, &ledger)?;
    check(typ.contains("= Safety-Margin Ledger"), "missing safety ledger heading")?;
    check(typ.contains("Pinion tooth bending"), "missing pinion bending row")?;
    check(typ.contains("ISO 4014:2022\\#4"), "missing escaped ISO 4014 norm")?;
    check(typ.contains("= Beam1D Shaft Summary"), "missing beam summary heading")?;
    check(typ.contains("Pinion mesh"), "missing pinion mesh station")?;
    check(typ.contains("190.02"), "missing Mtd value")?;
    check(typ.contains("= Shop Traveler"), "missing shop traveler heading")?;
    check(typ.contains("OP-10") && typ.contains("HP-1 NDT"), "missing foundry op")?;
    check(typ.contains("OP-40") && typ.contains("Release"), "missing ATP op")?;

    let mut bad = ledger;
    if let Some(first) = bad.beam_stations.first_mut() {
        first.m_td_nm = f64::NAN;
    }
    check(
        matches!(
            emit_typst_dossier_with_ledger(&book, &bad),
            Err(EmitError::NonFiniteDossierValue(_))
        ),
        "non-finite beam station must be rejected",
    )?;
    Ok(())
}
