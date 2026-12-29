use std::collections::BTreeMap;
use std::f64::consts::PI;

use arc_kernel::geom::{TopoId, Vec3};
use arc_cad::mcad::harness_route::{route_harness, HarnessSpec};
use arc_cad::mcad::involute_tooth::{
    generate_involute_2d_outline, generate_involute_3d_mesh, InvoluteGearSpec,
};
use arc_cad::mcad::pmi_diff::{
    diff_bom_entries, diff_pmi_bundles, diff_tolerance_maps, DiffSeverity,
};
use arc_cad::mcad::{
    encode_glb, validate_glb, BomLine, PmiBundle, PmiDatum, PmiDimension, PmiGdt, PmiGdtKind,
    PmiModifier, PmiTolerance,
};
use arc_kernel::mesh::validate_watertight;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn ensure(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned().into())
    }
}

fn ensure_eq<T: PartialEq + std::fmt::Debug>(left: T, right: T, label: &str) -> TestResult {
    if left == right {
        Ok(())
    } else {
        Err(format!("{label}: left={left:?}, right={right:?}").into())
    }
}

fn ensure_near(a: f64, b: f64, tol: f64, label: &str) -> TestResult {
    if (a - b).abs() <= tol {
        Ok(())
    } else {
        Err(format!("{label}: got={a}, expected={b}, tol={tol}").into())
    }
}

fn stage2_pinion_spec() -> InvoluteGearSpec {
    InvoluteGearSpec {
        module_mm: 5.0,
        teeth: 29,
        pressure_angle_deg: 20.0,
        helix_angle_deg: 16.2,
        profile_shift_x: 0.0,
        face_width_mm: 40.0,
        bore_d_mm: 50.0,
        flank_samples: 8,
    }
}

fn check_ccw_monotone_angles(outline: &[[f64; 2]]) -> Result<(), String> {
    if outline.len() < 10 {
        return Err("outline too short".to_owned());
    }
    let Some(first) = outline.first() else {
        return Err("empty outline".to_owned());
    };
    let mut prev = first[1].atan2(first[0]);
    let mut total_turn = 0.0_f64;
    for pt in outline.iter().skip(1) {
        let ang = pt[1].atan2(pt[0]);
        let mut da = ang - prev;
        while da <= -PI {
            da += 2.0 * PI;
        }
        while da > PI {
            da -= 2.0 * PI;
        }
        if da <= 0.0 {
            return Err(format!("non-monotone angle step {da} at ({}, {})", pt[0], pt[1]));
        }
        total_turn += da;
        prev = ang;
    }
    let last = outline.last().ok_or("missing last")?;
    let mut da_close = first[1].atan2(first[0]) - last[1].atan2(last[0]);
    while da_close <= -PI {
        da_close += 2.0 * PI;
    }
    while da_close > PI {
        da_close -= 2.0 * PI;
    }
    if da_close <= 0.0 {
        return Err(format!("non-monotone closing step {da_close}"));
    }
    total_turn += da_close;
    if (total_turn - 2.0 * PI).abs() > 1e-6 {
        return Err(format!("expected 2*pi winding, got {total_turn}"));
    }
    Ok(())
}

