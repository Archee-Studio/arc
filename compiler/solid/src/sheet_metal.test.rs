use std::f64::consts::FRAC_PI_2;

use super::{
    BendDirection, BendSpec, BendTable, BendTableEntry, KFactorRule, MetalGrade, MetalPart,
    RadiusPolicy, ReliefKind, ReliefStatus, SheetMetalError, din6935_k_factor,
};

#[test]
fn din6935_k_factor_bounds_and_values() {
    let k_sharp = din6935_k_factor(0.05, 2.0);
    let k_one = din6935_k_factor(2.0, 2.0);
    let k_two = din6935_k_factor(4.0, 2.0);
    let k_large = din6935_k_factor(20.0, 2.0);
    assert!((0.20..=0.50).contains(&k_sharp));
    assert!((k_one - 0.325).abs() < 1e-12);
    assert!((k_two - 0.5 * (0.65 + 0.5 * 2.0_f64.log10())).abs() < 1e-12);
    assert!((k_large - 0.50).abs() < 1e-12);
}

#[test]
fn l_bracket_matches_solidworks_and_din6935() {
    let t = 2.0;
    let r = 4.0;
    let k = 0.40;
    let bend = BendSpec::new(FRAC_PI_2, r, KFactorRule::Explicit(k));
    let part = MetalPart::l_bracket(50.0, 40.0, 30.0, t, MetalGrade::MildSteel, bend).unwrap();
    let flat = part.unfold(None, RadiusPolicy::Strict).unwrap();
    let ba = FRAC_PI_2 * (r + k * t);
    let ossb = r + t;
    let bd = 2.0 * ossb - ba;
    let expected = 50.0 + 40.0 - bd;
    assert!((flat.total_length - expected).abs() < 1e-12);
    assert_eq!(flat.bend_lines.len(), 1);
    let line = &flat.bend_lines[0];
    assert_eq!(line.direction, BendDirection::Up);
    assert!((line.allowance - ba).abs() < 1e-12);
    assert!((line.deduction - bd).abs() < 1e-12);
    assert!((line.outside_setback - ossb).abs() < 1e-12);
    assert!((line.inside_setback - r).abs() < 1e-12);
    assert!((flat.blank_area_mm2 - flat.total_length * 30.0).abs() < 1e-9);
    let expected_mass = flat.blank_area_mm2 * t * 1e-9 * MetalGrade::MildSteel.density_kg_m3();
    assert!((flat.mass_kg - expected_mass).abs() < 1e-12);
}

#[test]
fn u_channel_matches_double_bend_deduction() {
    let t = 3.0;
    let r = 3.0;
    let bend = BendSpec::new(FRAC_PI_2, r, KFactorRule::AutoDin6935);
    let k = din6935_k_factor(r, t);
    let part =
        MetalPart::u_channel(40.0, 80.0, 35.0, 50.0, t, MetalGrade::Aluminum5052, bend).unwrap();
    let flat = part.unfold(None, RadiusPolicy::Strict).unwrap();
    let ba = FRAC_PI_2 * (r + k * t);
    let ossb = r + t;
    let bd = 2.0 * ossb - ba;
    let expected = 40.0 + 80.0 + 35.0 - 2.0 * bd;
    assert!((flat.total_length - expected).abs() < 1e-12);
    assert_eq!(flat.bend_lines.len(), 2);
}

#[test]
fn bend_table_override_interpolates_and_validates() {
    let table = BendTable::new(vec![
        BendTableEntry {
            ratio: 1.0,
            k_factor: 0.34,
        },
        BendTableEntry {
            ratio: 3.0,
            k_factor: 0.46,
        },
    ])
    .unwrap();
    let bend = BendSpec::new(FRAC_PI_2, 4.0, KFactorRule::FromTable);
    let part = MetalPart::l_bracket(60.0, 60.0, 25.0, 2.0, MetalGrade::Stainless304, bend).unwrap();
    let flat = part.unfold(Some(&table), RadiusPolicy::Strict).unwrap();
    assert!((flat.bend_lines[0].k_factor - 0.40).abs() < 1e-12);
    assert_eq!(
        part.unfold(None, RadiusPolicy::Strict).unwrap_err(),
        SheetMetalError::InvalidBendTable
    );
}

#[test]
fn min_radius_and_relief_notch_validation() {
    let mut bend = BendSpec::new(FRAC_PI_2, 1.0, KFactorRule::AutoDin6935);
    bend.direction = BendDirection::Down;
    bend.relief = ReliefKind::Rectangular {
        width: 1.0,
        depth: 1.0,
    };
    let part = MetalPart::l_bracket(40.0, 40.0, 30.0, 2.0, MetalGrade::Stainless304, bend).unwrap();
    assert_eq!(
        part.unfold(None, RadiusPolicy::Strict).unwrap_err(),
        SheetMetalError::MinBendRadiusViolation
    );
    let adv = part.unfold(None, RadiusPolicy::Advisory).unwrap();
    assert_eq!(adv.notches.len(), 1);
    assert_eq!(adv.notches[0].status, ReliefStatus::UndersizedBoth);
    assert!(adv.warnings.len() >= 2);
    assert!(adv.bend_lines[0].annotation.starts_with("DOWN 90.0deg"));
    assert!(adv.blank_area_mm2 < adv.total_length * 30.0);

    let mut good_bend = BendSpec::new(FRAC_PI_2, 3.0, KFactorRule::AutoDin6935);
    good_bend.relief = ReliefKind::Obround {
        width: 2.5,
        depth: 6.0,
    };
    let ok_part =
        MetalPart::l_bracket(40.0, 40.0, 30.0, 2.0, MetalGrade::Stainless304, good_bend).unwrap();
    let ok_flat = ok_part.unfold(None, RadiusPolicy::Strict).unwrap();
    assert_eq!(ok_flat.notches[0].status, ReliefStatus::Sufficient);
    assert!(ok_flat.warnings.is_empty());
}
