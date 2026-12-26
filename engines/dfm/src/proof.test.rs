use std::collections::BTreeSet;

use super::{
    ALUMINUM_ENGAGE_RATIO, BALL_LIFE_EXPONENT, BearingArrangement, BearingIssue, BearingKind,
    BearingLifeSpec, BoughtItem, CAST_IRON_ENGAGE_RATIO, DesignEffect, DesignSignals, DfmDomain,
    EngageMaterial, KeyJointSpec, MaterialClass, OilIsolation, ROLLER_LIFE_EXPONENT,
    STEEL_ENGAGE_RATIO, TaperOrientation, infer_dfm_domains, prove_bolted_joint,
    prove_catalog_conformance, prove_key_joint, prove_key_joint_with_depth, prove_support_life,
    prove_thermal_balance,
};

fn base_ball_spec() -> BearingLifeSpec {
    BearingLifeSpec {
        kind: BearingKind::Ball,
        dynamic_rating_c_n: 14_800.0,
        static_rating_c0_n: 7_800.0,
        radial_load_fr_n: 2_000.0,
        axial_load_fa_n: 0.0,
        x_factor: 1.0,
        y_factor: 0.0,
        x0_factor: 0.6,
        y0_factor: 0.5,
        speed_rpm: 1_000.0,
        required_hours: 5_000.0,
        min_s0: 1.5,
        arrangement: BearingArrangement::FixedFloating,
        taper_orientation: TaperOrientation::NotTapered,
        span_mm: 240.0,
        delta_t_k: 25.0,
    }
}

fn approx_eq(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected}, got {actual} (tol {tol})"
    );
}

#[test]
fn fv35_ball_bearing_life_passes_with_iso_281_math() {
    let spec = base_ball_spec();
    let report = prove_support_life(&spec);
    assert!(report.passed);
    assert!(report.life_ok());
    assert!(report.static_ok());
    assert!(report.arrangement_valid());
    assert!(report.issues.is_empty());
    assert!(report.reason.is_none());
    approx_eq(report.life_exponent, BALL_LIFE_EXPONENT, 1e-12);
    approx_eq(report.equivalent_dynamic_load_n, 2_000.0, 1e-9);
    approx_eq(report.equivalent_static_load_n, 2_000.0, 1e-9);
    let expected_l10 = (14_800.0_f64 / 2_000.0).powi(3);
    let expected_l10h = (1e6 / (60.0 * 1_000.0)) * expected_l10;
    approx_eq(report.l10_million_revs, expected_l10, 1e-6);
    approx_eq(report.l10h_hours, expected_l10h, 1e-3);
    approx_eq(report.static_safety_s0, 3.9, 1e-9);
}

#[test]
fn fv35_roller_bearing_uses_ten_thirds_exponent() {
    let spec = BearingLifeSpec {
        kind: BearingKind::Roller,
        dynamic_rating_c_n: 50_000.0,
        static_rating_c0_n: 56_000.0,
        radial_load_fr_n: 8_000.0,
        axial_load_fa_n: 2_000.0,
        x_factor: 1.0,
        y_factor: 1.0,
        x0_factor: 0.5,
        y0_factor: 0.8,
        speed_rpm: 1_000.0,
        required_hours: 3_000.0,
        min_s0: 2.0,
        arrangement: BearingArrangement::BackToBackO,
        taper_orientation: TaperOrientation::MatchedO,
        span_mm: 180.0,
        delta_t_k: 20.0,
    };
    let report = prove_support_life(&spec);
    assert!(report.passed);
    approx_eq(report.life_exponent, ROLLER_LIFE_EXPONENT, 1e-12);
    approx_eq(report.equivalent_dynamic_load_n, 10_000.0, 1e-9);
    let expected_l10 = 5.0_f64.powf(10.0 / 3.0);
    approx_eq(report.l10_million_revs, expected_l10, 1e-6);
    approx_eq(report.l10h_hours, (1e6 / 60_000.0) * expected_l10, 1e-3);
}

#[test]
fn fv35_face_to_face_x_matched_passes_and_mismatched_fails() {
    let mut spec = base_ball_spec();
    spec.arrangement = BearingArrangement::FaceToFaceX;
    spec.taper_orientation = TaperOrientation::MatchedX;
    assert!(prove_support_life(&spec).passed);

    spec.taper_orientation = TaperOrientation::MatchedO;
    let bad = prove_support_life(&spec);
    assert!(!bad.passed);
    assert!(!bad.arrangement_valid());
    assert!(bad.issues.contains(&BearingIssue::TaperOrientationMismatch));

    spec.arrangement = BearingArrangement::BackToBackO;
    spec.taper_orientation = TaperOrientation::SingleUnopposed;
    let single = prove_support_life(&spec);
    assert!(!single.passed);
    assert!(
        single
            .issues
            .contains(&BearingIssue::TaperOrientationMismatch)
    );
}

