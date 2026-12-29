use core::f64::consts::PI;

use arc_cad::mcad::dfm::{
    ALUMINUM_CTE_PER_K, BearingThermalInput, BucklingRegime, CAST_IRON_CTE_PER_K,
    ColumnBucklingInput, EndFixity, HousingMaterial, InterferenceFitInput, MarinFactors,
    ParentMaterial, STEEL_CTE_PER_K, ShaftFatigueInput, ThreadEngagementInput,
    check_bearing_thermal_expansion, check_euler_johnson_buckling, check_interference_fit,
    check_shaft_fatigue_goodman, check_thread_engagement,
};

#[test]
fn thread_engagement_ratios_and_warnings() {
    assert!((ParentMaterial::Steel.min_engagement_ratio() - 1.0).abs() < 1e-12);
    assert!((ParentMaterial::CastIron.min_engagement_ratio() - 1.5).abs() < 1e-12);
    assert!((ParentMaterial::Aluminum.min_engagement_ratio() - 2.0).abs() < 1e-12);
    assert!((ParentMaterial::Brass.min_engagement_ratio() - 1.25).abs() < 1e-12);
    assert!((ParentMaterial::Plastic.min_engagement_ratio() - 2.5).abs() < 1e-12);

    let short_al = ThreadEngagementInput {
        nominal_diameter_m: 0.010,
        pitch_m: 0.0015,
        engagement_length_m: 0.012,
        bolt_proof_strength_pa: 600.0e6,
        parent_material: ParentMaterial::Aluminum,
        parent_shear_strength_pa: ParentMaterial::Aluminum.typical_shear_strength_pa(),
        axial_load_n: 12_000.0,
        required_safety_factor: 1.5,
    };
    let report_short = check_thread_engagement(&short_al);
    assert!(report_short.is_ok());
    if let Ok(r) = report_short {
        assert!((r.tensile_stress_area_m2 - 57.99e-6).abs() < 0.1e-6);
        assert!(!r.engagement_sufficient);
        assert!(!r.passed);
        assert!(!r.warnings.is_empty());
    }

    let ok_al = ThreadEngagementInput {
        engagement_length_m: 0.022,
        ..short_al
    };
    let report_ok = check_thread_engagement(&ok_al);
    assert!(report_ok.is_ok());
    if let Ok(r) = report_ok {
        assert!(r.engagement_sufficient);
        assert!(r.shear_safety_factor > 1.5);
        assert!(r.passed);
        assert!(r.warnings.is_empty());
    }
}

#[test]
fn bearing_thermal_expansion_catches_lockup_and_clear_fit() {
    assert!((HousingMaterial::CastIron.cte_per_k() - CAST_IRON_CTE_PER_K).abs() < 1e-12);
    assert!((HousingMaterial::Aluminum.cte_per_k() - ALUMINUM_CTE_PER_K).abs() < 1e-12);
    assert!((HousingMaterial::Steel.cte_per_k() - STEEL_CTE_PER_K).abs() < 1e-12);

    let blind_pocket = BearingThermalInput {
        shaft_span_m: 0.250,
        shaft_cte_per_k: STEEL_CTE_PER_K,
        housing_cte_per_k: ALUMINUM_CTE_PER_K,
        delta_t_k: 35.0,
        delta_t_shaft_k: 0.0,
        float_clearance_m: 0.05e-3,
    };
    let locked = check_bearing_thermal_expansion(&blind_pocket);
    assert!(locked.is_ok());
    if let Ok(r) = locked {
        let expected = 0.250 * (STEEL_CTE_PER_K - ALUMINUM_CTE_PER_K) * 35.0;
        assert!((r.differential_expansion_m - expected).abs() < 1e-12);
        assert!(r.thermal_lockup);
        assert!(!r.passed);
        assert!(!r.warnings.is_empty());
    }

    let cast_iron_hot_shaft = BearingThermalInput {
        shaft_span_m: 0.300,
        shaft_cte_per_k: STEEL_CTE_PER_K,
        housing_cte_per_k: CAST_IRON_CTE_PER_K,
        delta_t_k: 35.0,
        delta_t_shaft_k: 20.0,
        float_clearance_m: 0.15e-3,
    };
    let free = check_bearing_thermal_expansion(&cast_iron_hot_shaft);
    assert!(free.is_ok());
    if let Ok(r) = free {
        assert!(!r.thermal_lockup);
        assert!(r.passed);
        assert!(r.clearance_margin_m > 0.0);
    }
}

