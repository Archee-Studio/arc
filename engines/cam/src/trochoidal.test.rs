use std::f64::consts::PI;

use super::{
    ChatterCheck, ChatterInput, MotionLimits, RadialLimit, ToolLifeInput, ToolMove, ToolSubstrate,
    TrochoidalError, TrochoidalSlotInput, WorkMaterial, check_chatter, estimate_cycle_time,
    estimate_tool_life, generate_trochoidal_slot, stability_lobes, stability_lobes_into,
    substrate_multiplier, taylor_constants,
};
use crate::geom::{Point2, Point3};

fn check_ok<T, E: std::fmt::Debug>(res: Result<T, E>) -> Option<T> {
    assert!(res.is_ok(), "unexpected err: {:?}", res.err());
    res.ok()
}

fn base_slot_input() -> TrochoidalSlotInput {
    TrochoidalSlotInput {
        slot_length_mm: 80.0,
        slot_width_mm: 24.0,
        cutter_diameter_mm: 12.0,
        radial_limit: RadialLimit::MaxEngagementDeg(45.0),
        axial_depth_mm: 18.0,
        z_cut_mm: -18.0,
        z_rapid_mm: 5.0,
        feed_per_tooth_mm: 0.08,
        cutting_speed_m_min: 220.0,
        flute_count: 4,
        max_chip_thinning_factor: 4.0,
        kc1_1_n_mm2: 750.0,
        kienzle_mc: 0.25,
    }
}

fn base_chatter_input() -> ChatterInput {
    ChatterInput {
        natural_freq_hz: 820.0,
        damping_ratio: 0.035,
        modal_stiffness_n_m: 1.8e7,
        flute_count: 4,
        k_t_pa: 6.5e8,
        k_r_ratio: 0.35,
        lobe_count: 8,
        samples_per_lobe: 512,
    }
}

fn check_in_slot(pt: Point3, length: f64, half_track: f64, tol: f64) {
    assert!(pt.x >= -tol && pt.x <= length + tol);
    assert!(pt.y >= -half_track - tol && pt.y <= half_track + tol);
}

#[test]
fn trochoidal_slot_bounds_engagement_and_power() {
    let input = base_slot_input();
    let Some(res) = check_ok(generate_trochoidal_slot(&input)) else {
        return;
    };
    let r_c = input.cutter_diameter_mm * 0.5;
    let half_track = (input.slot_width_mm - input.cutter_diameter_mm) * 0.5;
    let ae_limit = r_c * (1.0 - 45.0_f64.to_radians().cos());
    let tol = 1e-11;

    assert!(res.stepover_mm <= ae_limit + tol);
    assert!(res.max_engagement_deg <= 45.0 + 1e-10);
    assert!(res.loop_count >= 2);

    let expected_ctf = (input.cutter_diameter_mm / res.stepover_mm).sqrt();
    assert!((res.chip_thinning_factor - expected_ctf).abs() < 1e-12);
    assert!((res.effective_fz_mm - input.feed_per_tooth_mm * expected_ctf).abs() < 1e-12);

    let expected_rpm = 1000.0 * input.cutting_speed_m_min / (PI * input.cutter_diameter_mm);
    let expected_feed = expected_rpm * f64::from(input.flute_count) * res.effective_fz_mm;
    let expected_mrr = res.stepover_mm * input.axial_depth_mm * expected_feed / 1000.0;
    let expected_kc = input.kc1_1_n_mm2 * input.feed_per_tooth_mm.powf(-input.kienzle_mc);
    let expected_power = expected_mrr * expected_kc / 60_000.0;
    let expected_torque = expected_power * 1000.0 / (2.0 * PI * expected_rpm / 60.0);

    assert!((res.spindle_rpm - expected_rpm).abs() < 1e-10);
    assert!((res.feedrate_mm_min - expected_feed).abs() < 1e-10);
    assert!((res.mrr_cm3_min - expected_mrr).abs() < 1e-10);
    assert!((res.specific_cutting_force_n_mm2 - expected_kc).abs() < 1e-10);
    assert!((res.cutting_power_kw - expected_power).abs() < 1e-10);
    assert!((res.spindle_torque_nm - expected_torque).abs() < 1e-10);

    let (mut has_rapid, mut has_feed, mut has_cw, mut has_ccw) = (false, false, false, false);
    let mut cursor = res.start;
    for mv in &res.moves {
        match *mv {
            ToolMove::Rapid { to } => {
                has_rapid = true;
                check_in_slot(to, input.slot_length_mm, half_track, tol);
                cursor = to;
            }
            ToolMove::Feed { to, feed_mm_min } => {
                has_feed = true;
                assert!(feed_mm_min > 0.0);
                check_in_slot(to, input.slot_length_mm, half_track, tol);
                cursor = to;
            }
            ToolMove::ArcCw {
                to, center, radius, ..
            } => {
                has_cw = true;
                check_in_slot(to, input.slot_length_mm, half_track, tol);
                assert!((cursor.xy().distance(center) - radius).abs() < 1e-10);
                assert!((to.xy().distance(center) - radius).abs() < 1e-10);
                cursor = to;
            }
            ToolMove::ArcCcw {
                to, center, radius, ..
            } => {
                has_ccw = true;
                check_in_slot(to, input.slot_length_mm, half_track, tol);
                assert!((cursor.xy().distance(center) - radius).abs() < 1e-10);
                assert!((to.xy().distance(center) - radius).abs() < 1e-10);
                let apex_x = center.x + if cursor.y < 0.0 { radius } else { -radius };
                assert!(apex_x >= -tol && apex_x <= input.slot_length_mm + tol);
                cursor = to;
            }
        }
    }
    assert!(has_rapid && has_feed && has_cw && has_ccw);
}

