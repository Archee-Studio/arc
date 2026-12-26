use acadrust::tables::DimStyle;
use arc_cad::{Margins, Projection, STANDARDS, clashes, compose, gaps, profile};

use crate::{dxf_doc, load};

struct Spec {
    name: &'static str,
    projection: Projection,
    comma: bool,
    margins: Margins,
    general: &'static str,
    basic_rack: &'static str,
    numbers: &'static str,
}

const SPECS: [Spec; 11] = [
    Spec {
        name: "ISO",
        projection: Projection::First,
        comma: false,
        margins: Margins {
            left: 10.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "ISO 2768-mK",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
    Spec {
        name: "DIN",
        projection: Projection::First,
        comma: true,
        margins: Margins {
            left: 20.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "ISO 2768-mK",
        basic_rack: "DIN 867",
        numbers: "shelf",
    },
    Spec {
        name: "TCVN",
        projection: Projection::First,
        comma: true,
        margins: Margins {
            left: 20.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
        },
        general: "H14, h14, \u{b1}IT14/2",
        basic_rack: "TCVN 2258-77",
        numbers: "shelf",
    },
    Spec {
        name: "GOST",
        projection: Projection::First,
        comma: true,
        margins: Margins {
            left: 20.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
        },
        general: "GOST 30893.1-mK",
        basic_rack: "GOST 13755",
        numbers: "shelf",
    },
    Spec {
        name: "ASME",
        projection: Projection::Third,
        comma: false,
        margins: Margins {
            left: 10.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "ASME Y14.5",
        basic_rack: "AGMA 201.02",
        numbers: "circle",
    },
    Spec {
        name: "JIS",
        projection: Projection::Third,
        comma: false,
        margins: Margins {
            left: 10.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "JIS B 0405-m",
        basic_rack: "JIS B 1701",
        numbers: "shelf",
    },
    Spec {
        name: "GB",
        projection: Projection::First,
        comma: false,
        margins: Margins {
            left: 25.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
        },
        general: "GB/T 1804-m",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
    Spec {
        name: "BS",
        projection: Projection::First,
        comma: false,
        margins: Margins {
            left: 10.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "ISO 2768-mK",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
    Spec {
        name: "KS",
        projection: Projection::Third,
        comma: false,
        margins: Margins {
            left: 10.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "KS B 0412-m",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
    Spec {
        name: "IS",
        projection: Projection::First,
        comma: false,
        margins: Margins {
            left: 20.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "IS 2102-m",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
    Spec {
        name: "NF",
        projection: Projection::First,
        comma: true,
        margins: Margins {
            left: 20.0,
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
        },
        general: "ISO 2768-mK",
        basic_rack: "ISO 53",
        numbers: "shelf",
    },
];

fn dim_dsep(style: &DimStyle) -> i16 {
    style.dimdsep
}

#[test]
fn registry_exposes_all_eleven_standards_and_ansi_alias() {
    assert_eq!(
        STANDARDS,
        [
            "ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "BS", "KS", "IS", "NF"
        ]
    );
    for spec in SPECS {
        let got = profile(spec.name).unwrap();
        assert_eq!(got.name, spec.name);
        assert_eq!(got.projection, spec.projection, "{}", spec.name);
        assert_eq!(got.comma, spec.comma, "{}", spec.name);
        assert_eq!(got.margins, spec.margins, "{}", spec.name);
        assert_eq!(got.general, spec.general, "{}", spec.name);
        assert_eq!(got.basic_rack, spec.basic_rack, "{}", spec.name);
        assert_eq!(got.numbers, spec.numbers, "{}", spec.name);
        let lower = profile(&spec.name.to_ascii_lowercase()).unwrap();
        assert_eq!(lower, got, "case-insensitive {}", spec.name);
    }
    let ansi = profile("ANSI").unwrap();
    let asme = profile("ASME").unwrap();
    assert_eq!(ansi.projection, Projection::Third);
    assert_eq!(ansi.numbers, asme.numbers);
    assert_eq!(ansi.margins, asme.margins);
    assert_eq!(ansi.general, asme.general);
    assert_eq!(ansi.basic_rack, asme.basic_rack);
    assert!(!ansi.comma);
    assert!(profile("UNKNOWN").is_none());
}

#[test]
fn every_standard_drives_gaps_rack_decimal_and_clash_free_sheet() {
    for spec in SPECS {
        let src = format!(
            "part sample {{\n  material = \"steel\"\n  in module = 4 mm\n  in teeth = 20\n  body = cylinder {{ d = 80 mm, length = 24 mm }}\n  cad = {{ standard = \"{}\", kind = \"toothed\", views = [\"front\", \"left\"], title = {{ number = \"DWG-01\" }} }}\n}}\n",
            spec.name
        );
        let (built, made) = load(&src);
        let owed = gaps(&built, &made);
        let tol_gap = owed
            .iter()
            .find(|gap| gap.what == "no general tolerance")
            .unwrap_or_else(|| panic!("{}: expected general tolerance gap in {owed:?}", spec.name));
        let expected_fix = format!("general = \"{}\"", spec.general);
        assert!(
            tol_gap.fix.contains(&expected_fix),
            "{}: expected {expected_fix} in {}",
            spec.name,
            tol_gap.fix
        );
        let (sheet, _) = compose(&built, &made, &|| Vec::new());
        assert_eq!(sheet.look.comma, spec.comma, "{}", spec.name);
        assert_eq!(sheet.look.margins, spec.margins, "{}", spec.name);
        assert!(
            clashes(&sheet).is_empty(),
            "{}: {:?}",
            spec.name,
            clashes(&sheet)
        );
        let rendered = arc_cad::svg(&sheet);
        assert!(
            rendered.contains(spec.basic_rack),
            "{}: missing basic rack {}",
            spec.name,
            spec.basic_rack
        );
        let doc = dxf_doc(&sheet);
        let style = doc.dim_styles.get("ARC").unwrap();
        let wanted_sep = if spec.comma { 44 } else { 46 };
        assert_eq!(dim_dsep(style), wanted_sep, "{}", spec.name);
    }
}