#[test]
fn fv35_rejects_dual_fixed_long_warm_shaft_and_allows_short_cool() {
    let mut spec = base_ball_spec();
    spec.arrangement = BearingArrangement::DualFixed;
    spec.span_mm = 400.0;
    spec.delta_t_k = 30.0;
    let fail = prove_support_life(&spec);
    assert!(!fail.passed);
    assert!(!fail.arrangement_valid());
    assert!(fail.issues.contains(&BearingIssue::DualFixedThermalBind));

    spec.span_mm = 100.0;
    spec.delta_t_k = 5.0;
    let pass = prove_support_life(&spec);
    assert!(pass.passed);
    assert!(pass.arrangement_valid());
}

#[test]
fn fv35_rejects_low_life_low_static_safety_tandem_and_bad_input() {
    let mut spec = base_ball_spec();
    spec.radial_load_fr_n = 6_000.0;
    spec.required_hours = 10_000.0;
    spec.min_s0 = 2.0;
    spec.arrangement = BearingArrangement::Tandem;
    let fail = prove_support_life(&spec);
    assert!(!fail.passed);
    assert!(!fail.life_ok());
    assert!(!fail.static_ok());
    assert!(!fail.arrangement_valid());
    assert!(fail.issues.contains(&BearingIssue::InsufficientLife));
    assert!(
        fail.issues
            .contains(&BearingIssue::InsufficientStaticSafety)
    );
    assert!(
        fail.issues
            .contains(&BearingIssue::UnsupportedTandemArrangement)
    );

    spec.speed_rpm = 0.0;
    let invalid = prove_support_life(&spec);
    assert!(!invalid.passed);
    assert!(invalid.reason.is_some());

    let mut zero_load = base_ball_spec();
    zero_load.radial_load_fr_n = 0.0;
    zero_load.axial_load_fa_n = 0.0;
    let unloaded = prove_support_life(&zero_load);
    assert!(unloaded.passed);
    assert!(unloaded.l10h_hours.is_infinite());
    assert!(unloaded.static_safety_s0.is_infinite());
}

#[test]
fn fv36_key_joint_passes_and_fails_crush_and_shear() {
    let pass = prove_key_joint(120.0, 40.0, 12.0, 8.0, 48.0, 100.0, 60.0);
    assert!(pass.passed);
    assert!(pass.crush_ok);
    assert!(pass.shear_ok);
    assert!(pass.reason.is_none());
    approx_eq(pass.contact_height_mm, 4.0, 1e-9);
    approx_eq(
        pass.crushing_stress_mpa,
        240_000.0 / (40.0 * 48.0 * 4.0),
        1e-6,
    );
    approx_eq(
        pass.shear_stress_mpa,
        240_000.0 / (40.0 * 48.0 * 12.0),
        1e-6,
    );

    let crush_fail = prove_key_joint(400.0, 40.0, 12.0, 8.0, 40.0, 100.0, 120.0);
    assert!(!crush_fail.passed);
    assert!(!crush_fail.crush_ok);
    assert!(crush_fail.shear_ok);

    let both_fail = prove_key_joint(900.0, 30.0, 8.0, 7.0, 30.0, 90.0, 50.0);
    assert!(!both_fail.passed);
    assert!(!both_fail.crush_ok);
    assert!(!both_fail.shear_ok);

    let exact_din = prove_key_joint_with_depth(&KeyJointSpec {
        torque_nm: 120.0,
        d_mm: 40.0,
        b_mm: 12.0,
        h_mm: 8.0,
        t1_mm: 5.0,
        len_mm: 48.0,
        allow_crush_mpa: 100.0,
        allow_shear_mpa: 60.0,
    });
    assert!(exact_din.passed);
    approx_eq(exact_din.contact_height_mm, 3.0, 1e-9);
    approx_eq(
        exact_din.crushing_stress_mpa,
        240_000.0 / (40.0 * 48.0 * 3.0),
        1e-6,
    );

    let bad = prove_key_joint_with_depth(&KeyJointSpec {
        torque_nm: 100.0,
        d_mm: 40.0,
        b_mm: 12.0,
        h_mm: 8.0,
        t1_mm: 8.0,
        len_mm: 48.0,
        allow_crush_mpa: 100.0,
        allow_shear_mpa: 60.0,
    });
    assert!(!bad.passed);
}