#[test]
fn stage2_helical_pinion_mesh_geometry_and_glb() -> TestResult {
    let spec = stage2_pinion_spec();
    let outline = generate_involute_2d_outline(&spec)?;
    check_ccw_monotone_angles(&outline)?;

    let mut min_r = f64::INFINITY;
    let mut max_r = 0.0_f64;
    for pt in &outline {
        let r = pt[0].hypot(pt[1]);
        min_r = min_r.min(r);
        max_r = max_r.max(r);
    }
    let beta_rad = spec.helix_angle_deg.to_radians();
    let expected_m_t = spec.module_mm / beta_rad.cos();
    let expected_r_pitch = 0.5 * expected_m_t * f64::from(spec.teeth);
    let expected_r_tip = expected_r_pitch + spec.module_mm;
    let expected_r_root = expected_r_pitch - 1.25 * spec.module_mm;
    let mid_r = 0.5 * (max_r - spec.module_mm + min_r + 1.25 * spec.module_mm);

    ensure_near(expected_r_pitch, 75.498, 0.02, "expected_r_pitch")?;
    ensure_near(expected_r_pitch * 2.0, 150.996, 0.02, "expected_d_pitch")?;
    ensure_near(mid_r, 75.498, 0.02, "mid_r")?;
    ensure_near(max_r, expected_r_tip, 0.02, "max_r")?;
    ensure_near(min_r, expected_r_root, 0.02, "min_r")?;

    let mesh = generate_involute_3d_mesh(&spec, 12)?;
    let wt = validate_watertight(&mesh)?;
    ensure(wt.is_watertight, "pinion mesh not watertight")?;
    ensure(wt.is_oriented_manifold, "pinion mesh not oriented manifold")?;
    ensure_eq(wt.boundary_edges, 0, "boundary_edges")?;
    ensure_eq(wt.non_manifold_edges, 0, "non_manifold_edges")?;
    ensure_eq(wt.inconsistent_orientation_edges, 0, "inconsistent_orientation_edges")?;
    ensure_eq(wt.euler_characteristic, 0, "euler_characteristic")?;

    let vol = mesh.signed_volume()?;
    let approx_annulus_vol =
        PI * (expected_r_pitch * expected_r_pitch - 25.0 * 25.0) * spec.face_width_mm;
    ensure(vol > 0.0, "volume must be positive")?;
    ensure(
        (vol - approx_annulus_vol).abs() / approx_annulus_vol < 0.08,
        "volume deviates from annulus approximation",
    )?;

    let glb = encode_glb("stage2_pinion", &mesh)?;
    let summary = validate_glb(&glb)?;
    ensure_eq(summary.chunk_count, 2, "glb chunk_count")?;
    ensure(summary.bin_chunk_len > 0, "glb bin chunk empty")?;
    Ok(())
}

#[test]
fn spur_and_shifted_gears_and_invalid_specs() -> TestResult {
    let spur = InvoluteGearSpec {
        module_mm: 3.0,
        teeth: 48,
        pressure_angle_deg: 20.0,
        helix_angle_deg: 0.0,
        profile_shift_x: 0.0,
        face_width_mm: 20.0,
        bore_d_mm: 40.0,
        flank_samples: 6,
    };
    let spur_outline = generate_involute_2d_outline(&spur)?;
    check_ccw_monotone_angles(&spur_outline)?;
    let spur_mesh = generate_involute_3d_mesh(&spur, 2)?;
    ensure(validate_watertight(&spur_mesh)?.is_oriented_manifold, "spur not manifold")?;
    ensure(spur_mesh.signed_volume()? > 0.0, "spur volume non-positive")?;

    let shifted = InvoluteGearSpec {
        profile_shift_x: 0.25,
        teeth: 18,
        bore_d_mm: 20.0,
        helix_angle_deg: -12.0,
        ..stage2_pinion_spec()
    };
    let shifted_outline = generate_involute_2d_outline(&shifted)?;
    check_ccw_monotone_angles(&shifted_outline)?;
    let shifted_mesh = generate_involute_3d_mesh(&shifted, 6)?;
    ensure(validate_watertight(&shifted_mesh)?.is_oriented_manifold, "shifted not manifold")?;
    ensure(shifted_mesh.signed_volume()? > 0.0, "shifted volume non-positive")?;

    let bad_bore = InvoluteGearSpec { bore_d_mm: 150.0, ..stage2_pinion_spec() };
    ensure(generate_involute_3d_mesh(&bad_bore, 4).is_err(), "expected bore error")?;
    ensure(generate_involute_3d_mesh(&stage2_pinion_spec(), 0).is_err(), "expected slice error")?;
    let bad_teeth = InvoluteGearSpec { teeth: 3, ..stage2_pinion_spec() };
    ensure(generate_involute_2d_outline(&bad_teeth).is_err(), "expected teeth error")?;
    Ok(())
}

#[test]
fn harness_generous_l_bend_passes_with_exact_length_and_mass() -> TestResult {
    let spec = HarnessSpec {
        id: "HARN-SERVO-01".to_owned(),
        outer_d_mm: 10.0,
        min_bend_factor: 6.0,
        mass_kg_per_m: 0.25,
        waypoints_m: vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.5, 0.5, 0.0]],
    };
    let report = route_harness(&spec)?;
    ensure(report.pass, "generous harness should pass")?;
    ensure(report.violating_corners.is_empty(), "expected no violating corners")?;
    ensure_near(report.required_bend_radius_mm, 60.0, 1e-9, "required_bend_radius_mm")?;
    ensure(report.min_bend_radius_mm + 1e-9 >= 60.0, "min bend below requirement")?;
    let r = 0.06_f64;
    let expected_len = 1.0 - (2.0 * r - 0.5 * PI * r);
    ensure_near(report.total_length_m, expected_len, 1e-9, "total_length_m")?;
    ensure_near(report.total_mass_kg, expected_len * 0.25, 1e-9, "total_mass_kg")?;
    ensure(report.centerline_pts_m.len() > 6, "centerline should sample arc")?;
    Ok(())
}