#[test]
fn shaft_fatigue_goodman_and_asme_elliptic() {
    let input = ShaftFatigueInput {
        diameter_m: 0.032,
        ultimate_strength_pa: 750.0e6,
        yield_strength_pa: 520.0e6,
        endurance_limit_base_pa: None,
        marin: MarinFactors {
            ka_surface: 0.82,
            kb_size: 0.86,
            kc_load: 1.0,
            kd_temp: 1.0,
            ke_reliability: 0.897,
        },
        kt_bending: 2.14,
        kt_torsion: 3.0,
        q_bending: 0.78,
        q_torsion: 0.82,
        moment_alt_nm: 120.0,
        moment_mean_nm: 0.0,
        torque_alt_nm: 0.0,
        torque_mean_nm: 180.0,
        required_safety_factor: 1.5,
    };
    let res = check_shaft_fatigue_goodman(&input);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert!((r.kf_bending - (1.0 + 0.78 * 1.14)).abs() < 1e-12);
        assert!((r.kf_torsion - (1.0 + 0.82 * 2.0)).abs() < 1e-12);
        assert!(r.asme_elliptic_safety_factor > r.goodman_safety_factor);
        assert!(r.goodman_safety_factor > 1.5);
        assert!(r.passed);
    }

    let overloaded = ShaftFatigueInput { moment_alt_nm: 380.0, ..input };
    let res_fail = check_shaft_fatigue_goodman(&overloaded);
    assert!(res_fail.is_ok());
    if let Ok(r) = res_fail {
        assert!(!r.passed);
    }
}

#[test]
fn euler_johnson_buckling_regimes_and_continuity() {
    let d = 0.025_f64;
    let area = 0.25 * PI * d * d;
    let inertia = PI * d.powi(4) / 64.0;
    let modulus = 200.0e9;
    let s_y = 350.0e6;

    let short_col = ColumnBucklingInput {
        length_m: 0.40,
        area_m2: area,
        min_inertia_m4: inertia,
        elastic_modulus_pa: modulus,
        yield_strength_pa: s_y,
        end_fixity: EndFixity::FixedFixed,
        compressive_load_n: 50_000.0,
        required_safety_factor: 2.0,
    };
    let j = check_euler_johnson_buckling(&short_col);
    assert!(j.is_ok());
    if let Ok(r) = j {
        assert_eq!(r.regime, BucklingRegime::JohnsonParabolic);
        assert!(r.slenderness_ratio < r.critical_slenderness_ratio);
        assert!(r.passed);
    }

    let long_col = ColumnBucklingInput {
        length_m: 1.0,
        end_fixity: EndFixity::FixedFree,
        compressive_load_n: 5_000.0,
        ..short_col
    };
    let e = check_euler_johnson_buckling(&long_col);
    assert!(e.is_ok());
    if let Ok(r) = e {
        assert_eq!(r.regime, BucklingRegime::EulerHyperbolic);
        assert!(r.slenderness_ratio >= r.critical_slenderness_ratio);
        assert!(!r.passed);
    }

    let sr_crit = (2.0 * PI * PI * modulus / s_y).sqrt();
    let k_radius = (inertia / area).sqrt();
    let crit_len = sr_crit * k_radius;
    let just_below = ColumnBucklingInput {
        length_m: crit_len * 0.9999,
        end_fixity: EndFixity::PinnedPinned,
        ..short_col
    };
    let just_above = ColumnBucklingInput {
        length_m: crit_len * 1.0001,
        end_fixity: EndFixity::PinnedPinned,
        ..short_col
    };
    if let (Ok(rb), Ok(ra)) = (
        check_euler_johnson_buckling(&just_below),
        check_euler_johnson_buckling(&just_above),
    ) {
        assert_eq!(rb.regime, BucklingRegime::JohnsonParabolic);
        assert_eq!(ra.regime, BucklingRegime::EulerHyperbolic);
        assert!((rb.critical_stress_pa - 0.5 * s_y).abs() < 1.0e6);
        assert!((ra.critical_stress_pa - 0.5 * s_y).abs() < 1.0e6);
    }
}