#[test]
fn fv36_bolted_joint_passes_and_catches_separation_overload_and_strip() {
    approx_eq(EngageMaterial::Steel.min_ratio(), STEEL_ENGAGE_RATIO, 1e-12);
    approx_eq(
        EngageMaterial::CastIron.min_ratio(),
        CAST_IRON_ENGAGE_RATIO,
        1e-12,
    );
    approx_eq(
        EngageMaterial::Aluminum.min_ratio(),
        ALUMINUM_ENGAGE_RATIO,
        1e-12,
    );

    let pass = prove_bolted_joint(
        18_000.0,
        12_000.0,
        0.25,
        28_000.0,
        16.0,
        10.0,
        EngageMaterial::CastIron.min_ratio(),
    );
    assert!(pass.passed);
    assert!(pass.separation_ok());
    assert!(pass.proof_ok());
    assert!(pass.engagement_ok());
    approx_eq(pass.fastener_load_n, 21_000.0, 1e-9);
    approx_eq(pass.residual_clamp_n, 9_000.0, 1e-9);
    approx_eq(pass.required_engage_mm, 15.0, 1e-9);

    let separate = prove_bolted_joint(
        6_000.0,
        12_000.0,
        0.2,
        30_000.0,
        20.0,
        10.0,
        EngageMaterial::Steel.min_ratio(),
    );
    assert!(!separate.passed);
    assert!(!separate.separation_ok());
    assert!(separate.proof_ok());
    assert!(separate.engagement_ok());

    let overload = prove_bolted_joint(
        26_000.0,
        15_000.0,
        0.3,
        28_000.0,
        20.0,
        10.0,
        EngageMaterial::Steel.min_ratio(),
    );
    assert!(!overload.passed);
    assert!(overload.separation_ok());
    assert!(!overload.proof_ok());
    assert!(overload.engagement_ok());

    let strip_al = prove_bolted_joint(
        18_000.0,
        10_000.0,
        0.25,
        30_000.0,
        18.0,
        10.0,
        EngageMaterial::Aluminum.min_ratio(),
    );
    assert!(!strip_al.passed);
    assert!(strip_al.separation_ok());
    assert!(strip_al.proof_ok());
    assert!(!strip_al.engagement_ok());
    approx_eq(strip_al.required_engage_mm, 20.0, 1e-9);

    let bad_c = prove_bolted_joint(10_000.0, 5_000.0, 1.2, 20_000.0, 15.0, 10.0, 1.0);
    assert!(!bad_c.passed);
}

#[test]
fn fv37_thermal_balance_passes_and_fails_overtemp_or_missing_oil_ring() {
    let pass = prove_thermal_balance(5.5, 0.94, 0.45, 14.0, 25.0, 85.0, OilIsolation::Isolated);
    assert!(pass.passed);
    assert!(pass.temp_ok);
    assert!(pass.isolation_ok);
    assert!(pass.reason.is_none());
    approx_eq(pass.loss_power_w, 330.0, 1e-6);
    approx_eq(pass.temp_rise_k, 330.0 / (14.0 * 0.45), 1e-6);
    approx_eq(pass.oil_temp_c, 25.0 + 330.0 / 6.3, 1e-6);

    let overtemp =
        prove_thermal_balance(11.0, 0.94, 0.45, 14.0, 25.0, 85.0, OilIsolation::Isolated);
    assert!(!overtemp.passed);
    assert!(!overtemp.temp_ok);
    assert!(overtemp.isolation_ok);
    assert!(overtemp.temp_margin_c < 0.0);

    let unisolated = prove_thermal_balance(
        5.5,
        0.94,
        0.45,
        14.0,
        25.0,
        85.0,
        OilIsolation::MissingOilRing,
    );
    assert!(!unisolated.passed);
    assert!(unisolated.temp_ok);
    assert!(!unisolated.isolation_ok);
    assert!(unisolated.reason.is_some());

    let bad_eff = prove_thermal_balance(5.5, 1.05, 0.45, 14.0, 25.0, 85.0, OilIsolation::Isolated);
    assert!(!bad_eff.passed);
}