#[test]
fn harness_sharp_corner_fails_and_reports_exact_index() -> TestResult {
    let sharp = HarnessSpec {
        id: "HARN-SHARP-02".to_owned(),
        outer_d_mm: 12.0,
        min_bend_factor: 6.0,
        mass_kg_per_m: 0.30,
        waypoints_m: vec![[0.0, 0.0, 0.0], [0.04, 0.0, 0.0], [0.04, 0.04, 0.0]],
    };
    let report = route_harness(&sharp)?;
    ensure(!report.pass, "sharp harness should fail")?;
    ensure_eq(report.violating_corners, vec![1], "violating_corners")?;
    ensure_near(report.required_bend_radius_mm, 72.0, 1e-9, "required_bend_radius_mm")?;
    ensure_near(report.min_bend_radius_mm, 40.0, 1e-9, "min_bend_radius_mm")?;

    let multi = HarnessSpec {
        id: "HARN-Z-03".to_owned(),
        outer_d_mm: 10.0,
        min_bend_factor: 6.0,
        mass_kg_per_m: 0.20,
        waypoints_m: vec![
            [0.0, 0.0, 0.0],
            [0.30, 0.0, 0.0],
            [0.30, 0.16, 0.0],
            [0.30, 0.16, 0.04],
            [0.60, 0.16, 0.04],
        ],
    };
    let m_report = route_harness(&multi)?;
    ensure(!m_report.pass, "multi-corner harness should fail")?;
    ensure(m_report.violating_corners.contains(&2), "corner 2 should violate")?;
    ensure(m_report.violating_corners.contains(&3), "corner 3 should violate")?;
    ensure(!m_report.violating_corners.contains(&1), "corner 1 should pass")?;

    let straight = HarnessSpec {
        id: "HARN-STR-04".to_owned(),
        outer_d_mm: 8.0,
        min_bend_factor: 6.0,
        mass_kg_per_m: 0.5,
        waypoints_m: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.2]],
    };
    let s_report = route_harness(&straight)?;
    ensure(s_report.pass, "straight harness should pass")?;
    ensure_near(s_report.total_length_m, 1.2, 1e-9, "straight length")?;
    ensure_near(s_report.total_mass_kg, 0.6, 1e-9, "straight mass")?;
    ensure(s_report.min_bend_radius_mm.is_infinite(), "straight radius should be infinite")?;
    Ok(())
}

#[test]
fn tolerance_map_diff_detects_identical_tightened_shifted_and_loosened() -> TestResult {
    let mut base = BTreeMap::new();
    let _ = base.insert("bore_H7".to_owned(), (0.0, 0.025));
    let _ = base.insert("shaft_g6".to_owned(), (-0.025, -0.009));
    let _ = base.insert("slot_w".to_owned(), (-0.1, 0.1));

    let same = diff_tolerance_maps(&base, &base);
    ensure(same.identical, "identical maps should match")?;
    ensure_eq(same.breaking_count, 0, "same breaking_count")?;
    ensure_eq(same.additive_count, 0, "same additive_count")?;
    ensure(same.changes.is_empty(), "same changes must be empty")?;

    let mut next = base.clone();
    let _ = next.insert("bore_H7".to_owned(), (0.0, 0.015));
    let _ = next.insert("shaft_g6".to_owned(), (-0.020, -0.004));
    let _ = next.insert("slot_w".to_owned(), (-0.15, 0.15));
    let _ = next.insert("keyway_d".to_owned(), (0.0, 0.1));

    let report = diff_tolerance_maps(&base, &next);
    ensure(!report.identical, "modified maps should differ")?;
    ensure_eq(report.breaking_count, 2, "breaking_count")?;
    ensure_eq(report.additive_count, 1, "additive_count")?;

    let bore = report.changes.iter().find(|c| c.key == "bore_H7");
    ensure_eq(bore.map(|c| c.severity), Some(DiffSeverity::Breaking), "bore severity")?;
    ensure_eq(bore.map(|c| c.reason.as_str()), Some("tolerance tightened"), "bore reason")?;

    let shaft = report.changes.iter().find(|c| c.key == "shaft_g6");
    ensure_eq(shaft.map(|c| c.severity), Some(DiffSeverity::Breaking), "shaft severity")?;
    ensure_eq(shaft.map(|c| c.reason.as_str()), Some("tolerance shifted"), "shaft reason")?;

    let slot = report.changes.iter().find(|c| c.key == "slot_w");
    ensure_eq(slot.map(|c| c.severity), Some(DiffSeverity::Info), "slot severity")?;

    let keyway = report.changes.iter().find(|c| c.key == "keyway_d");
    ensure_eq(keyway.map(|c| c.severity), Some(DiffSeverity::Additive), "keyway severity")?;
    Ok(())
}

