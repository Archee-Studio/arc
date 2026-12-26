use arc_cad::{
    Ink, Item, P2, Path2, Projection, Sheet, Stroke, compose, projection_symbol, sheet_audit, tally,
};

use crate::load;

fn multi_view_sheet(standard: &str) -> Sheet {
    let src = format!(
        "part plate {{\n  body = block {{ length = 60 mm, width = 40 mm, height = 12 mm }}\n  cad = {{ standard = \"{standard}\", views = [\"front\", \"left\"], title = {{ number = \"D-10\" }} }}\n}}\n"
    );
    let (built, made) = load(&src);
    compose(&built, &made, &|| Vec::new()).0
}

fn flip_cone_orientation(sheet: &mut Sheet) {
    let center = sheet.frame.iter().find_map(|item| match item {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Arc { center, radius, .. },
        }) if (*radius - 4.0).abs() < 0.2 => Some(*center),
        _ => None,
    });
    let center = center.unwrap();
    let xs: Vec<f64> = sheet
        .frame
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(a, b),
            }) if (a.y - center.y).abs() <= 6.0
                && (b.y - center.y).abs() <= 6.0
                && (a.x - center.x).abs() <= 26.0
                && (b.x - center.x).abs() <= 26.0 =>
            {
                Some([a.x, b.x])
            }
            _ => None,
        })
        .flatten()
        .collect();
    let lo_x = xs.iter().copied().fold(f64::MAX, f64::min);
    let hi_x = xs.iter().copied().fold(f64::MIN, f64::max);
    let cone_mid = f64::midpoint(lo_x, hi_x);
    let flip = |p: P2| {
        if (p.y - center.y).abs() <= 6.0 && (p.x - center.x).abs() <= 26.0 {
            P2::new(2.0 * cone_mid - p.x, p.y)
        } else {
            p
        }
    };
    for item in &mut sheet.frame {
        if let Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(a, b),
        }) = item
            && (a.y - center.y).abs() <= 6.0
            && (b.y - center.y).abs() <= 6.0
            && (a.x - center.x).abs() <= 26.0
            && (b.x - center.x).abs() <= 26.0
        {
            *a = flip(*a);
            *b = flip(*b);
        }
    }
}

#[test]
fn rendered_projection_symbol_matches_standard_projection() {
    for (standard, expected) in [
        ("ISO", Projection::First),
        ("TCVN", Projection::First),
        ("DIN", Projection::First),
        ("GOST", Projection::First),
        ("GB", Projection::First),
        ("ASME", Projection::Third),
        ("ANSI", Projection::Third),
        ("JIS", Projection::Third),
        ("KS", Projection::Third),
    ] {
        let sheet = multi_view_sheet(standard);
        assert_eq!(sheet.look.projection, Some(expected), "{standard}");
        assert_eq!(projection_symbol(&sheet), Some(expected), "{standard}");
        let audit = sheet_audit(&sheet, sheet.look.projection);
        assert!(audit.projection_mismatch.is_none(), "{standard}: {audit:?}");
        assert_eq!(tally(&sheet).projection_mismatch, 0, "{standard}");
    }
}

#[test]
fn mismatched_projection_symbol_is_flagged() {
    let iso = multi_view_sheet("ISO");
    let wrong_expected = sheet_audit(&iso, Some(Projection::Third));
    assert_eq!(
        wrong_expected.projection_mismatch,
        Some((Projection::Third, Projection::First))
    );

    let asme = multi_view_sheet("ASME");
    let wrong_asme = sheet_audit(&asme, Some(Projection::First));
    assert_eq!(
        wrong_asme.projection_mismatch,
        Some((Projection::First, Projection::Third))
    );

    let mut swapped = multi_view_sheet("ISO");
    flip_cone_orientation(&mut swapped);
    assert_eq!(projection_symbol(&swapped), Some(Projection::Third));
    assert_eq!(tally(&swapped).projection_mismatch, 1);
}

#[test]
fn sheet_without_projection_symbol_reports_no_mismatch() {
    let src = "part single {\n  body = block { length = 40 mm, width = 30 mm, height = 10 mm }\n  cad = { standard = \"ISO\", views = [\"front\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    assert_eq!(projection_symbol(&sheet), None);
    assert_eq!(tally(&sheet).projection_mismatch, 0);
}
