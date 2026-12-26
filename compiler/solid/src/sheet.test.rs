use std::f64::consts::FRAC_PI_2;

use super::{SheetBend, SheetLeg, SheetMaterial, SheetPart};

#[test]
fn flat_pattern_conserves_neutral_axis_length() {
    let bend = SheetBend::new(FRAC_PI_2, 4.0, SheetMaterial::MildSteel.default_k_factor());
    let part = SheetPart {
        thickness: 2.0,
        width: 40.0,
        legs: vec![
            SheetLeg {
                length: 30.0,
                bend: Some(bend),
            },
            SheetLeg {
                length: 25.0,
                bend: None,
            },
        ],
    };
    let flat = part.flat_pattern().unwrap();
    let ba = FRAC_PI_2 * (4.0 + 0.40 * 2.0);
    assert!((flat.total_length - (30.0 + 25.0 + ba)).abs() < 1e-12);
    assert_eq!(flat.bend_lines.len(), 1);
    assert_eq!(flat.notches.len(), 1);
    let (low, high) = flat.outline.bounds();
    assert!((low.0 - 0.0).abs() < 1e-9);
    assert!((high.0 - flat.total_length).abs() < 1e-9);
    assert!((low.1 + 20.0).abs() < 1e-9);
    assert!((high.1 - 20.0).abs() < 1e-9);
}

#[test]
fn l_bracket_matches_bend_deduction_formula() {
    let bend = SheetBend::new(FRAC_PI_2, 3.0, 0.38);
    let t = 2.0;
    let part = SheetPart::l_bracket(50.0, 40.0, 30.0, t, bend).unwrap();
    let flat = part.flat_pattern().unwrap();
    let expected = 50.0 + 40.0 - bend.deduction(t);
    assert!((flat.total_length - expected).abs() < 1e-12);
    let body = part.folded_body("bracket").unwrap();
    assert_eq!(body.leaves.len(), 3);
}