fn mk_line(
    pn: &str,
    rev: &str,
    qty: u64,
    mat: &str,
    mass: f64,
) -> Result<BomLine, arc_kernel::geom::GeomError> {
    let topo = TopoId::derive("test.bom", pn, rev)?;
    Ok(BomLine {
        part_number: pn.to_owned(),
        name: pn.to_owned(),
        revision: rev.to_owned(),
        quantity: qty,
        material_name: mat.to_owned(),
        spec_ref: Some("ISO".to_owned()),
        density_kg_m3: 7850.0,
        unit_volume_m3: mass / 7850.0,
        unit_mass_kg: mass,
        total_mass_kg: mass,
        surface_area_m2: 0.01,
        centroid_m: Vec3::ZERO,
        principal_inertia_kg_m2: Vec3::new(0.01, 0.01, 0.01),
        topo_ids: vec![topo],
    })
}

#[test]
fn bom_and_pmi_bundle_diffs_classify_changes() -> TestResult {
    let before = vec![
        mk_line("P-1", "A", 2, "42CrMo4", 2.5)?,
        mk_line("P-2", "A", 4, "Al6061", 0.4)?,
    ];
    let after = vec![
        mk_line("P-1", "B", 2, "18CrNiMo7-6", 2.5)?,
        mk_line("P-3", "A", 1, "S355", 1.2)?,
    ];
    let bom_diff = diff_bom_entries(&before, &after);
    ensure(!bom_diff.identical, "bom should differ")?;
    ensure_eq(bom_diff.breaking_count, 2, "bom breaking_count")?;
    ensure_eq(bom_diff.additive_count, 1, "bom additive_count")?;

    let topo_a = TopoId::derive("test.pmi", "face_a", "0")?;
    let topo_b = TopoId::derive("test.pmi", "bore_b", "0")?;
    let pmi_a = PmiBundle {
        datums: vec![PmiDatum { label: "A".to_owned(), topo_id: topo_a }],
        dimensions: vec![PmiDimension {
            id: "D1".to_owned(),
            topo_id: topo_b,
            nominal_mm: 50.0,
            tolerance: PmiTolerance::IsoFit {
                class: "H7".to_owned(),
                upper_um: 25.0,
                lower_um: 0.0,
            },
            norm_ref: None,
        }],
        gdts: vec![PmiGdt {
            id: "G1".to_owned(),
            topo_id: topo_b,
            kind: PmiGdtKind::Position,
            tolerance_mm: 0.05,
            modifier: PmiModifier::Mmc,
            datums: vec!["A".to_owned()],
            norm_ref: None,
        }],
        finishes: Vec::new(),
    };
    ensure(diff_pmi_bundles(&pmi_a, &pmi_a).identical, "identical pmi should match")?;

    let mut pmi_b = pmi_a.clone();
    if let Some(dim) = pmi_b.dimensions.first_mut() {
        dim.tolerance = PmiTolerance::IsoFit {
            class: "H6".to_owned(),
            upper_um: 16.0,
            lower_um: 0.0,
        };
    }
    if let Some(gdt) = pmi_b.gdts.first_mut() {
        gdt.tolerance_mm = 0.02;
    }
    let pmi_diff = diff_pmi_bundles(&pmi_a, &pmi_b);
    ensure(!pmi_diff.identical, "modified pmi should differ")?;
    ensure_eq(pmi_diff.breaking_count, 2, "pmi breaking_count")?;
    Ok(())
}
