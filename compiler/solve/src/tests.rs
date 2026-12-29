use core::f64::consts::PI;

use arc_air::{
    AirPacket, Digest, FORMAT_SEMVER, Phase, SectionCodec, SectionKind, SectionPayload,
    SolvedPhase, encode_air, parse_directory, read_hot_sections, verify_file_digest,
};
use arc_math::BlockKind;
use arc_units::Dims;

use crate::cluster_gcs::solve_decomposed_sketch;
use crate::sketch2d_gcs::{ParametricSketch2D, SketchConstraint, solve_parametric_sketch};
use crate::{
    EquationSystem, Gcs2D, SolveError, SolveExpr, Variable, decode_solved_vals, emit_solved_air,
    solve_system,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn turbopump_shaft_shear_1d_row_scaled_newton() -> TestResult {
    let torque_nm = 1_591.549_430_918_953_5_f64;
    let allowable_shear_pa = 65.0e6_f64;

    let mut sys = EquationSystem::new();
    sys.add_var("shaft_radius", Dims::LENGTH, 0.005, 0.1);
    let denom = SolveExpr::scalar(PI) * SolveExpr::var("shaft_radius").pow_int(3);
    let shear = SolveExpr::constant(2.0 * torque_nm, Dims::ENERGY) / denom;
    sys.add_eq(
        "shaft_shear_1d",
        shear,
        SolveExpr::constant(allowable_shear_pa, Dims::PRESSURE),
    );

    let solved = solve_system(&sys)?;
    let r = solved.value("shaft_radius").ok_or("missing shaft_radius")?;
    let expected_r = (2.0 * torque_nm / (PI * allowable_shear_pa)).powf(1.0 / 3.0);
    if (r - expected_r).abs() >= 1e-10 {
        return Err(format!("r {r} vs {expected_r}").into());
    }
    Ok(())
}

#[test]
fn turbopump_shaft_torque_shear_and_tip_speed_coupled_2x2() -> TestResult {
    let shaft_power_w = 5.0e6_f64;
    let allowable_shear_pa = 65.0e6_f64;
    let shaft_surface_speed_ms = 78.5_f64;

    let mut sys = EquationSystem::new();
    sys.add_var_with_guess("omega", Dims::FREQUENCY, 100.0, 10_000.0, 2_500.0);
    sys.add_var_with_guess("radius", Dims::LENGTH, 0.005, 0.1, 0.035);

    let tip_speed_lhs = SolveExpr::var("omega") * SolveExpr::var("radius");
    let tip_speed_rhs = SolveExpr::constant(shaft_surface_speed_ms, Dims::VELOCITY);
    sys.add_eq("tip_speed_limit", tip_speed_lhs, tip_speed_rhs);

    let shear_denom = SolveExpr::scalar(PI)
        * SolveExpr::var("omega")
        * SolveExpr::var("radius").pow_int(3);
    let shear_lhs = SolveExpr::constant(2.0 * shaft_power_w, Dims::POWER) / shear_denom;
    let shear_rhs = SolveExpr::constant(allowable_shear_pa, Dims::PRESSURE);
    sys.add_eq("shaft_shear_limit", shear_lhs, shear_rhs);

    let solved = solve_system(&sys)?;
    let block = solved.blocks.first().ok_or("expected one coupled block")?;
    if solved.blocks.len() != 1 || block.kind != BlockKind::Coupled || block.eq_names.len() != 2 {
        return Err(format!("unexpected blocks: {:?}", solved.blocks).into());
    }

    let omega = solved.value("omega").ok_or("missing omega")?;
    let radius = solved.value("radius").ok_or("missing radius")?;
    let expected_r =
        (2.0 * shaft_power_w / (PI * shaft_surface_speed_ms * allowable_shear_pa)).sqrt();
    let expected_omega = shaft_surface_speed_ms / expected_r;
    let tau = 2.0 * shaft_power_w / (PI * omega * radius.powi(3));

    if (radius - expected_r).abs() >= 1e-10
        || (omega - expected_omega).abs() >= 1e-6
        || (omega * radius - shaft_surface_speed_ms).abs() >= 1e-8
        || (tau - allowable_shear_pa).abs() / allowable_shear_pa >= 1e-9
    {
        return Err(format!("bad solution: r={radius}, omega={omega}, tau={tau}").into());
    }
    Ok(())
}

#[test]
fn pcb_voltage_divider_and_power_dissipation_blt_chain() -> TestResult {
    let v_in = 12.0_f64;
    let r1 = 10_000.0_f64;
    let r2 = 3_300.0_f64;

    let mut sys = EquationSystem::new();
    sys.add_var("i_div", Dims::CURRENT, 1e-6, 1.0);
    sys.add_var("v_out", Dims::VOLTAGE, 0.0, 12.0);
    sys.add_var("p_r1", Dims::POWER, 0.0, 1.0);
    sys.add_var("p_r2", Dims::POWER, 0.0, 1.0);
    sys.add_var("p_total", Dims::POWER, 0.0, 2.0);

    sys.add_eq(
        "kvl_loop",
        SolveExpr::var("i_div") * SolveExpr::constant(r1 + r2, Dims::RESISTANCE),
        SolveExpr::constant(v_in, Dims::VOLTAGE),
    );
    sys.add_eq(
        "v_out_tap",
        SolveExpr::var("v_out"),
        SolveExpr::var("i_div") * SolveExpr::constant(r2, Dims::RESISTANCE),
    );
    sys.add_eq(
        "r1_power",
        SolveExpr::var("p_r1"),
        SolveExpr::var("i_div").pow_int(2) * SolveExpr::constant(r1, Dims::RESISTANCE),
    );
    sys.add_eq(
        "r2_power",
        SolveExpr::var("p_r2"),
        SolveExpr::var("v_out") * SolveExpr::var("i_div"),
    );
    sys.add_eq(
        "power_sum",
        SolveExpr::var("p_total"),
        SolveExpr::var("p_r1") + SolveExpr::var("p_r2"),
    );

    let solved = solve_system(&sys)?;
    if solved.blocks.len() != 5 || !solved.blocks.iter().all(|b| b.kind == BlockKind::Scalar) {
        return Err(format!("expected 5 scalar blocks, got {:?}", solved.blocks).into());
    }

    let expected_i = v_in / (r1 + r2);
    let expected_v = expected_i * r2;
    let expected_p1 = expected_i * expected_i * r1;
    let expected_p2 = expected_v * expected_i;
    let expected_pt = v_in * expected_i;

    if (solved.value("i_div").ok_or("missing i_div")? - expected_i).abs() >= 1e-12
        || (solved.value("v_out").ok_or("missing v_out")? - expected_v).abs() >= 1e-10
        || (solved.value("p_r1").ok_or("missing p_r1")? - expected_p1).abs() >= 1e-12
        || (solved.value("p_r2").ok_or("missing p_r2")? - expected_p2).abs() >= 1e-12
        || (solved.value("p_total").ok_or("missing p_total")? - expected_pt).abs() >= 1e-12
    {
        return Err("PCB divider mismatch".into());
    }
    Ok(())
}

#[test]
fn flange_bolt_circle_and_rotor_center_gcs_placement() -> TestResult {
    let pcd_radius_mm = 60.0_f64;

    let mut gcs = Gcs2D::new();
    let center = gcs.add_point("rotor_center", 0.5, -0.5)?;
    let bolt_e = gcs.add_point("bolt_east", 55.0, 4.0)?;
    let bolt_n = gcs.add_point("bolt_north", -3.0, 52.0)?;
    let bolt_w = gcs.add_point("bolt_west", -58.0, -2.0)?;
    let dowel_mate = gcs.add_point("dowel_mate", 62.0, -3.0)?;

    gcs.fix(center, 0.0, 0.0)?;
    gcs.distance(center, bolt_e, pcd_radius_mm)?;
    gcs.horizontal(center, bolt_e)?;
    gcs.distance(center, bolt_n, pcd_radius_mm)?;
    gcs.vertical(center, bolt_n)?;
    gcs.distance(center, bolt_w, pcd_radius_mm)?;
    gcs.horizontal(center, bolt_w)?;
    gcs.coincident(bolt_e, dowel_mate)?;

    let sol = gcs.solve()?;
    let c = sol.point("rotor_center").ok_or("missing rotor_center")?;
    let e = sol.point("bolt_east").ok_or("missing bolt_east")?;
    let n = sol.point("bolt_north").ok_or("missing bolt_north")?;
    let w = sol.point("bolt_west").ok_or("missing bolt_west")?;
    let d = sol.point("dowel_mate").ok_or("missing dowel_mate")?;

    if sol.max_residual >= 1e-9
        || c.x.abs() >= 1e-9
        || c.y.abs() >= 1e-9
        || (e.x - pcd_radius_mm).abs() >= 1e-9
        || e.y.abs() >= 1e-9
        || n.x.abs() >= 1e-9
        || (n.y - pcd_radius_mm).abs() >= 1e-9
        || (w.x + pcd_radius_mm).abs() >= 1e-9
        || w.y.abs() >= 1e-9
        || (d.x - e.x).abs() >= 1e-9
        || (d.y - e.y).abs() >= 1e-9
    {
        return Err(format!("bad GCS solution: {sol:?}").into());
    }
    Ok(())
}

#[test]
fn under_and_over_constrained_diagnostics_name_exact_items() -> TestResult {
    let mut under = EquationSystem::new();
    under.add_var("shaft_radius", Dims::LENGTH, 0.005, 0.1);
    under.add_var("bearing_span", Dims::LENGTH, 0.05, 0.5);
    under.add_eq(
        "span_ratio",
        SolveExpr::var("bearing_span"),
        SolveExpr::scalar(4.0) * SolveExpr::var("shaft_radius"),
    );
    match solve_system(&under) {
        Err(SolveError::UnderConstrained { free_vars })
            if free_vars.len() == 1
                && (free_vars.contains(&"shaft_radius".to_owned())
                    || free_vars.contains(&"bearing_span".to_owned())) => {}
        other => return Err(format!("expected UnderConstrained, got {other:?}").into()),
    }

    let mut over = EquationSystem::new();
    over.add_var("nozzle_throat_r", Dims::LENGTH, 0.01, 0.2);
    over.add_eq(
        "throat_from_thrust",
        SolveExpr::var("nozzle_throat_r"),
        SolveExpr::constant(0.045, Dims::LENGTH),
    );
    over.add_eq(
        "throat_from_mass_flow",
        SolveExpr::var("nozzle_throat_r"),
        SolveExpr::constant(0.046, Dims::LENGTH),
    );
    match solve_system(&over) {
        Err(SolveError::OverConstrained { redundant_eqs })
            if redundant_eqs.len() == 1
                && (redundant_eqs.contains(&"throat_from_thrust".to_owned())
                    || redundant_eqs.contains(&"throat_from_mass_flow".to_owned())) => {}
        other => return Err(format!("expected OverConstrained, got {other:?}").into()),
    }

    let mut bad_dim = EquationSystem::new();
    bad_dim.add_var("pressure_mpa", Dims::PRESSURE, 1e5, 1e8);
    bad_dim.add_eq(
        "wrong_units",
        SolveExpr::var("pressure_mpa"),
        SolveExpr::constant(12.0, Dims::LENGTH),
    );
    if !matches!(solve_system(&bad_dim), Err(SolveError::DimensionMismatch { .. })) {
        return Err("expected DimensionMismatch".into());
    }
    Ok(())
}

#[test]
fn emit_solved_air_verifies_phase_section_and_digests() -> TestResult {
    let mut sys = EquationSystem::new();
    sys.add_var("p_chamber", Dims::PRESSURE, 1e6, 3e7);
    sys.add_var("throat_area", Dims::AREA, 1e-4, 0.1);
    sys.add_eq(
        "chamber_spec",
        SolveExpr::var("p_chamber"),
        SolveExpr::constant(7.0e6, Dims::PRESSURE),
    );
    sys.add_eq(
        "thrust_eq",
        SolveExpr::var("p_chamber") * SolveExpr::var("throat_area"),
        SolveExpr::constant(70_000.0, Dims::FORCE),
    );

    let solved = solve_system(&sys)?;
    let world_digest = Digest::from_hash(blake3::hash(b"turbopump-world-0.1.0"));
    let packet_a = emit_solved_air(world_digest, &solved)?;
    let packet_b = emit_solved_air(world_digest, &solved)?;

    if packet_a.header.phase != Phase::Solved
        || packet_a.header.format_semver() != FORMAT_SEMVER
        || packet_a.header.seal_id != packet_b.header.seal_id
        || packet_a.header.body_id != packet_b.header.body_id
        || packet_a.header.file_digest != packet_b.header.file_digest
        || packet_a.bytes != packet_b.bytes
    {
        return Err("Air<Solved> header or determinism mismatch".into());
    }

    let verified = verify_file_digest(&packet_a.bytes)?;
    let hot = read_hot_sections(&packet_a.bytes)?;
    let entries = parse_directory(&packet_a.bytes, &packet_a.header)?;
    let decoded = decode_solved_vals(&packet_a)?;

    if verified.file_digest != packet_a.header.file_digest
        || hot.header.seal_id != packet_a.header.seal_id
        || !entries.iter().any(|e| e.kind == SectionKind::SolvedVals)
        || decoded.linked_world_digest != world_digest
        || decoded.vars.len() != 2
    {
        return Err("Air<Solved> section verification failed".into());
    }

    let mut tampered = packet_a.bytes.clone();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0xFF;
    }
    if verify_file_digest(&tampered).is_ok() {
        return Err("expected tampered packet to fail digest check".into());
    }
    Ok(())
}

