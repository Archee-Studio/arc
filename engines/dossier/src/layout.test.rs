use std::io::Read as _;
use std::process::Command;
use std::str::FromStr;

use arc_design::{Design, Library};

use super::{ReportLayout, ReportMeta};
use crate::piece::Piece;
use crate::{Format, Inputs, Open, Sheets, dossier, paper};

fn build(main: &str) -> Design {
    let library = Library::load("rig.arcl", &|path| {
        (path == "rig.arcl").then(|| main.to_owned())
    })
    .unwrap();
    arc_design::design(&library, Some("rig")).unwrap().0
}

fn inputs_with<'a>(design: &'a Design, sheets: &'a Sheets, open: &'a [Open]) -> Inputs<'a> {
    Inputs {
        file: "rig.arcl",
        design,
        bodies: &[],
        sheets,
        studies: &[],
        open,
        faults: &[],
        views: &[],
    }
}

fn rig_source(layout: Option<&str>) -> String {
    let layout_line = layout
        .map(|value| format!("    layout = \"{value}\",\n"))
        .unwrap_or_default();
    format!(
        r#"arc 0.1.0

part stage {{
  about = "primary load stage"
  in load = 120 N given "ISO 6336, Table 1"
  in cap = 200 N
  area = 100 mm^2
  stress = load / area
  check load <= cap, "stage load holds"
  check stress <= 5 MPa, "stage stress holds"
}}

part frame {{
  about = "support frame"
  in span = 240 mm
  in wall = 12 mm assumed "preliminary wall thickness"
  ratio = span / wall
  check wall >= 6 mm, "wall holds bending"
  check ratio <= 30, "slenderness holds"
}}

part rig {{
  about = "Drive assembly verification rig"
  material = "S235"
  mass = 14.5 kg
  cad = {{
    title = {{
      project = "RIG-2026",
      number = "CAD-001",
      organisation = "Fallback Org",
      drawn = "Fallback Author",
      checked = "Fallback Reviewer",
    }}
  }}
  dossier = {{
{layout_line}    organisation = "Archee Engineering",
    department = "Mechanical Systems",
    document_id = "ENG-104",
    revision = "Rev B",
    date = "2026-12-25",
    author = "A. Engineer",
    reviewer = "B. Lead",
  }}
  first = stage {{}}
  second = stage {{ load = 140 N, cap = 210 N }}
  third = frame {{}}
  fourth = frame {{ span = 180 mm, wall = 10 mm }}
  check mass <= 20 kg, "mass budget holds"
}}
"#
    )
}

fn read_docx_document_xml(bytes: &[u8]) -> String {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("valid docx zip");
    let mut file = archive
        .by_name("word/document.xml")
        .expect("document.xml present");
    let mut xml = String::new();
    file.read_to_string(&mut xml).expect("utf-8 xml");
    xml
}

#[test]
fn report_layout_parses_and_rejects_unknown_values() {
    assert_eq!(ReportLayout::default(), ReportLayout::Technical);
    assert_eq!(
        ReportLayout::from_str("technical"),
        Ok(ReportLayout::Technical)
    );
    assert_eq!(ReportLayout::from_str(" BRIEF "), Ok(ReportLayout::Brief));
    assert_eq!(
        ReportLayout::from_str("Compliance"),
        Ok(ReportLayout::Compliance)
    );
    let err = ReportLayout::from_str("poster").unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("poster"), "{msg}");
    assert!(msg.contains("technical, brief, compliance"), "{msg}");
    assert_eq!(ReportLayout::Technical.to_string(), "technical");
    assert_eq!(ReportLayout::Brief.to_string(), "brief");
    assert_eq!(ReportLayout::Compliance.to_string(), "compliance");
}