#[test]
fn trochoidal_stepover_mode_and_thinning_cap() {
    let mut input = base_slot_input();
    input.radial_limit = RadialLimit::MaxStepoverMm(0.4);
    input.max_chip_thinning_factor = 3.0;
    let Some(res) = check_ok(generate_trochoidal_slot(&input)) else {
        return;
    };
    assert!(res.stepover_mm <= 0.4 + 1e-12);
    assert!((res.chip_thinning_factor - 3.0).abs() < 1e-12);
    assert!((res.effective_fz_mm - input.feed_per_tooth_mm * 3.0).abs() < 1e-12);
}

#[test]
fn trochoidal_rejects_invalid_geometry() {
    let mut narrow = base_slot_input();
    narrow.slot_width_mm = 10.0;
    assert!(matches!(
        generate_trochoidal_slot(&narrow),
        Err(TrochoidalError::SlotTooNarrow { .. })
    ));

    let mut short = base_slot_input();
    short.slot_length_mm = 8.0;
    assert!(matches!(
        generate_trochoidal_slot(&short),
        Err(TrochoidalError::SlotTooShort { .. })
    ));

    let mut zero_flute = base_slot_input();
    zero_flute.flute_count = 0;
    assert!(matches!(
        generate_trochoidal_slot(&zero_flute),
        Err(TrochoidalError::ZeroFlutes)
    ));

    let mut bad_angle = base_slot_input();
    bad_angle.radial_limit = RadialLimit::MaxEngagementDeg(195.0);
    assert!(matches!(
        generate_trochoidal_slot(&bad_angle),
        Err(TrochoidalError::InvalidEngagementAngle { .. })
    ));
}

