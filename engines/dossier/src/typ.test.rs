use super::{LOOK, Math, Role, Table, iso_date, math, said, write};
use crate::layout::ReportLayout;
use crate::piece::{Paper, Title};

#[test]
fn signs_set_tight_and_tables_keep_their_ends() {
    let sign = Math::Sign("sigma".to_owned(), vec!["H".to_owned(), "2".to_owned()]);
    assert_eq!(math(&sign), "sigma_(H,upright(\"2\"))");
    let power = Math::Power(
        Box::new(Math::Sign("k".to_owned(), Vec::new())),
        Box::new(Math::row(vec![
            Math::Mark('\u{2212}'),
            Math::Amount("0,2".to_owned(), String::new()),
        ])),
    );
    assert_eq!(math(&power), "k^(\u{2212}\"0,2\")");
    let call = Math::Call(
        "min".to_owned(),
        vec![
            Math::Over(
                Box::new(Math::Sign("a".to_owned(), Vec::new())),
                Box::new(Math::Sign("b".to_owned(), Vec::new())),
            ),
            Math::Amount("1".to_owned(), String::new()),
        ],
    );
    assert_eq!(
        math(&call),
        "upright(\"min\") lr((inline(frac(a, b))\\; \"1\"))"
    );
    let rows = vec![vec![Vec::new()]; 7];
    let table = Table {
        role: Role::Plain,
        number: String::new(),
        title: String::new(),
        wide: vec![1],
        heads: Vec::new(),
        rows,
    };
    let held: Vec<bool> = (0..7).map(|at| table.held(at)).collect();
    assert_eq!(held, [true, false, false, false, true, true, false]);
}

#[test]
fn templates_enforce_monochrome_booktabs_and_non_floating_figures() {
    assert!(LOOK.contains("placement: none"));
    assert!(!LOOK.contains("placement: auto"));
    let gap_line = LOOK.lines().find(|l| l.starts_with("#let gap(")).unwrap();
    assert!(!gap_line.contains("red"), "{gap_line}");
    assert!(gap_line.contains("luma(110)"), "{gap_line}");
    assert!(LOOK.contains("let fill-color = if pass { none } else { red-bg }"));
    assert!(LOOK.contains("set page(numbering: \"i\")"));
    assert!(LOOK.contains("leading: 0.65em"));
    assert!(LOOK.contains("(top: top, bottom: bottom, left: none, right: none)"));
    assert!(LOOK.contains("if cols >= 5 { { set text(8.5pt, hyphenate: false); body } }"));
    assert!(LOOK.contains("if data.organisation != \"\""));
    let tex = include_str!("look.tex");
    assert!(tex.contains("colback=white,colframe=black!45"));
    assert!(!tex.contains("colframe=alarmred,coltext=alarmred"));
    assert!(tex.contains("\\newcommand{\\dossierpart}[1]{\\section*{#1}"));
    let styles = include_str!("docx/styles.xml");
    assert!(!styles.contains("fill=\"F8F8F8\""));
    assert!(styles.contains("w:styleId=\"Gap\""));
    assert!(!styles.contains("6E6E6E\"><w:bottom"));
    assert!(styles.contains("<w:insideV w:val=\"none\"/>"));
}

#[test]
fn said_escapes_control_chars_and_preserves_utf8_symbols() {
    assert_eq!(
        said("a\\b\"c\nd\re\tf\0\x7f ⌀±°"),
        "\"a\\\\b\\\"c\\nd\\re\\tf\\u{0}\\u{7f} ⌀±°\""
    );
}

#[test]
fn math_inline_frac_flag_does_not_corrupt_literal_text() {
    let power = Math::Power(
        Box::new(Math::Sign("x".to_owned(), Vec::new())),
        Box::new(Math::Text("display(frac".to_owned())),
    );
    assert_eq!(math(&power), "x^(upright(\"display(frac\"))");
}

#[test]
fn write_emits_document_metadata_and_is_deterministic() {
    assert_eq!(iso_date("2024-02-29"), Some((2024, 2, 29)));
    assert_eq!(iso_date("2026-02-29"), None);
    assert_eq!(iso_date("25 Dec 2026"), None);
    let paper = Paper {
        layout: ReportLayout::Technical,
        title: Title {
            name: "Bracket Calc".to_owned(),
            about: "Static bending check".to_owned(),
            project: "P-100".to_owned(),
            number: "CAL-01".to_owned(),
            revision: "R2".to_owned(),
            date: "2026-12-25".to_owned(),
            organisation: "Archee Studio".to_owned(),
            department: String::new(),
            people: vec![
                ("Designer".to_owned(), "Alice".to_owned()),
                ("Checker".to_owned(), "Alice".to_owned()),
                ("Approver".to_owned(), "Bob".to_owned()),
            ],
        },
        language: "en".to_owned(),
        words: vec![("table", "Table".to_owned())],
        values: vec![("L".to_owned(), "250 mm".to_owned())],
        pieces: Vec::new(),
    };
    let first = write(&paper, None);
    let second = write(&paper, None);
    assert_eq!(first, second);
    let expected_meta = "#set document(author: (\"Alice\", \"Bob\"), description: \"Static bending check\", keywords: (\"P-100\", \"CAL-01\", \"R2\"), date: datetime(year: 2026, month: 12, day: 25))\n";
    assert!(first.contains(expected_meta));
    assert!(first.contains("#show: dossier\n"));
}

#[test]
fn escapes_typst_math_marks_and_string_controls() {
    for ch in ['#', '$', '*', '_', '\\', '"', '<', '>'] {
        assert_eq!(math(&Math::Mark(ch)), format!("\\{ch}"));
    }
    assert_eq!(said("a\rb\tc\n\"d\\"), "\"a\\rb\\tc\\n\\\"d\\\\\"");
    let cases = [
        "",
        "plain ascii text 123",
        "Đường kính trục Ø25 mm H7/g6",
        "\\\"\r\t\n",
        "head\\middle\"tail\nnext\tline\r",
        "no escapes here at all!",
    ];
    for case in cases {
        let expected = format!(
            "\"{}\"",
            case.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\r', "\\r")
                .replace('\t', "\\t")
                .replace('\n', "\\n")
        );
        assert_eq!(said(case), expected, "{case:?}");
    }
}
