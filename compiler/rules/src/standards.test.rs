use core::f64::consts::PI;

use super::{
    ArmPose, ArmStage, CheckStatus, ContactRegime, ContributorKind, FastenerJointInput,
    KhBetaInput, MeshStageInput, NeedleLifeInput, arm_compliance_rollup, iso281_needle_life,
    iso1328_backlash_stack, iso1328_stage_backlash, iso6336_kh_beta, sweep_standards_corners,
    vdi2230_joint_check,
};

fn close_eq(actual: f64, expected: f64, tol: f64) -> Result<(), String> {
    let diff = (actual - expected).abs();
    if diff <= tol {
        Ok(())
    } else {
        Err(format!(
            "expected {expected:.15}, got {actual:.15} (diff {diff:.3e} > {tol:.3e})"
        ))
    }
}

fn must_eq<T: PartialEq + core::fmt::Debug>(actual: T, expected: T) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {actual:?}"))
    }
}

#[test]
fn iso6336_transition_continuity_and_crowning() -> Result<(), String> {
    let eps = 1e-9;
    let base = KhBetaInput {
        face_width_mm: 20.0,
        tangential_load_n: 2000.0,
        mesh_stiffness_n_per_mm_um: 20.0,
        elastic_misalign_um: 10.0,
        manufacturing_misalign_um: 0.0,
        lead_crowning_um: 0.0,
        running_in_um: 0.0,
    };
    let r_exact = iso6336_kh_beta(&base).map_err(|err| err.to_string())?;
    let r_below = iso6336_kh_beta(&KhBetaInput {
        elastic_misalign_um: 10.0 - eps,
        ..base
    })
    .map_err(|err| err.to_string())?;
    let r_above = iso6336_kh_beta(&KhBetaInput {
        elastic_misalign_um: 10.0 + eps,
        ..base
    })
    .map_err(|err| err.to_string())?;
    must_eq(r_exact.regime, ContactRegime::FullWidth)?;
    must_eq(r_below.regime, ContactRegime::FullWidth)?;
    must_eq(r_above.regime, ContactRegime::PartialWidth)?;
    close_eq(r_exact.kh_beta, 2.0, 1e-12)?;
    close_eq(r_below.kh_beta, r_above.kh_beta, 1e-9)?;
    let r_crowned = iso6336_kh_beta(&KhBetaInput {
        lead_crowning_um: 4.0,
        ..base
    })
    .map_err(|err| err.to_string())?;
    if r_crowned.kh_beta >= r_exact.kh_beta {
        return Err(format!(
            "crowning did not lower kh_beta: {} >= {}",
            r_crowned.kh_beta, r_exact.kh_beta
        ));
    }
    close_eq(r_crowned.kh_beta, 1.6, 1e-12)
}

#[test]
fn iso1328_backlash_conversion_and_rss_bound() -> Result<(), String> {
    let exact_stage = MeshStageInput {
        pitch_radius_mm: 50.0,
        center_distance_mm: 100.0,
        pressure_angle_rad: 20.0_f64.to_radians(),
        downstream_ratio: 1.0,
        delta_a_min_mm: 0.0,
        delta_a_max_mm: 0.0,
        e_sn_upper_mm: -0.05,
        e_si_lower_mm: -0.05,
        radial_runout_mm: 0.0,
        delta_temp_c: 0.0,
        alpha_casing_per_c: 23.0e-6,
        alpha_wheel_per_c: 11.5e-6,
    };
    let single = iso1328_stage_backlash(&exact_stage).map_err(|err| err.to_string())?;
    let expected_arcmin = (0.05 / 50.0) * (180.0 / PI) * 60.0;
    close_eq(single.j_t_min_mm, 0.05, 1e-12)?;
    close_eq(single.j_t_max_mm, 0.05, 1e-12)?;
    close_eq(single.j_t_rss_mm, 0.05, 1e-12)?;
    close_eq(single.output_arcmin_max, expected_arcmin, 1e-12)?;
    let stage1 = MeshStageInput {
        pitch_radius_mm: 30.0,
        center_distance_mm: 60.0,
        downstream_ratio: 4.0,
        delta_a_min_mm: -0.02,
        delta_a_max_mm: 0.03,
        e_sn_upper_mm: -0.02,
        e_si_lower_mm: -0.07,
        radial_runout_mm: 0.025,
        delta_temp_c: 40.0,
        ..exact_stage
    };
    let stage2 = MeshStageInput {
        pitch_radius_mm: 60.0,
        center_distance_mm: 120.0,
        downstream_ratio: 1.0,
        delta_a_min_mm: -0.03,
        delta_a_max_mm: 0.04,
        e_sn_upper_mm: -0.03,
        e_si_lower_mm: -0.09,
        radial_runout_mm: 0.03,
        delta_temp_c: 40.0,
        ..exact_stage
    };
    let stack =
        iso1328_backlash_stack(&[stage1, stage2], Some(25.0)).map_err(|err| err.to_string())?;
    must_eq(stack.stage_count, 2)?;
    if stack.output_arcmin_rss > stack.output_arcmin_max + 1e-12 {
        return Err("rss exceeded worst-case".to_owned());
    }
    if stack.output_arcmin_min > stack.output_arcmin_rss + 1e-12 {
        return Err("min exceeded rss".to_owned());
    }
    if stack.output_arcmin_max <= 0.0 {
        return Err("expected positive backlash".to_owned());
    }
    Ok(())
}

