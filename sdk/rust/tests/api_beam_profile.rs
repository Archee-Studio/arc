use arc_kernel::physics::beam::{Beam1D, BeamLoad, BeamSegment, BeamSupport};
use arc_sdk::engineering::{
    BEAM_PROFILE_SCHEMA, SealedBeamProfile, solve_sealed_beam_profile,
};
use arc_sys::io::json::{JsonVal, parse_json};

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn json_field<'a>(value: &'a JsonVal, key: &str) -> Result<&'a JsonVal, String> {
    value
        .get(key)
        .ok_or_else(|| format!("missing JSON field `{key}`"))
}

fn json_f64(value: &JsonVal, key: &str) -> Result<f64, String> {
    json_field(value, key)?
        .as_f64()
        .ok_or_else(|| format!("JSON field `{key}` is not a number"))
}

fn json_str<'a>(value: &'a JsonVal, key: &str) -> Result<&'a str, String> {
    json_field(value, key)?
        .as_str()
        .ok_or_else(|| format!("JSON field `{key}` is not a string"))
}

fn json_array<'a>(value: &'a JsonVal, key: &str) -> Result<&'a [JsonVal], String> {
    json_field(value, key)?
        .as_array()
        .ok_or_else(|| format!("JSON field `{key}` is not an array"))
}

fn assert_json_roundtrip(profile: &SealedBeamProfile, expected_digest: &str, expected_label: &str, expected_samples: usize) -> Result<(), String> {
    let raw = profile
        .to_json_pretty()
        .map_err(|err| format!("to_json_pretty failed: {err}"))?;
    let parsed = parse_json(&raw).map_err(|err| format!("parse_json failed: {err}"))?;

    ensure(json_str(&parsed, "schema")? == BEAM_PROFILE_SCHEMA, "schema mismatch")?;
    ensure(json_str(&parsed, "world_digest")? == expected_digest, "world_digest mismatch")?;
    ensure(json_str(&parsed, "label")? == expected_label, "label mismatch")?;
    ensure((json_f64(&parsed, "beam_length_m")? - profile.beam_length_m).abs() < 1e-12, "beam_length_m mismatch")?;
    ensure((json_f64(&parsed, "max_m_td_nm")? - profile.max_m_td_nm).abs() < 1e-9, "max_m_td_nm mismatch")?;
    ensure((json_f64(&parsed, "min_required_diameter_m")? - profile.min_required_diameter_m).abs() < 1e-12, "min_required_diameter_m mismatch")?;
    ensure((json_f64(&parsed, "max_deflection_m")? - profile.max_deflection_m).abs() < 1e-12, "max_deflection_m mismatch")?;
    ensure(json_f64(&parsed, "force_residual")? < 1e-10, "force_residual >= 1e-10")?;
    ensure(json_f64(&parsed, "moment_residual")? < 1e-10, "moment_residual >= 1e-10")?;
    ensure(json_f64(&parsed, "torque_residual")? < 1e-10, "torque_residual >= 1e-10")?;
    ensure(json_array(&parsed, "reactions")?.len() == profile.reactions.len(), "reactions len mismatch")?;
    ensure(json_array(&parsed, "critical_stations")?.len() == profile.critical_stations.len(), "critical_stations len mismatch")?;
    ensure(json_array(&parsed, "sampled_stations")?.len() == expected_samples, "sampled_stations len mismatch")?;
    Ok(())
}

#[test]
fn sealed_beam_profile_split_gearbox_shaft_iii() -> Result<(), String> {
    let span_m = 0.250;
    let torque_nm = 527.94;
    let ft_n = 5008.8;
    let fr_n = 1823.0;
    let shaft_d_m = 0.0525;
    let sigma_allow_pa = 60.0e6;
    let digest = "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    let seg = BeamSegment::solid_round(0.0, span_m, shaft_d_m)
        .map_err(|err| format!("solid_round failed: {err}"))?;
    let beam = Beam1D {
        length: span_m,
        youngs_modulus: 210.0e9,
        shear_modulus: 81.0e9,
        segments: vec![seg],
        supports: vec![BeamSupport::Pinned { x: 0.0 }, BeamSupport::Pinned { x: span_m }],
        loads: vec![BeamLoad {
            x: 0.125,
            force: [ft_n, -fr_n, 0.0],
            moment: [0.0, 0.0],
            torque: torque_nm,
        }],
    };

    let profile = solve_sealed_beam_profile(digest, "shaft_iii", &beam, sigma_allow_pa, 51)
        .map_err(|err| format!("solve_sealed_beam_profile failed: {err}"))?;

    ensure((profile.max_m_td_nm - 565.705).abs() < 0.2, &format!("unexpected max_m_td_nm: {}", profile.max_m_td_nm))?;
    ensure((profile.min_required_diameter_m - 0.0455).abs() < 0.0002, &format!("unexpected d_min: {}", profile.min_required_diameter_m))?;
    ensure((profile.max_deflection_m - 0.0000221).abs() < 0.000002, &format!("unexpected deflection: {}", profile.max_deflection_m))?;
    ensure(profile.force_residual < 1e-10, "force residual too high")?;
    ensure(profile.moment_residual < 1e-10, "moment residual too high")?;
    ensure(profile.torque_residual < 1e-10, "torque residual too high")?;

    assert_json_roundtrip(&profile, digest, "shaft_iii", 51)?;
    Ok(())
}

#[test]
fn sealed_beam_profile_cantilever_crane_boom() -> Result<(), String> {
    let length_m = 4.0;
    let tip_load_n = 5000.0;
    let e_pa = 210.0e9;
    let width_m = 0.15;
    let height_m = 0.25;
    let sigma_allow_pa = 160.0e6;
    let digest = "blake3:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    let seg = BeamSegment::rectangular(0.0, length_m, width_m, height_m)
        .map_err(|err| format!("rectangular failed: {err}"))?;
    let i_xx = seg.i_xx;
    let beam = Beam1D {
        length: length_m,
        youngs_modulus: e_pa,
        shear_modulus: 81.0e9,
        segments: vec![seg],
        supports: vec![BeamSupport::Fixed { x: 0.0 }],
        loads: vec![BeamLoad {
            x: length_m,
            force: [0.0, -tip_load_n, 0.0],
            moment: [0.0, 0.0],
            torque: 0.0,
        }],
    };

    let profile = solve_sealed_beam_profile(digest, "crane_boom", &beam, sigma_allow_pa, 41)
        .map_err(|err| format!("solve_sealed_beam_profile failed: {err}"))?;

    let expected_m = tip_load_n * length_m;
    let expected_def = tip_load_n * length_m.powi(3) / (3.0 * e_pa * i_xx);
    let expected_slope = tip_load_n * length_m.powi(2) / (2.0 * e_pa * i_xx);

    ensure((profile.max_bending_moment_nm - expected_m).abs() < 1e-6, "bending moment mismatch")?;
    ensure((profile.max_m_td_nm - expected_m).abs() < 1e-6, "m_td mismatch")?;
    ensure((profile.max_deflection_m - expected_def).abs() < 1e-9, "deflection mismatch")?;
    ensure((profile.max_slope_rad - expected_slope).abs() < 1e-9, "slope mismatch")?;
    ensure(profile.total_twist_rad.abs() < 1e-12, "twist should be zero")?;
    ensure(profile.reactions.len() == 1, "cantilever must have one fixed reaction")?;

    assert_json_roundtrip(&profile, digest, "crane_boom", 41)?;
    Ok(())
}
