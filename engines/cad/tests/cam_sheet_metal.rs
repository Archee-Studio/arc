use std::f64::consts::{FRAC_PI_2, PI};

use arc_cad::cam::sheet_metal::{
    bend_allowance, bend_deduction, build_single_bend_mesh, extrude_profile_drafted,
    unfold_flange_chain, FlangeLeg,
};
use arc_kernel::geom::{GeomError, Profile2, ProfilePt};

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn err_str(e: GeomError) -> String {
    e.to_string()
}

#[test]
fn drafted_cast_extrusion_is_watertight_and_tapered() -> Result<(), String> {
    let boss = Profile2::new(
        vec![
            ProfilePt::sharp(-0.040, -0.025),
            ProfilePt::sharp(0.040, -0.025),
            ProfilePt::sharp(0.040, 0.025),
            ProfilePt::sharp(-0.040, 0.025),
        ],
        true,
    );
    let depth = 0.030;
    let draft_deg = 3.0;
    let inward = extrude_profile_drafted(&boss, depth, draft_deg, false).map_err(err_str)?;
    ensure(inward.watertight, "inward drafted boss must be watertight")?;
    ensure(inward.mass_props.volume > 0.0, "volume must be positive")?;

    let inset = depth * draft_deg.to_radians().tan();
    let mut top_min_x = f64::INFINITY;
    let mut top_max_x = f64::NEG_INFINITY;
    for p in &inward.positions {
        if (p.z - depth).abs() < 1e-9 {
            top_min_x = top_min_x.min(p.x);
            top_max_x = top_max_x.max(p.x);
        }
    }
    let expected_top_w = 0.080 - 2.0 * inset;
    let top_w = top_max_x - top_min_x;
    ensure((top_w - expected_top_w).abs() < 1e-9, &format!("top_w={top_w} expected={expected_top_w}"))?;

    let outward = extrude_profile_drafted(&boss, depth, draft_deg, true).map_err(err_str)?;
    ensure(outward.watertight, "outward drafted boss must be watertight")?;
    ensure(outward.mass_props.volume > inward.mass_props.volume, "outward volume must exceed inward")?;

    let collapse = extrude_profile_drafted(&boss, 0.100, 45.0, false);
    ensure(collapse.is_err(), "degenerate inward draft collapse must be rejected")?;
    Ok(())
}

#[test]
fn sheet_metal_bend_math_dfm_guard_and_l_bracket_mesh() -> Result<(), String> {
    let t = 0.002;
    let r = 0.002;
    let k = 0.4;
    let ba = bend_allowance(t, r, FRAC_PI_2, k).map_err(err_str)?;
    let expected_ba = FRAC_PI_2 * (0.002 + 0.0008);
    ensure((ba - expected_ba).abs() < 1e-6, &format!("ba={ba} expected={expected_ba}"))?;
    ensure((ba * 1000.0 - 4.398_23).abs() < 1e-5, "textbook 4.3982 mm mismatch")?;

    let bd = bend_deduction(t, r, FRAC_PI_2, k).map_err(err_str)?;
    let expected_bd = 2.0 * (r + t) - ba;
    ensure((bd - expected_bd).abs() < 1e-12, "bend deduction mismatch")?;

    let too_tight = bend_allowance(t, 0.0005, FRAC_PI_2, k);
    ensure(too_tight.is_err(), "R < 0.5*t bend must be rejected")?;

    let bad_k = bend_allowance(t, r, FRAC_PI_2, 1.0);
    ensure(bad_k.is_err(), "k_factor >= 1.0 must be rejected")?;

    let legs = [
        FlangeLeg { length_m: 0.050, bend_angle_rad: FRAC_PI_2, inner_radius_m: r },
        FlangeLeg { length_m: 0.040, bend_angle_rad: 0.0, inner_radius_m: r },
    ];
    let flat = unfold_flange_chain(t, k, &legs).map_err(err_str)?;
    let expected_flat = 0.050 + 0.040 - bd;
    ensure((flat.flat_length_m - expected_flat).abs() < 1e-9, "flat length mismatch")?;
    ensure(flat.bend_lines.len() == 1, "expected one bend line")?;
    if let Some(bl) = flat.bend_lines.first() {
        ensure((bl.relief_width_m - t).abs() < 1e-12, "relief width mismatch")?;
        ensure((bl.relief_depth_m - (r + t)).abs() < 1e-12, "relief depth mismatch")?;
        ensure((bl.station_m - (0.046 + 0.5 * ba)).abs() < 1e-9, "bend line station mismatch")?;
    }

    let bracket = build_single_bend_mesh(t, 0.030, 0.050, 0.040, r).map_err(err_str)?;
    ensure(bracket.watertight, "L-bracket mesh must be watertight")?;
    let outer_r = r + t;
    let expected_vol = 0.030
        * ((0.050 - outer_r) * t
            + (0.040 - outer_r) * t
            + 0.25 * PI * (outer_r * outer_r - r * r));
    let rel_err = (bracket.mass_props.volume - expected_vol).abs() / expected_vol;
    ensure(rel_err < 0.01, &format!("L-bracket volume rel_err={rel_err}"))?;

    let bad_bracket = build_single_bend_mesh(t, 0.030, 0.050, 0.040, 0.0005);
    ensure(bad_bracket.is_err(), "L-bracket violating min bend radius must be rejected")?;
    Ok(())
}