#[test]
fn report_meta_reads_dossier_with_cad_title_fallback() {
    let fallback_src = r#"arc 0.1.0
part rig {
  cad = {
    title = {
      organisation = "North Works",
      number = "NW-010",
      drawn = "K. Tran",
      checked = "M. Le",
    }
  }
  dossier = {
    revision = "Rev A",
    date = "2026-12-20",
  }
}
"#;
    let design = build(fallback_src);
    let meta = ReportMeta::from_root(&design.root).unwrap();
    assert_eq!(meta.layout, ReportLayout::Technical);
    assert_eq!(meta.organization.as_deref(), Some("North Works"));
    assert_eq!(meta.department, None);
    assert_eq!(meta.document_id.as_deref(), Some("NW-010"));
    assert_eq!(meta.author.as_deref(), Some("K. Tran"));
    assert_eq!(meta.reviewer.as_deref(), Some("M. Le"));
    assert_eq!(meta.revision.as_deref(), Some("Rev A"));
    assert_eq!(meta.date.as_deref(), Some("2026-12-20"));

    let override_design = build(&rig_source(Some("compliance")));
    let over = ReportMeta::from_root(&override_design.root).unwrap();
    assert_eq!(over.layout, ReportLayout::Compliance);
    assert_eq!(over.organization.as_deref(), Some("Archee Engineering"));
    assert_eq!(over.department.as_deref(), Some("Mechanical Systems"));
    assert_eq!(over.document_id.as_deref(), Some("ENG-104"));
    assert_eq!(over.author.as_deref(), Some("A. Engineer"));
    assert_eq!(over.reviewer.as_deref(), Some("B. Lead"));
}

#[test]
fn invalid_layout_returns_fault_for_all_backends() {
    let design = build(&rig_source(Some("poster")));
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let inputs = inputs_with(&design, &sheets, &[]);
    for fmt in [Format::Typ, Format::Tex, Format::Docx] {
        let fault = dossier(&inputs, fmt).unwrap_err();
        assert!(
            fault.message.contains("technical, brief, compliance"),
            "{fmt:?}: {}",
            fault.message
        );
    }
}

#[test]
fn technical_layout_emits_monograph_cover_toc_and_chapters_across_backends() {
    let design = build(&rig_source(Some("technical")));
    let sheets = Sheets {
        made: vec![("first".to_owned(), Some("C45".to_owned()))],
        bought: vec!["bolt".to_owned()],
    };
    let open = [Open {
        name: "Thermal".to_owned(),
        why: "steady-state duty omitted".to_owned(),
    }];
    let inputs = inputs_with(&design, &sheets, &open);
    let doc = paper(&inputs);
    assert_eq!(doc.layout, ReportLayout::Technical);
    assert!(doc.cover());
    assert!(doc.chapters());
    assert!(doc.pieces.iter().any(|p| matches!(p, Piece::Chapter(..))));
    assert!(doc.pieces.iter().any(|p| matches!(p, Piece::Step(_))));

    let typ = String::from_utf8(dossier(&inputs, Format::Typ).unwrap()).unwrap();
    assert!(typ.contains("layout: \"technical\""), "missing layout");
    assert!(typ.contains("cover: true"), "missing cover flag");
    assert!(typ.contains("Archee Engineering"));
    assert!(typ.contains("Mechanical Systems"));
    assert!(typ.contains("ENG-104"));
    assert!(typ.contains("Rev B"));
    assert!(typ.contains("A. Engineer"));
    assert!(typ.contains("B. Lead"));
    assert!(typ.contains("outline(title: data.words.contents"));

    let tex = String::from_utf8(dossier(&inputs, Format::Tex).unwrap()).unwrap();
    assert!(tex.contains("\\begin{titlepage}"));
    assert!(tex.contains("\\tableofcontents"));
    assert!(tex.contains("Mechanical Systems"));
    assert!(tex.contains("ENG-104"));

    let docx_bytes = dossier(&inputs, Format::Docx).unwrap();
    let xml = read_docx_document_xml(&docx_bytes);
    assert!(xml.contains("ARCHEE ENGINEERING"));
    assert!(xml.contains("Mechanical Systems"));
    assert!(xml.contains("TOC \\o"));
}