#[test]
fn vdi2230_slip_failure_and_preload_or_friction_recovery() -> Result<(), String> {
    let base = FastenerJointInput {
        min_preload_n: 8_000.0,
        tightening_factor: 1.4,
        embedding_loss_n: 800.0,
        axial_load_n: 1_500.0,
        shear_load_n: 2_500.0,
        friction_interface: 0.15,
        friction_thread: 0.14,
        fastener_compliance_mm_per_n: 4.5e-6,
        plate_compliance_mm_per_n: 1.2e-6,
        stress_area_mm2: 58.0,
        pitch_diameter_mm: 9.026,
        thread_pitch_mm: 1.5,
        head_contact_area_mm2: 120.0,
        yield_strength_mpa: 640.0,
        limit_pressure_mpa: 500.0,
        interface_count: 1.0,
    };
    let failed = vdi2230_joint_check(&base).map_err(|err| err.to_string())?;
    if failed.phi_k <= 0.0 || failed.phi_k >= 1.0 {
        return Err(format!("phi_k out of (0,1): {}", failed.phi_k));
    }
    if failed.sf_slip >= 1.0 {
        return Err(format!("expected slip failure, got {}", failed.sf_slip));
    }
    must_eq(failed.status, CheckStatus::Fail)?;

    let pass_preload = vdi2230_joint_check(&FastenerJointInput {
        min_preload_n: 20_000.0,
        ..base
    })
    .map_err(|err| err.to_string())?;
    if pass_preload.sf_slip < 1.0 {
        return Err("higher preload should pass slip".to_owned());
    }
    must_eq(pass_preload.status, CheckStatus::Pass)?;

    let pass_mu = vdi2230_joint_check(&FastenerJointInput {
        friction_interface: 0.45,
        ..base
    })
    .map_err(|err| err.to_string())?;
    if pass_mu.sf_slip < 1.0 {
        return Err("higher friction should pass slip".to_owned());
    }
    must_eq(pass_mu.status, CheckStatus::Pass)
}

#[test]
fn iso281_needle_line_contact_scaling_and_planet_speed() -> Result<(), String> {
    let base = NeedleLifeInput {
        dynamic_rating_c_n: 14_500.0,
        radial_load_n: 2_200.0,
        axial_load_n: 0.0,
        x_factor: 1.0,
        y_factor: 0.0,
        inner_rpm: 1_800.0,
        carrier_rpm: 300.0,
        operating_viscosity_cst: 46.0,
        reference_viscosity_cst: 23.0,
        contamination_ec: 0.6,
        fatigue_limit_cu_n: 1_800.0,
        reliability_a1: 1.0,
        target_life_hours: 1_000.0,
    };
    let doubled = NeedleLifeInput {
        radial_load_n: 4_400.0,
        ..base
    };
    let r1 = iso281_needle_life(&base).map_err(|err| err.to_string())?;
    let r2 = iso281_needle_life(&doubled).map_err(|err| err.to_string())?;
    close_eq(r1.relative_rpm, 1_500.0, 1e-12)?;
    close_eq(r1.kappa, 2.0, 1e-12)?;
    close_eq(
        r1.l10h_hours / r2.l10h_hours,
        2.0_f64.powf(10.0 / 3.0),
        1e-9,
    )?;
    if r1.a_iso < 0.1 || r1.a_iso > 50.0 {
        return Err(format!("a_iso out of bounds: {}", r1.a_iso));
    }
    if r1.l_nmh_hours <= 0.0 {
        return Err("expected positive l_nmh".to_owned());
    }
    must_eq(r1.status, CheckStatus::Pass)
}