#[test]
fn infer_dfm_domains_maps_effects_deterministically() {
    let empty = infer_dfm_domains(&DesignSignals::new());
    assert!(empty.domains.is_empty());
    assert!(empty.reasons.is_empty());

    let housing = DesignSignals::new()
        .with_material(MaterialClass::CastIron)
        .with_effect(DesignEffect::Draft);
    let cast = infer_dfm_domains(&housing);
    assert!(cast.contains(DfmDomain::DfmCast));
    assert!(!cast.contains(DfmDomain::DfmCnc));
    assert!(
        cast.reasons
            .iter()
            .any(|r| r.rule == "draft + cast_iron -> dfm_cast")
    );

    let wrought_draft = DesignSignals::new()
        .with_material(MaterialClass::WroughtSteel)
        .with_effect(DesignEffect::Draft);
    assert!(!infer_dfm_domains(&wrought_draft).contains(DfmDomain::DfmCast));

    let shaft = DesignSignals::new()
        .with_effect(DesignEffect::Revolve)
        .with_effect(DesignEffect::DriveSlot);
    let cnc = infer_dfm_domains(&shaft);
    assert!(cnc.contains(DfmDomain::DfmCnc));
    assert!(cnc.contains(DfmDomain::DfmAsm));
    assert!(
        cnc.reasons
            .iter()
            .any(|r| r.rule == "revolve + keyway -> dfm_cnc")
    );

    let gearbox = DesignSignals::new()
        .with_effect(DesignEffect::MeshedPair)
        .with_effect(DesignEffect::OilBath)
        .with_effect(DesignEffect::RollingSupport)
        .with_effect(DesignEffect::Fastener);
    let lube = infer_dfm_domains(&gearbox);
    assert!(lube.contains(DfmDomain::Lubrication));
    assert!(lube.contains(DfmDomain::Thermal));
    assert!(lube.contains(DfmDomain::DfmAsm));
    assert!(
        lube.reasons
            .iter()
            .any(|r| r.rule == "gear + oil_bath -> lubrication")
    );
    assert!(
        lube.reasons
            .iter()
            .any(|r| r.rule == "gear + oil_bath -> thermal")
    );

    let sheet_weld = DesignSignals::new()
        .with_effect(DesignEffect::Bend)
        .with_effect(DesignEffect::Weld);
    let fab = infer_dfm_domains(&sheet_weld);
    assert!(fab.contains(DfmDomain::DfmSheet));
    assert!(fab.contains(DfmDomain::DfmWeld));
    assert_eq!(fab.domain_ids(), vec!["dfm_sheet", "dfm_weld"]);
}

#[test]
fn fv40_catalog_conformance_passes_and_rejects_fictional_sizes() {
    let catalog: BTreeSet<String> = ["SKF-6205-2RS", "DIN-6885-A-8x7x32", "ISO-4014-M10x40"]
        .into_iter()
        .map(str::to_owned)
        .collect();

    let good_items = vec![
        BoughtItem {
            label: "B1".to_owned(),
            standard: "ISO 15".to_owned(),
            catalog_code: "SKF-6205-2RS".to_owned(),
        },
        BoughtItem {
            label: "K1".to_owned(),
            standard: "DIN 6885".to_owned(),
            catalog_code: "DIN-6885-A-8x7x32".to_owned(),
        },
    ];
    let pass = prove_catalog_conformance(&good_items, &catalog);
    assert!(pass.passed);
    assert_eq!(pass.checked_count, 2);
    assert_eq!(pass.matched_count, 2);
    assert!(pass.missing.is_empty());
    assert!(pass.reason.is_none());

    let mixed_items = vec![
        BoughtItem {
            label: "B1".to_owned(),
            standard: "ISO 15".to_owned(),
            catalog_code: "SKF-6205-2RS".to_owned(),
        },
        BoughtItem {
            label: "B9".to_owned(),
            standard: "ISO 15".to_owned(),
            catalog_code: "SKF-6299-FAKE".to_owned(),
        },
        BoughtItem {
            label: "F1".to_owned(),
            standard: "ISO 4014".to_owned(),
            catalog_code: "   ".to_owned(),
        },
    ];
    let fail = prove_catalog_conformance(&mixed_items, &catalog);
    assert!(!fail.passed);
    assert_eq!(fail.checked_count, 3);
    assert_eq!(fail.matched_count, 1);
    assert_eq!(fail.missing.len(), 2);
    assert!(fail.reason.is_some());
    assert_eq!(fail.missing.first().map(|m| m.label.as_str()), Some("B9"));
    assert_eq!(fail.missing.get(1).map(|m| m.label.as_str()), Some("F1"));

    let empty = prove_catalog_conformance(&[], &catalog);
    assert!(empty.passed);
    assert_eq!(empty.checked_count, 0);
}

#[test]
fn fv42_key_joint_checks_shaft_side_crushing_and_rejects_zero_t1() {
    let zero_t1 = prove_key_joint_with_depth(&KeyJointSpec {
        torque_nm: 100.0,
        d_mm: 40.0,
        b_mm: 12.0,
        h_mm: 8.0,
        t1_mm: 0.0,
        len_mm: 40.0,
        allow_crush_mpa: 120.0,
        allow_shear_mpa: 80.0,
    });
    assert!(!zero_t1.passed);
    assert!(
        zero_t1
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("0 < t1_mm < h_mm")
    );

    let thin_shaft_slot = prove_key_joint_with_depth(&KeyJointSpec {
        torque_nm: 100.0,
        d_mm: 40.0,
        b_mm: 12.0,
        h_mm: 10.0,
        t1_mm: 2.0,
        len_mm: 40.0,
        allow_crush_mpa: 1000.0,
        allow_shear_mpa: 1000.0,
    });
    let expected_crush = 2.0 * 100.0 * 1000.0 / (40.0 * 40.0 * 2.0);
    assert!((thin_shaft_slot.crushing_stress_mpa - expected_crush).abs() < 1e-6);
}