#[test]
fn interference_fit_lame_pressure_torque_and_shrink_temp() {
    let input = InterferenceFitInput {
        nominal_diameter_m: 0.040,
        shaft_inner_diameter_m: 0.0,
        hub_outer_diameter_m: 0.080,
        fit_length_m: 0.050,
        radial_interference_m: 0.025e-3,
        shaft_modulus_pa: 205.0e9,
        shaft_poisson: 0.29,
        hub_modulus_pa: 205.0e9,
        hub_poisson: 0.29,
        hub_yield_strength_pa: 450.0e6,
        friction_coeff: 0.15,
        hub_cte_per_k: STEEL_CTE_PER_K,
        assembly_clearance_m: 0.020e-3,
    };
    let res = check_interference_fit(&input);
    assert!(res.is_ok());
    if let Ok(r) = res {
        let expected_p = 205.0e9 * 0.025e-3 / (2.0 * 0.020) * (1.0 - (0.040_f64 / 0.080).powi(2));
        assert!((r.contact_pressure_pa - expected_p).abs() < 1.0e5);
        let expected_t = 0.5 * PI * 0.15 * r.contact_pressure_pa * 0.040 * 0.040 * 0.050;
        assert!((r.torque_capacity_nm - expected_t).abs() < 1e-9);
        assert!(r.hub_hoop_stress_pa > r.contact_pressure_pa);
        assert!(r.shaft_hoop_stress_pa < 0.0);
        let expected_dt = (0.025e-3 + 0.020e-3) / (0.020 * STEEL_CTE_PER_K);
        assert!((r.delta_t_shrink_k - expected_dt).abs() < 1e-9);
        assert!(r.passed);
    }

    let invalid = InterferenceFitInput { hub_outer_diameter_m: 0.030, ..input };
    assert!(check_interference_fit(&invalid).is_err());

    let degenerate = InterferenceFitInput {
        nominal_diameter_m: 1.0,
        hub_outer_diameter_m: 1.0 + 1e-16,
        ..input
    };
    assert!(check_interference_fit(&degenerate).is_err());
}

#[test]
fn dfm_rejects_underflow_and_non_finite_thermal_overflow() {
    let tiny_marin = MarinFactors {
        ka_surface: 1e-80,
        kb_size: 1e-80,
        kc_load: 1e-80,
        kd_temp: 1e-80,
        ke_reliability: 1e-80,
    };
    let fatigue_in = ShaftFatigueInput {
        diameter_m: 0.030,
        ultimate_strength_pa: 600.0e6,
        yield_strength_pa: 400.0e6,
        endurance_limit_base_pa: None,
        marin: tiny_marin,
        kt_bending: 1.5,
        kt_torsion: 1.2,
        q_bending: 0.8,
        q_torsion: 0.8,
        moment_alt_nm: 50.0,
        moment_mean_nm: 10.0,
        torque_alt_nm: 0.0,
        torque_mean_nm: 80.0,
        required_safety_factor: 1.5,
    };
    assert!(check_shaft_fatigue_goodman(&fatigue_in).is_err());

    let thermal_in = BearingThermalInput {
        shaft_span_m: 1.0e300,
        shaft_cte_per_k: STEEL_CTE_PER_K,
        housing_cte_per_k: ALUMINUM_CTE_PER_K,
        delta_t_k: 1.0e20,
        delta_t_shaft_k: 0.0,
        float_clearance_m: 0.0,
    };
    assert!(check_bearing_thermal_expansion(&thermal_in).is_err());
}
