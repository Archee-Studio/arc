use crate::ast::{ExprKind, Member};
use crate::format::{DEFAULT_MAX_WIDTH, FormatOptions, format, format_with};
use crate::parse::{expression, parse};
use crate::report::Source;
use crate::unit::unit;

fn parse_ok(text: &str) -> crate::ast::File {
    let source = Source::new("t.arcl", text);
    let (file, reports) = parse(&source);
    assert!(
        reports.is_empty(),
        "unexpected reports for {text}:\n{reports:?}"
    );
    file
}

fn round_trip(text: &str) {
    let original = parse_ok(text);
    let once = format(&Source::new("t.arcl", text));
    let twice = format(&Source::new("t.arcl", &once));
    assert_eq!(
        once, twice,
        "formatter not idempotent:\nonce:\n{once}\ntwice:\n{twice}"
    );
    let reparsed = parse_ok(&once);
    assert_eq!(original.types.len(), reparsed.types.len());
    assert_eq!(original.parts.len(), reparsed.parts.len());
    assert_eq!(
        format!("{:?}", strip_spans_file(&original)),
        format!("{:?}", strip_spans_file(&reparsed)),
        "AST mismatch after format:\nformatted:\n{once}"
    );
}

fn strip_spans_file(file: &crate::ast::File) -> String {
    let out = format!("{:?}{:?}", file.types, file.parts);
    let mut cleaned = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(at) = rest.find("Span {") {
        cleaned.push_str(&rest[..at]);
        if let Some(end) = rest[at..].find('}') {
            cleaned.push_str("Span");
            rest = &rest[at + end + 1..];
        } else {
            break;
        }
    }
    cleaned.push_str(rest);
    cleaned
}

#[test]
fn s21_unicode_math_and_blueprint_operators() {
    let src = "\
arc 0.1.0
part uni {
  a = 100 mm ± 0.5 mm
  b = 4 × 5 mm
  c = 20 mm ÷ 4
  ang = 45°
  r1 = 12 µm
  r2 = 12 μm
  check c1: b ≥ 10 mm and c ≤ 10 mm and b ≠ c, \"unicode ops\"
}
";
    round_trip(src);
    let file = parse_ok(src);
    assert_eq!(file.parts[0].members.len(), 7);
}

#[test]
fn s22_dms_angle_literals() {
    let (e1, r1) = expression(&Source::new("t.arcl", "16°12'30\""));
    assert!(r1.is_empty(), "{r1:?}");
    let Some(ExprKind::Number {
        value,
        unit: Some(u),
        ..
    }) = e1.map(|e| e.kind)
    else {
        panic!("expected angle number");
    };
    let expected = 16.0 + 12.0 / 60.0 + 30.0 / 3600.0;
    assert!((value - expected).abs() < 1e-12);
    assert_eq!(u.name, "deg");

    let (e2, r2) = expression(&Source::new("t.arcl", "16°12'"));
    assert!(r2.is_empty(), "{r2:?}");
    let Some(ExprKind::Number { value, .. }) = e2.map(|e| e.kind) else {
        panic!("expected angle number");
    };
    assert!((value - 16.2).abs() < 1e-12);

    let (_, bad) = expression(&Source::new("t.arcl", "16°65'"));
    assert!(!bad.is_empty(), "minutes >= 60 must be rejected");
}

#[test]
fn s23_diameter_prefix_and_s24_compound_units() {
    round_trip(
        "arc 0.1.0\npart bore {\n  d = Ø120 mm\n  d2 = Ø(d)\n  k = 50 W/(m*K)\n  i = 1200 mm^4\n  rho = 7850 kg/m^3\n  trq = 10 N*mm\n  pwr = 5 kW/rpm\n}\n",
    );
    let k = unit("W/(m*K)").expect("W/(m*K)");
    assert_eq!(k.dims, [6, 6, -18, -6, 0]);
    assert!((k.factor - 1e3).abs() < 1e-9);
    assert_eq!(unit("W/(m*Z)"), None);
    assert_eq!(unit("W/()"), None);
    assert_eq!(unit("W/(m*K"), None);
    assert_eq!(unit("mm/z"), None);
}