#[test]
fn non_finite_residuals_never_report_converged() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let a = s.add_point("a", -1e308, -1e308)?;
    let b = s.add_point("b", 1e308, 1e308)?;
    let p = s.add_point("p", 0.0, 0.0)?;
    s.add_constraint(SketchConstraint::PointOnLine {
        pt: p,
        line_a: a,
        line_b: b,
    })?;
    let rep = solve_parametric_sketch(&mut s, 10, 1e-9)?;
    if rep.converged {
        return Err(format!("sketch2d reported converged on NaN residual: {rep:?}").into());
    }

    let mut s2 = ParametricSketch2D::new();
    let a2 = s2.add_point("a", -1e308, -1e308)?;
    let b2 = s2.add_point("b", 1e308, 1e308)?;
    let p2 = s2.add_point("p", 0.0, 0.0)?;
    s2.add_constraint(SketchConstraint::PointOnLine {
        pt: p2,
        line_a: a2,
        line_b: b2,
    })?;
    let crep = solve_decomposed_sketch(&mut s2, 10, 1e-9)?;
    if crep.all_converged {
        return Err(format!("cluster_gcs reported converged on NaN residual: {crep:?}").into());
    }

    let mut gcs = Gcs2D::new();
    let ga = gcs.add_point("a", 1e308, 0.0)?;
    let gb = gcs.add_point("b", -1e308, 0.0)?;
    gcs.distance(ga, gb, 1.0)?;
    if gcs.solve_with_config(1e-9, 10).is_ok() {
        return Err("expected Gcs2D to reject non-finite residual".into());
    }
    Ok(())
}

#[test]
fn variable_midpoint_avoids_overflow_and_decoder_caps_capacity() -> TestResult {
    let var = Variable::new("wide", Dims::LENGTH, -1e308, 1e308);
    let mid = var.midpoint();
    if !mid.is_finite() || mid != 0.0 {
        return Err(format!("expected finite 0.0 midpoint, got {mid}").into());
    }

    let mut payload = vec![0_u8; 32];
    payload.extend_from_slice(&0.0_f64.to_le_bytes());
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    let bytes = encode_air(
        Phase::Solved,
        0,
        vec![SectionPayload {
            kind: SectionKind::SolvedVals,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: payload,
        }],
    )?;
    let packet = AirPacket::<SolvedPhase>::from_bytes(bytes)?;
    if decode_solved_vals(&packet).is_ok() {
        return Err("expected truncated huge var_count to return Err".into());
    }
    Ok(())
}