#[test]
fn stability_lobes_exact_b_min_and_sweet_spot_gain() {
    let input = base_chatter_input();
    let Some(res) = check_ok(stability_lobes(&input)) else {
        return;
    };
    assert_eq!(res.points.len(), 8 * 512);

    let min_re_g = -1.0
        / (4.0 * input.modal_stiffness_n_m * input.damping_ratio * (1.0 + input.damping_ratio));
    let expected_b_min = -1.0 / (2.0 * input.k_t_pa * f64::from(input.flute_count) * min_re_g);

    assert!((res.min_re_g_m_n - min_re_g).abs() < 1e-12);
    assert!((res.analytical_b_min_m - expected_b_min).abs() < 1e-12);
    assert!((res.achieved_b_min_m - expected_b_min).abs() < 1e-9);

    let mut min_pt_depth = f64::INFINITY;
    for pt in &res.points {
        assert!(pt.spindle_rpm.is_finite() && pt.spindle_rpm > 0.0);
        assert!(pt.critical_depth_m.is_finite() && pt.critical_depth_m > 0.0);
        if pt.critical_depth_m < min_pt_depth {
            min_pt_depth = pt.critical_depth_m;
        }
    }
    assert!((min_pt_depth - expected_b_min).abs() < 1e-9);

    let target_k = 1.0;
    let sweet_rpm =
        60.0 * input.natural_freq_hz / (f64::from(input.flute_count) * (target_k + 1.0));
    let sweet_check = check_chatter(&res.points, sweet_rpm, expected_b_min * 0.5);
    let ChatterCheck::Stable {
        limit_depth_m: sweet_limit,
        margin_m,
    } = sweet_check
    else {
        assert!(matches!(sweet_check, ChatterCheck::Stable { .. }));
        return;
    };
    assert!(margin_m > 0.0);
    assert!(sweet_limit > 2.0 * expected_b_min);

    let risk = check_chatter(&res.points, sweet_rpm, sweet_limit * 1.25);
    assert!(matches!(risk, ChatterCheck::ChatterRisk { .. }));
}

