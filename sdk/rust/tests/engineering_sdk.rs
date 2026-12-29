use arc_sdk::engineering::{
    BearingThermalInput, BucklingRegime, CalcChapter, CalcCheck, CalcEquation, CalcTable,
    CalculationBook, ColumnBucklingInput, DossierBomRow, EndFixity, HousingMaterial,
    InterferenceFitInput, IsoSeries, MarinFactors, ParentMaterial, ShaftFatigueInput, SnapMode,
    StackContrib, StackupSpec, ThreadEngagementInput, analyze_stackup,
    check_bearing_thermal_expansion, check_euler_johnson_buckling, check_interference_fit,
    check_shaft_fatigue_goodman, check_thread_engagement, emit_dossier_pair, emit_latex_dossier,
    emit_typst_dossier, evaluate_all_corners, iso286_fit, pareto_front, snap_all_iso_preferred,
    snap_iso_preferred, stackup_from_iso_fit, verify_iso286_clearance,
};

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

#[test]
fn end_to_end_engineering_sdk_workflow() -> Result<(), String> {
    let nominal_mm = snap_iso_preferred(19.6, IsoSeries::R10, SnapMode::Nearest);
    ensure((nominal_mm - 20.0).abs() < 1e-12, "expected R10 snap to 20.0 mm")?;
    let snapped_batch = snap_all_iso_preferred(&[1.9, 19.6], IsoSeries::R10, SnapMode::Up);
    ensure(snapped_batch.len() == 2, "expected two snapped values")?;

    let fit = iso286_fit(nominal_mm, "H7", "g6")
        .map_err(|err| format!("iso286_fit failed: {err}"))?;
    let (verified_fit, corner_verdict) = verify_iso286_clearance(nominal_mm, "H7", "g6", 0.005, 0.050)
        .map_err(|err| format!("verify_iso286_clearance failed: {err}"))?;
    ensure(verified_fit == fit, "fit mismatch")?;
    ensure(corner_verdict.passed, "H7/g6 corner verdict should pass")?;
    ensure(corner_verdict.corners_evaluated == 4, "expected 4 corners")?;

    let direct_corners = evaluate_all_corners(&[fit.hole.clone(), fit.shaft.clone()], 0.005, 0.050, |xs| {
        xs.first().copied().unwrap_or(0.0) - xs.get(1).copied().unwrap_or(0.0)
    })
    .map_err(|err| format!("evaluate_all_corners failed: {err}"))?;
    ensure(direct_corners == corner_verdict, "direct corner verdict mismatch")?;

    let fit_stack = stackup_from_iso_fit(&fit, 0.0, 0.050, 3.0)
        .map_err(|err| format!("stackup_from_iso_fit failed: {err}"))?;
    ensure(fit_stack.wc_pass && fit_stack.rss_pass, "expected H7/g6 stackup pass")?;
    ensure(fit_stack.cpk > 0.5, "expected positive Cpk for clearance stackup")?;

    let stack_spec = StackupSpec {
        target_min: 59.76,
        target_max: 60.24,
        contribs: vec![
            StackContrib {
                name: "housing_a".to_owned(),
                nominal: 10.0,
                tol_plus: 0.1,
                tol_minus: 0.1,
                sensitivity: 1.0,
                sigma_level: 3.0,
            },
            StackContrib {
                name: "spacer_b".to_owned(),
                nominal: 20.0,
                tol_plus: 0.1,
                tol_minus: 0.1,
                sensitivity: 1.0,
                sigma_level: 3.0,
            },
            StackContrib {
                name: "sleeve_c".to_owned(),
                nominal: 30.0,
                tol_plus: 0.1,
                tol_minus: 0.1,
                sensitivity: 1.0,
                sigma_level: 3.0,
            },
        ],
    };
    let stack = analyze_stackup(&stack_spec)
        .map_err(|err| format!("analyze_stackup failed: {err}"))?;
    ensure(!stack.wc_pass && stack.rss_pass, "expected RSS pass with WC fail")?;
    ensure(stack.cpk >= 1.33, "expected capable Cpk >= 1.33")?;

    let frontier = pareto_front(&[vec![1.2, 4.0], vec![2.0, 2.5], vec![3.0, 3.5], vec![4.0, 1.0]]);
    ensure(frontier == vec![0, 1, 3], "unexpected Pareto frontier indices")?;

    let thread = check_thread_engagement(&ThreadEngagementInput {
        nominal_diameter_m: 0.010,
        pitch_m: 0.0015,
        engagement_length_m: 0.022,
        bolt_proof_strength_pa: 600.0e6,
        parent_material: ParentMaterial::Aluminum,
        parent_shear_strength_pa: ParentMaterial::Aluminum.typical_shear_strength_pa(),
        axial_load_n: 18_000.0,
        required_safety_factor: 1.5,
    })
    .map_err(|err| format!("check_thread_engagement failed: {err}"))?;
    ensure(thread.passed, "thread engagement check should pass")?;

    let thermal = check_bearing_thermal_expansion(&BearingThermalInput {
        shaft_span_m: 0.45,
        shaft_cte_per_k: HousingMaterial::Steel.cte_per_k(),
        housing_cte_per_k: HousingMaterial::Aluminum.cte_per_k(),
        delta_t_k: 45.0,
        delta_t_shaft_k: 15.0,
        float_clearance_m: 0.0005,
    })
    .map_err(|err| format!("check_bearing_thermal_expansion failed: {err}"))?;
    ensure(thermal.passed && !thermal.thermal_lockup, "bearing thermal check should pass")?;

    let fatigue = check_shaft_fatigue_goodman(&ShaftFatigueInput {
        diameter_m: 0.030,
        ultimate_strength_pa: 700.0e6,
        yield_strength_pa: 490.0e6,
        endurance_limit_base_pa: None,
        marin: MarinFactors {
            ka_surface: 0.85,
            kb_size: 0.87,
            kc_load: 1.0,
            kd_temp: 1.0,
            ke_reliability: 0.897,
        },
        kt_bending: 1.6,
        kt_torsion: 1.4,
        q_bending: 0.8,
        q_torsion: 0.85,
        moment_alt_nm: 80.0,
        moment_mean_nm: 20.0,
        torque_alt_nm: 10.0,
        torque_mean_nm: 150.0,
        required_safety_factor: 1.5,
    })
    .map_err(|err| format!("check_shaft_fatigue_goodman failed: {err}"))?;
    ensure(fatigue.passed, "shaft fatigue check should pass")?;

    let buckling = check_euler_johnson_buckling(&ColumnBucklingInput {
        length_m: 0.8,
        area_m2: 4.0e-4,
        min_inertia_m4: 1.2e-8,
        elastic_modulus_pa: 210.0e9,
        yield_strength_pa: 355.0e6,
        end_fixity: EndFixity::PinnedPinned,
        compressive_load_n: 8_000.0,
        required_safety_factor: 2.0,
    })
    .map_err(|err| format!("check_euler_johnson_buckling failed: {err}"))?;
    ensure(
        buckling.passed && buckling.regime == BucklingRegime::EulerHyperbolic,
        "expected passing Euler buckling regime",
    )?;

    let press_fit = check_interference_fit(&InterferenceFitInput {
        nominal_diameter_m: 0.040,
        shaft_inner_diameter_m: 0.0,
        hub_outer_diameter_m: 0.080,
        fit_length_m: 0.045,
        radial_interference_m: 0.000018,
        shaft_modulus_pa: 210.0e9,
        shaft_poisson: 0.3,
        hub_modulus_pa: 210.0e9,
        hub_poisson: 0.3,
        hub_yield_strength_pa: 355.0e6,
        friction_coeff: 0.15,
        hub_cte_per_k: HousingMaterial::Steel.cte_per_k(),
        assembly_clearance_m: 0.000025,
    })
    .map_err(|err| format!("check_interference_fit failed: {err}"))?;
    ensure(press_fit.passed, "interference fit check should pass")?;

    let book = CalculationBook {
        title: "Rotor Bearing Cartridge Verification".to_owned(),
        document_id: "ARC-CALC-001".to_owned(),
        revision: "A".to_owned(),
        standard_profile: "ISO 286-2:2010".to_owned(),
        author_org: "Archee Engineering".to_owned(),
        decimal_comma: false,
        chapters: vec![CalcChapter {
            heading: "Fits, Stack-up and DFM Checks".to_owned(),
            summary: "Automated SDK verification dossier.".to_owned(),
            equations: vec![CalcEquation {
                name: "Minimum ISO H7/g6 clearance".to_owned(),
                latex_expr: "c_{\\min} = D_{\\min} - d_{\\max}".to_owned(),
                typst_expr: "c_min = D_min - d_max".to_owned(),
                value_display: format!("{:.3}", corner_verdict.worst_min),
                unit: "mm".to_owned(),
                norm_ref: Some("ISO 286-2:2010#Table-1".to_owned()),
            }],
            tables: vec![CalcTable {
                caption: "Pareto candidates".to_owned(),
                headers: vec!["Index".to_owned(), "Selected".to_owned()],
                rows: frontier
                    .iter()
                    .map(|idx| vec![idx.to_string(), "yes".to_owned()])
                    .collect(),
            }],
            checks: vec![
                CalcCheck {
                    id: "CHK-01".to_owned(),
                    description: "ISO H7/g6 corner clearance".to_owned(),
                    actual_display: format!("{:.3} mm", corner_verdict.worst_min),
                    limit_display: "0.005 mm".to_owned(),
                    margin_pct: corner_verdict.margin * 100.0,
                    pass: corner_verdict.passed,
                    norm_ref: Some("ISO 286-2:2010".to_owned()),
                },
                CalcCheck {
                    id: "CHK-02".to_owned(),
                    description: "Stack-up Cpk".to_owned(),
                    actual_display: format!("{:.2}", stack.cpk),
                    limit_display: "1.33".to_owned(),
                    margin_pct: ((stack.cpk - 1.33) / 1.33) * 100.0,
                    pass: stack.cpk >= 1.33,
                    norm_ref: None,
                },
                CalcCheck {
                    id: "CHK-03".to_owned(),
                    description: "M10 thread engagement in aluminum".to_owned(),
                    actual_display: format!("{:.2}", thread.shear_safety_factor),
                    limit_display: "1.50".to_owned(),
                    margin_pct: ((thread.shear_safety_factor - 1.5) / 1.5) * 100.0,
                    pass: thread.passed,
                    norm_ref: None,
                },
                CalcCheck {
                    id: "CHK-04".to_owned(),
                    description: "Bearing thermal clearance margin".to_owned(),
                    actual_display: format!("{:.3} mm", thermal.clearance_margin_m * 1e3),
                    limit_display: "0.000 mm".to_owned(),
                    margin_pct: thermal.clearance_margin_m * 1e5,
                    pass: thermal.passed,
                    norm_ref: None,
                },
            ],
        }],
        scope_disclosures: vec!["Acoustic NVH not evaluated".to_owned()],
        bom_rows: vec![DossierBomRow {
            item_no: 1,
            code: "SH-20".to_owned(),
            name: "Main Shaft".to_owned(),
            qty: 1,
            material: "42CrMo4".to_owned(),
            mass_kg: 1.45,
        }],
    };

    let typst = emit_typst_dossier(&book).map_err(|err| format!("typst dossier failed: {err}"))?;
    let latex = emit_latex_dossier(&book).map_err(|err| format!("latex dossier failed: {err}"))?;
    let pair = emit_dossier_pair(&book).map_err(|err| format!("dossier pair failed: {err}"))?;
    ensure(pair.typst == typst && pair.latex == latex, "dossier pair mismatch")?;
    ensure(typst.contains("Rotor Bearing Cartridge Verification"), "typst missing title")?;
    ensure(typst.contains("CHK-01") && typst.contains("4 \\/ 4"), "typst missing check summary")?;
    ensure(latex.contains("\\begin{document}") && latex.contains("\\end{document}"), "latex envelope missing")?;
    ensure(latex.contains("CHK-04") && latex.contains("4/4"), "latex missing check summary")?;

    Ok(())
}

#[test]
fn engineering_sdk_reports_invalid_inputs() -> Result<(), String> {
    ensure(iso286_fit(20.0, "Z9", "g6").is_err(), "unknown fit class must fail")?;
    let empty_book = CalculationBook {
        title: "   ".to_owned(),
        document_id: "DOC".to_owned(),
        revision: "0".to_owned(),
        standard_profile: "ISO".to_owned(),
        author_org: "Arc".to_owned(),
        decimal_comma: false,
        chapters: Vec::new(),
        scope_disclosures: Vec::new(),
        bom_rows: Vec::new(),
    };
    ensure(emit_dossier_pair(&empty_book).is_err(), "empty title dossier must fail")?;
    Ok(())
}