#[test]
fn arm_compliance_catches_worst_pose_sag_and_governing_stage() -> Result<(), String> {
    let stages = [
        ArmStage {
            stage_id: 1,
            link_length_mm: 450.0,
            modulus_mpa: 69_000.0,
            inertia_mm4: 1_200_000.0,
            torsional_stiffness_nm_per_rad: 28_000.0,
            backlash_arcmin: 1.5,
        },
        ArmStage {
            stage_id: 2,
            link_length_mm: 400.0,
            modulus_mpa: 69_000.0,
            inertia_mm4: 800_000.0,
            torsional_stiffness_nm_per_rad: 18_000.0,
            backlash_arcmin: 1.2,
        },
        ArmStage {
            stage_id: 3,
            link_length_mm: 200.0,
            modulus_mpa: 69_000.0,
            inertia_mm4: 350_000.0,
            torsional_stiffness_nm_per_rad: 9_000.0,
            backlash_arcmin: 1.0,
        },
    ];
    let folded_arms = [350.0, 200.0, 100.0];
    let mid_arms = [700.0, 350.0, 150.0];
    let extended_arms = [1_000.0, 550.0, 180.0];
    let poses = [
        ArmPose {
            tip_load_n: 45.0,
            moment_arms_mm: &folded_arms,
        },
        ArmPose {
            tip_load_n: 45.0,
            moment_arms_mm: &mid_arms,
        },
        ArmPose {
            tip_load_n: 45.0,
            moment_arms_mm: &extended_arms,
        },
    ];
    let res = arm_compliance_rollup(&stages, &poses, 3.0).map_err(|err| err.to_string())?;
    must_eq(res.worst_pose_index, 2)?;
    must_eq(res.status, CheckStatus::Fail)?;
    if res.worst_tip_sag_mm <= 3.0 {
        return Err(format!(
            "expected sag > 3.0 mm, got {}",
            res.worst_tip_sag_mm
        ));
    }
    must_eq(res.governing_stage_id, 1)?;
    must_eq(res.governing_kind, ContributorKind::JointTorsion)
}

#[test]
fn sweep_standards_corners_runs_cleanly() -> Result<(), String> {
    let kh = KhBetaInput {
        face_width_mm: 18.0,
        tangential_load_n: 1_800.0,
        mesh_stiffness_n_per_mm_um: 19.0,
        elastic_misalign_um: 8.0,
        manufacturing_misalign_um: 4.0,
        lead_crowning_um: 3.0,
        running_in_um: 2.0,
    };
    let mesh = MeshStageInput {
        pitch_radius_mm: 40.0,
        center_distance_mm: 80.0,
        pressure_angle_rad: 20.0_f64.to_radians(),
        downstream_ratio: 1.0,
        delta_a_min_mm: -0.02,
        delta_a_max_mm: 0.03,
        e_sn_upper_mm: -0.02,
        e_si_lower_mm: -0.06,
        radial_runout_mm: 0.02,
        delta_temp_c: 35.0,
        alpha_casing_per_c: 23.0e-6,
        alpha_wheel_per_c: 11.5e-6,
    };
    let joint = FastenerJointInput {
        min_preload_n: 18_000.0,
        tightening_factor: 1.35,
        embedding_loss_n: 800.0,
        axial_load_n: 1_500.0,
        shear_load_n: 2_000.0,
        friction_interface: 0.25,
        friction_thread: 0.14,
        fastener_compliance_mm_per_n: 4.5e-6,
        plate_compliance_mm_per_n: 1.2e-6,
        stress_area_mm2: 58.0,
        pitch_diameter_mm: 9.026,
        thread_pitch_mm: 1.5,
        head_contact_area_mm2: 120.0,
        yield_strength_mpa: 640.0,
        limit_pressure_mpa: 500.0,
        interface_count: 1.0,
    };
    let needle = NeedleLifeInput {
        dynamic_rating_c_n: 14_500.0,
        radial_load_n: 2_200.0,
        axial_load_n: 0.0,
        x_factor: 1.0,
        y_factor: 0.0,
        inner_rpm: 1_800.0,
        carrier_rpm: 300.0,
        operating_viscosity_cst: 46.0,
        reference_viscosity_cst: 23.0,
        contamination_ec: 0.6,
        fatigue_limit_cu_n: 1_800.0,
        reliability_a1: 1.0,
        target_life_hours: 1_000.0,
    };
    let summary = sweep_standards_corners(512, &kh, &mesh, &joint, &needle, 3.0)
        .map_err(|err| err.to_string())?;
    must_eq(summary.evaluated, 512)?;
    if summary.max_kh_beta < 1.0 {
        return Err(format!(
            "expected kh_beta >= 1.0, got {}",
            summary.max_kh_beta
        ));
    }
    if summary.max_backlash_arcmin <= 0.0 {
        return Err("expected positive backlash".to_owned());
    }
    if summary.min_l_nmh_hours <= 0.0 {
        return Err("expected positive l_nmh".to_owned());
    }
    Ok(())
}