#[test]
fn stability_lobes_into_matches_allocating_api() {
    let input = ChatterInput {
        lobe_count: 4,
        samples_per_lobe: 64,
        ..base_chatter_input()
    };
    let Some(direct) = check_ok(stability_lobes(&input)) else {
        return;
    };
    let n = 64;
    let (mut ratios, mut re_gs, mut b_lims, mut eps_buf) =
        (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut out = Vec::with_capacity(4 * n);
    let Some(reused) = check_ok(stability_lobes_into(
        &input,
        &mut ratios,
        &mut re_gs,
        &mut b_lims,
        &mut eps_buf,
        &mut out,
    )) else {
        return;
    };
    assert!((reused.achieved_b_min_m - direct.achieved_b_min_m).abs() < 1e-15);
    assert_eq!(out.len(), direct.points.len());
    for (a, b) in out.iter().zip(direct.points.iter()) {
        assert_eq!(a.lobe, b.lobe);
        assert!((a.spindle_rpm - b.spindle_rpm).abs() < 1e-15);
        assert!((a.critical_depth_m - b.critical_depth_m).abs() < 1e-15);
    }
}

#[test]
fn taylor_tool_life_monotonic_and_exact() {
    let materials = [
        WorkMaterial::Aluminum6061T6,
        WorkMaterial::Steel4140,
        WorkMaterial::Stainless304,
        WorkMaterial::TitaniumTi6Al4V,
    ];
    for mat in materials {
        let tc = taylor_constants(mat);
        let base = ToolLifeInput {
            material: mat,
            substrate: ToolSubstrate::Hss,
            cutting_speed_m_min: 40.0,
            feed_per_tooth_mm: 0.1,
            axial_depth_mm: 2.0,
        };
        let Some(t_low_v) = check_ok(estimate_tool_life(&base)) else {
            return;
        };
        let expected = tc.c * substrate_multiplier(ToolSubstrate::Hss)
            / (40.0_f64.powf(tc.alpha) * 0.1_f64.powf(tc.beta) * 2.0_f64.powf(tc.gamma));
        assert!((t_low_v - expected).abs() < 1e-10);

        let Some(t_mid_v) = check_ok(estimate_tool_life(&ToolLifeInput {
            cutting_speed_m_min: 60.0,
            ..base
        })) else {
            return;
        };
        let Some(t_high_v) = check_ok(estimate_tool_life(&ToolLifeInput {
            cutting_speed_m_min: 90.0,
            ..base
        })) else {
            return;
        };
        assert!(t_low_v > t_mid_v && t_mid_v > t_high_v);

        let Some(t_uncoated) = check_ok(estimate_tool_life(&ToolLifeInput {
            substrate: ToolSubstrate::UncoatedCarbide,
            ..base
        })) else {
            return;
        };
        let Some(t_coated) = check_ok(estimate_tool_life(&ToolLifeInput {
            substrate: ToolSubstrate::CoatedCarbide,
            ..base
        })) else {
            return;
        };
        assert!(t_coated > t_uncoated && t_uncoated > t_low_v);
    }
}

#[test]
fn cycle_time_triangular_trapezoidal_and_arc_exact() {
    let limits = MotionLimits {
        max_accel_mm_s2: 1000.0,
        rapid_speed_mm_min: 12_000.0,
        tool_change_time_s: 3.5,
    };
    let start = Point3::new(0.0, 0.0, 0.0);

    let trap_move = [ToolMove::Feed {
        to: Point3::new(100.0, 0.0, 0.0),
        feed_mm_min: 6000.0,
    }];
    let Some(trap) = check_ok(estimate_cycle_time(&trap_move, start, &limits, 60.0)) else {
        return;
    };
    let (v, a) = (100.0, 1000.0);
    let expected_trap_s = 100.0 / v + v / a;
    assert!((trap.cutting_time_s - expected_trap_s).abs() < 1e-10);
    assert!(trap.rapid_time_s < 1e-12);
    assert!((trap.total_time_s - (expected_trap_s + 3.5)).abs() < 1e-10);
    assert!(trap.air_cut_ratio < 1e-12);
    assert!((trap.tool_wear_fraction - (expected_trap_s / 60.0) / 60.0).abs() < 1e-12);

    let tri_move = [ToolMove::Feed {
        to: Point3::new(4.0, 0.0, 0.0),
        feed_mm_min: 6000.0,
    }];
    let Some(tri) = check_ok(estimate_cycle_time(&tri_move, start, &limits, 60.0)) else {
        return;
    };
    assert!((tri.cutting_time_s - 2.0 * (4.0_f64 / a).sqrt()).abs() < 1e-10);

    let semi_arc = [ToolMove::ArcCcw {
        to: Point3::new(20.0, 0.0, 0.0),
        center: Point2::new(10.0, 0.0),
        radius: 10.0,
        feed_mm_min: 6000.0,
    }];
    let Some(arc_res) = check_ok(estimate_cycle_time(&semi_arc, start, &limits, 60.0)) else {
        return;
    };
    let arc_len = 10.0 * PI;
    assert!((arc_res.cutting_length_mm - arc_len).abs() < 1e-10);
    assert!((arc_res.cutting_time_s - (arc_len / v + v / a)).abs() < 1e-10);

    let Some(slot) = check_ok(generate_trochoidal_slot(&base_slot_input())) else {
        return;
    };
    let Some(life) = check_ok(estimate_tool_life(&ToolLifeInput {
        material: WorkMaterial::Aluminum6061T6,
        substrate: ToolSubstrate::CoatedCarbide,
        cutting_speed_m_min: 220.0,
        feed_per_tooth_mm: 0.08,
        axial_depth_mm: 18.0,
    })) else {
        return;
    };
    let Some(cycle) = check_ok(estimate_cycle_time(&slot.moves, slot.start, &limits, life)) else {
        return;
    };
    assert!(cycle.cutting_time_s > 0.0);
    assert!(cycle.rapid_time_s > 0.0);
    assert!(cycle.air_cut_ratio > 0.0 && cycle.air_cut_ratio < 1.0);
    assert!(cycle.tool_wear_fraction > 0.0 && cycle.tool_wear_fraction < 1.0);
}