#[test]
fn brief_layout_is_compact_without_chapters_or_cover_across_backends() {
    let design = build(&rig_source(Some("brief")));
    let sheets = Sheets {
        made: Vec::new(),
        bought: vec!["bearing".to_owned()],
    };
    let open = [Open {
        name: "Fatigue".to_owned(),
        why: "spectrum pending".to_owned(),
    }];
    let inputs = inputs_with(&design, &sheets, &open);
    let doc = paper(&inputs);
    assert_eq!(doc.layout, ReportLayout::Brief);
    assert!(!doc.cover());
    assert!(!doc.chapters());
    assert!(!doc.pieces.iter().any(|p| matches!(p, Piece::Chapter(..))));
    assert!(!doc.pieces.iter().any(|p| matches!(p, Piece::Step(_))));

    let typ = String::from_utf8(dossier(&inputs, Format::Typ).unwrap()).unwrap();
    assert!(typ.contains("layout: \"brief\""));
    assert!(typ.contains("cover: false"));
    assert!(typ.contains("Executive engineering brief"));
    assert!(typ.contains("Key specifications"));
    assert!(typ.contains("Bill of materials"));
    assert!(typ.contains("Mass"));
    assert!(typ.contains("S235"));

    let tex = String::from_utf8(dossier(&inputs, Format::Tex).unwrap()).unwrap();
    assert!(!tex.contains("\\begin{titlepage}"));
    assert!(!tex.contains("\\tableofcontents"));
    assert!(tex.contains("Executive engineering brief"));
    assert!(tex.contains("Bill of materials"));

    let xml = read_docx_document_xml(&dossier(&inputs, Format::Docx).unwrap());
    assert!(xml.contains("EXECUTIVE ENGINEERING BRIEF"));
    assert!(xml.contains("Bill of materials"));
    assert!(!xml.contains("TOC \\o"));
}

#[test]
fn compliance_layout_emits_requirements_ledger_and_signoff_across_backends() {
    let design = build(&rig_source(Some("compliance")));
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let open = [Open {
        name: "Vibration".to_owned(),
        why: "modal check pending".to_owned(),
    }];
    let inputs = inputs_with(&design, &sheets, &open);
    let doc = paper(&inputs);
    assert_eq!(doc.layout, ReportLayout::Compliance);
    assert!(!doc.cover());
    assert!(!doc.chapters());

    let typ = String::from_utf8(dossier(&inputs, Format::Typ).unwrap()).unwrap();
    assert!(typ.contains("layout: \"compliance\""));
    assert!(typ.contains("Verification & audit pack"));
    assert!(typ.contains("Requirements matrix"));
    assert!(typ.contains("Verification ledger"));
    assert!(typ.contains("Provenance"));
    assert!(typ.contains("Review and approval"));
    assert!(typ.contains("Signature"));
    assert!(typ.contains("A. Engineer"));
    assert!(typ.contains("B. Lead"));

    let tex = String::from_utf8(dossier(&inputs, Format::Tex).unwrap()).unwrap();
    assert!(!tex.contains("\\begin{titlepage}"));
    assert!(tex.contains("Verification \\& audit pack"));
    assert!(tex.contains("Verification ledger"));
    assert!(tex.contains("Review and approval"));

    let xml = read_docx_document_xml(&dossier(&inputs, Format::Docx).unwrap());
    assert!(xml.contains("VERIFICATION &amp; AUDIT PACK"));
    assert!(xml.contains("Verification ledger"));
    assert!(xml.contains("Review and approval"));
}

#[test]
fn all_layouts_avoid_classroom_wording_and_compile_with_typst_when_present() {
    let banned = ["university", "professor", "thesis"];
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let open = [Open {
        name: "Scope".to_owned(),
        why: "thermal check deferred".to_owned(),
    }];
    let has_typst = Command::new("typst").arg("--version").output().is_ok();
    for layout in ReportLayout::ALL {
        let design = build(&rig_source(Some(layout.as_str())));
        let inputs = inputs_with(&design, &sheets, &open);
        let typ_bytes = dossier(&inputs, Format::Typ).unwrap();
        let typ_text = String::from_utf8(typ_bytes.clone()).unwrap();
        let tex_text = String::from_utf8(dossier(&inputs, Format::Tex).unwrap()).unwrap();
        let typ_lower = typ_text.to_ascii_lowercase();
        let tex_lower = tex_text.to_ascii_lowercase();
        for word in banned {
            assert!(!typ_lower.contains(word), "{layout}: `{word}` in typ");
            assert!(!tex_lower.contains(word), "{layout}: `{word}` in tex");
        }
        if has_typst {
            let pdf_path = std::env::temp_dir().join(format!(
                "arc_dossier_layout_{}_{}.pdf",
                layout.as_str(),
                std::process::id()
            ));
            let mut child = Command::new("typst")
                .args(["compile", "-", pdf_path.to_str().unwrap()])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn typst");
            use std::io::Write as _;
            child.stdin.take().unwrap().write_all(&typ_bytes).unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{layout} typst compile failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let pdf = std::fs::read(&pdf_path).unwrap();
            assert!(pdf.starts_with(b"%PDF-"), "{layout} output is not PDF");
            std::fs::remove_file(&pdf_path).unwrap();
        }
    }
}
