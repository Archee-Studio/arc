use super::{AuditRule, INVARIANT_COUNT, audit_paper, audit_rendered, audit_text};
use crate::layout::ReportLayout;
use crate::piece::{Math, Paper, Piece, Role, Run, Table, Title};

fn valid_paper() -> Paper {
    Paper {
        layout: ReportLayout::Technical,
        title: Title {
            name: "Gearbox Housing".to_owned(),
            about: "Stress and clearance report".to_owned(),
            ..Title::default()
        },
        language: "en".to_owned(),
        words: Vec::new(),
        values: vec![("housing.wall".to_owned(), "8.0 mm".to_owned())],
        pieces: vec![
            Piece::Section("1".to_owned(), "Inputs".to_owned()),
            Piece::Text(vec![
                Run::Text("Nominal wall is ".to_owned()),
                Run::Value("housing.wall".to_owned(), "8.0 mm".to_owned()),
                Run::Cite(1),
            ]),
            Piece::Table(Table {
                role: Role::Inputs,
                number: "1".to_owned(),
                title: "Key dimensions".to_owned(),
                wide: vec![1, 1],
                heads: vec![Run::text("Item"), Run::text("Value")],
                rows: vec![vec![Run::text("Wall"), Run::text("8.0 mm")]],
            }),
            Piece::Sources(vec!["ISO 2768-mK".to_owned()]),
        ],
    }
}

#[test]
fn valid_report_passes_all_ten_invariants() {
    let paper = valid_paper();
    let report = audit_paper(&paper);
    assert!(report.pass, "{:?}", report.findings);
    assert_eq!(report.checks_run, INVARIANT_COUNT);
    assert_eq!(INVARIANT_COUNT, 10);

    let rendered =
        "#set text(fill: black)\n#rect(stroke: 0.5pt + luma(40))\nNominal wall 8.0 mm.\n";
    let rendered_report = audit_rendered(&paper, rendered);
    assert!(rendered_report.pass, "{:?}", rendered_report.findings);
}

#[test]
fn detects_placeholders_markup_errors_language_drift_and_color() {
    let mut paper = valid_paper();
    paper.pieces.push(Piece::Text(vec![
        Run::Text("TODO finish check, TBD margin, value NaN ???".to_owned()),
        Run::Text("typst error: Undefined control sequence".to_owned()),
        Run::Text("Đường kính ngoài".to_owned()),
    ]));
    let report = audit_paper(&paper);
    assert!(!report.pass);
    let rules: Vec<AuditRule> = report.findings.iter().map(|f| f.rule).collect();
    assert!(rules.contains(&AuditRule::Placeholders));
    assert!(rules.contains(&AuditRule::MarkupErrors));
    assert!(rules.contains(&AuditRule::LanguageDrift));

    let colored = "#text(fill: #ff0000)[Alert] #rect(stroke: rgb(10, 20, 30)) \\textcolor{blue}{x}";
    let color_report = audit_text(colored, "en");
    assert!(!color_report.pass);
    assert!(
        color_report
            .findings
            .iter()
            .filter(|f| f.rule == AuditRule::MonochromeCompliance)
            .count()
            >= 3
    );

    let vi_drift = audit_text("Design report cho hợp giảm tốc", "vi");
    assert!(
        vi_drift
            .findings
            .iter()
            .any(|f| f.rule == AuditRule::LanguageDrift)
    );
}

#[test]
fn detects_fv46_numeric_drift_table_mismatch_duplicates_math_and_citations() {
    let mut paper = valid_paper();
    paper.pieces.push(Piece::Text(vec![
        Run::Value("housing.wall".to_owned(), "9.5 mm".to_owned()),
        Run::Cite(99),
        Run::Math(Math::Over(
            Box::new(Math::Text("F".to_owned())),
            Box::new(Math::Row(Vec::new())),
        )),
        Run::Math(Math::Call(String::new(), Vec::new())),
    ]));
    paper.pieces.push(Piece::Table(Table {
        role: Role::Plain,
        number: "1".to_owned(),
        title: "Duplicate".to_owned(),
        wide: vec![1],
        heads: vec![Run::text("A"), Run::text("B")],
        rows: vec![vec![Run::text("only-one")]],
    }));

    let report = audit_paper(&paper);
    assert!(!report.pass);
    let rules: Vec<AuditRule> = report.findings.iter().map(|f| f.rule).collect();
    assert!(rules.contains(&AuditRule::NumericConsistency));
    assert!(rules.contains(&AuditRule::CitationIntegrity));
    assert!(rules.contains(&AuditRule::MathStructure));
    assert!(rules.contains(&AuditRule::TableUniformity));
    assert!(rules.contains(&AuditRule::OrphanedOrDuplicateItems));
}

#[test]
fn detects_empty_sections_and_allows_monochrome_hex_and_nanometer_words() {
    let empty = Paper {
        layout: ReportLayout::Technical,
        title: Title::default(),
        language: "en".to_owned(),
        words: Vec::new(),
        values: Vec::new(),
        pieces: Vec::new(),
    };
    let report = audit_paper(&empty);
    assert!(!report.pass);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.rule == AuditRule::RequiredSections)
    );

    let clean = audit_text(
        "Surface roughness 250 nanometers #333333 rgb(128, 128, 128)",
        "en",
    );
    assert!(clean.pass, "{:?}", clean.findings);
}

#[test]
fn respects_vietnamese_word_boundaries_and_checks_all_rgb_calls() {
    let vi = audit_text("Ghi chú tôdo và đtbd và NaNà hợp lệ", "vi");
    assert!(
        !vi.findings
            .iter()
            .any(|f| f.rule == AuditRule::Placeholders),
        "{:?}",
        vi.findings
    );
    let multi_rgb = audit_text("ok rgb(0, 0, 0) bad rgb(255, 0, 0)", "en");
    assert!(
        multi_rgb
            .findings
            .iter()
            .any(|f| f.rule == AuditRule::MonochromeCompliance),
        "{:?}",
        multi_rgb.findings
    );
}