#[test]
fn s25_fits_and_threads_parse_and_round_trip() {
    round_trip(
        "arc 0.1.0\npart fit_part {\n  d1 = 40 mm @ H7/k6\n  d2 = 40 mm @ H7\n  t1 = thread(\"M12x1.75\")\n  t2 = thread(M10)\n  t3 = M12x1.75\n}\n",
    );
    let (_, bad) = expression(&Source::new("t.arcl", "40 mm @ invalid"));
    assert!(!bad.is_empty());
}

#[test]
fn s26_anchor_s27_named_check_s28_raw_multiline_s29_where_s30_when() {
    let src = "\
arc 0.1.0
type PositiveLen = length where self > 0 mm
type IsoModule = length where self in [1, 2, 3, 4, 5, 6] mm
type CastWall = length where self >= 8 mm

part shaft {
  in has_key = true
  in wall: CastWall = 10 mm
  note = \"\"\"
    Line one {not_interp}
      Indented line two
    \"\"\"
  sigma = 32 * M / (pi * d^3) where M = hypot(3 Nm, 4 Nm), d = 20 mm
  left_ref = @shaft.left + 12 mm
  split_ref = @housing.split
  cut bore = cylinder { d = 14 mm, length = 9 mm }
  when has_key {
    slot = block { length = 40 mm, width = 8 mm, height = 7 mm }
    join slot on bore
  }
  check bending_sf: wall >= 8 mm, \"shaft bending\"
  check wall > 0 mm, \"anonymous check\"
}
";
    round_trip(src);
    let file = parse_ok(src);
    assert_eq!(file.types.len(), 3);
    let part = &file.parts[0];
    let has_named = part
        .members
        .iter()
        .any(|m| matches!(m, Member::Check { label: Some(l), .. } if l.text == "bending_sf"));
    let has_anon = part
        .members
        .iter()
        .any(|m| matches!(m, Member::Check { label: None, .. }));
    assert!(has_named && has_anon);
    let Some(Member::Set(note)) = part.member("note") else {
        panic!("expected note field");
    };
    assert_eq!(
        note.value.kind,
        ExprKind::Text("Line one {not_interp}\n  Indented line two".to_owned())
    );
    let Some(Member::Set(bore)) = part.member("bore") else {
        panic!("expected cut bore");
    };
    let ExprKind::Record { fields, .. } = &bore.value.kind else {
        panic!("expected record");
    };
    assert!(
        fields
            .iter()
            .any(|f| f.name.text == "cut" && f.value.kind == ExprKind::Flag(true))
    );
}

#[test]
fn s30_single_line_when_with_semicolon() {
    round_trip(
        "arc 0.1.0\npart p {\n  in has_key = true\n  when has_key { slot = block { length = 4 mm, width = 4 mm, height = 4 mm }; join slot on body }\n}\n",
    );
}

#[test]
fn gap_7_diff_native_format_configurable_width() {
    assert_eq!(DEFAULT_MAX_WIDTH, 120);
    let long = "arc 0.1.0\npart wide {\n  body = cylinder { d = 120 mm, length = 240 mm, start_chamfer = 2 mm, end_chamfer = 2 mm, view = \"front\", material = \"steel\" }\n}\n";
    let wrapped_80 = format_with(
        &Source::new("t.arcl", long),
        FormatOptions { max_width: 80 },
    );
    assert!(wrapped_80.contains("{\n    d = 120 mm,\n"));
    assert_eq!(
        format_with(
            &Source::new("t.arcl", &wrapped_80),
            FormatOptions { max_width: 80 }
        ),
        wrapped_80
    );
    let flat_140 = format_with(
        &Source::new("t.arcl", long),
        FormatOptions { max_width: 140 },
    );
    assert!(!flat_140.contains("d = 120 mm,\n"));
    assert_eq!(
        parse_ok(long).parts[0].members.len(),
        parse_ok(&wrapped_80).parts[0].members.len()
    );
}
