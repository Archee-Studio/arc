use std::collections::BTreeSet;

use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_kernel::mesh::{tessellate_solid, validate_watertight, TessOptions};
use arc_cad::mcad::{
    emit_3mf_model, emit_iges, emit_ply_ascii, emit_step_mesh, emit_step_solid, emit_xyz,
    lift_ply_ascii, lift_step, look_iges, look_step, parse_3mf_model, parse_xyz,
    FORMATS, StepError, CODEC_VERSION, GENERATOR,
    STEP_SCHEMA_AP242,
};
use arc_sys::format::detect;

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg)
    }
}

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn aabb_approx_eq(a: arc_kernel::geom::Aabb3, b: arc_kernel::geom::Aabb3, tol: f64) -> bool {
    approx_eq(a.min.x, b.min.x, tol)
        && approx_eq(a.min.y, b.min.y, tol)
        && approx_eq(a.min.z, b.min.z, tol)
        && approx_eq(a.max.x, b.max.x, tol)
        && approx_eq(a.max.y, b.max.y, tol)
        && approx_eq(a.max.z, b.max.z, tol)
}

fn build_turbopump_rotor_housing() -> Result<(BrepArena, arc_kernel::geom::SolidId), String> {
    let mut arena = BrepArena::new();
    let solid_id = arena
        .make_tube("turbopump.housing.0.1.0", 0.042, 0.068, 0.095, Transform3::IDENTITY)
        .map_err(|err| err.to_string())?;
    Ok((arena, solid_id))
}

fn build_injector_pintle() -> Result<(BrepArena, arc_kernel::geom::SolidId), String> {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 0.015))
        .map_err(|err| err.to_string())?;
    let solid_id = arena
        .make_frustum("injector.pintle.0.1.0", 0.018, 0.006, 0.045, pose)
        .map_err(|err| err.to_string())?;
    Ok((arena, solid_id))
}

#[test]
fn step_ap242_round_trips_turbopump_housing_and_injector_pintle() -> Result<(), String> {
    let opts = TessOptions::default();

    type PartBuilder = fn() -> Result<(BrepArena, arc_kernel::geom::SolidId), String>;
    let parts: [(&str, PartBuilder); 2] = [
        ("turbopump_rotor_housing", build_turbopump_rotor_housing),
        ("injector_pintle", build_injector_pintle),
    ];

    for (part_name, builder) in parts {
        let (arena, solid_id) = builder()?;
        let solid = arena.solid(solid_id).map_err(|err| err.to_string())?;
        let orig_mesh = tessellate_solid(&arena, solid_id, opts).map_err(|err| err.to_string())?;
        let orig_vol = orig_mesh.signed_volume().map_err(|err| err.to_string())?;
        let orig_aabb = orig_mesh.aabb().map_err(|err| err.to_string())?;
        let orig_tags: BTreeSet<TopoId> = orig_mesh.topo_tags.iter().copied().collect();

        let step_a = emit_step_solid(part_name, &arena, solid_id, opts).map_err(|err| err.to_string())?;
        let step_b = emit_step_solid(part_name, &arena, solid_id, opts).map_err(|err| err.to_string())?;
        check(step_a == step_b, format!("{part_name}: STEP emit must be deterministic"))?;

        let inspected = look_step(&step_a).map_err(|err| err.to_string())?;
        check(
            inspected.schema == STEP_SCHEMA_AP242,
            format!("{part_name}: unexpected schema {}", inspected.schema),
        )?;
        let expected_solid_label = format!("arc.solid.{}", solid.topo.id.to_hex());
        check(
            inspected.solid_names.contains(&expected_solid_label),
            format!("{part_name}: solid TopoId hex missing from {:?}", inspected.solid_names),
        )?;
        check(
            inspected.entity_counts.contains_key("CARTESIAN_POINT"),
            format!("{part_name}: missing CARTESIAN_POINT entities"),
        )?;
        check(
            inspected.entity_counts.contains_key("VERTEX_POINT"),
            format!("{part_name}: missing VERTEX_POINT entities"),
        )?;
        check(
            inspected.entity_counts.contains_key("POLY_LOOP"),
            format!("{part_name}: missing POLY_LOOP entities"),
        )?;
        check(
            inspected.entity_counts.contains_key("MANIFOLD_SOLID_BREP"),
            format!("{part_name}: missing MANIFOLD_SOLID_BREP entities"),
        )?;

        let lifted = lift_step(&step_a).map_err(|err| err.to_string())?;
        check(
            lifted.report.skipped_entities.is_empty(),
            format!("{part_name}: unexpected skipped {:?}", lifted.report.skipped_entities),
        )?;
        check(
            lifted.report.total_entities() == inspected.entity_count,
            format!(
                "{part_name}: lift accounting mismatch {} != {}",
                lifted.report.total_entities(),
                inspected.entity_count
            ),
        )?;

        let lifted_vol = lifted.mesh.signed_volume().map_err(|err| err.to_string())?;
        let lifted_aabb = lifted.mesh.aabb().map_err(|err| err.to_string())?;
        check(
            approx_eq(orig_vol, lifted_vol, 1e-8),
            format!("{part_name}: volume mismatch {orig_vol} vs {lifted_vol}"),
        )?;
        check(
            aabb_approx_eq(orig_aabb, lifted_aabb, 1e-8),
            format!("{part_name}: AABB mismatch {orig_aabb:?} vs {lifted_aabb:?}"),
        )?;

        let wt = validate_watertight(&lifted.mesh).map_err(|err| err.to_string())?;
        check(wt.is_watertight, format!("{part_name}: lifted mesh not watertight"))?;

        let lifted_tags: BTreeSet<TopoId> = lifted.mesh.topo_tags.iter().copied().collect();
        check(
            orig_tags == lifted_tags,
            format!("{part_name}: TopoId tag sets differ after STEP lift"),
        )?;
    }

    Ok(())
}

#[test]
fn step_lift_accounts_for_unknown_entities_and_rejects_malformed() -> Result<(), String> {
    let (arena, solid_id) = build_injector_pintle()?;
    let step = emit_step_solid("pintle", &arena, solid_id, TessOptions::default())
        .map_err(|err| err.to_string())?;
    let injected = step.replace(
        "ENDSEC;\nEND-ISO-10303-21;",
        "#99999 = VENDOR_PMI_ANNOTATION('tolerance_grade_IT6');\nENDSEC;\nEND-ISO-10303-21;",
    );
    let lifted = lift_step(&injected).map_err(|err| err.to_string())?;
    check(
        lifted.report.skipped_entities.len() == 1,
        format!("expected 1 skipped entity, got {:?}", lifted.report.skipped_entities),
    )?;
    let first_skip = lifted
        .report
        .skipped_entities
        .first()
        .ok_or_else(|| "missing skipped entry".to_owned())?;
    check(
        first_skip.0 == 99999 && first_skip.1 == "VENDOR_PMI_ANNOTATION",
        format!("unexpected skipped entry {first_skip:?}"),
    )?;
    check(
        lifted.report.total_entities() == lifted.inspection.entity_count,
        "total_entities must equal inspection.entity_count".to_owned(),
    )?;
    lifted
        .report
        .verify_accounting(lifted.inspection.entity_count)
        .map_err(|err| err.to_string())?;

    let bad_header = "HEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;";
    check(look_step(bad_header).is_err(), "expected missing ISO header error".to_owned())?;

    let bad_zero_id = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#0 = CARTESIAN_POINT('a',(0.,0.,0.));\nENDSEC;\nEND-ISO-10303-21;";
    check(look_step(bad_zero_id).is_err(), "expected entity id #0 rejection".to_owned())?;

    let bad_dup = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#1 = CARTESIAN_POINT('a',(0.,0.,0.));\n#1 = CARTESIAN_POINT('b',(1.,0.,0.));\nENDSEC;\nEND-ISO-10303-21;";
    check(
        matches!(look_step(bad_dup), Err(StepError::DuplicateStepEntity { id: 1 })),
        "expected DuplicateStepEntity error".to_owned(),
    )?;

    let tri_face_step = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#1 = CARTESIAN_POINT('p0',(0.,0.,0.));\n#2 = CARTESIAN_POINT('p1',(1.,0.,0.));\n#3 = CARTESIAN_POINT('p2',(0.,1.,0.));\n#4 = TRIANGULATED_FACE('arc.tri.flange',(#1,#2,#3));\nENDSEC;\nEND-ISO-10303-21;";
    let tri_lift = lift_step(tri_face_step).map_err(|err| err.to_string())?;
    check(tri_lift.mesh.triangle_count() == 1, "expected 1 lifted TRIANGULATED_FACE".to_owned())?;
    check(tri_lift.report.skipped_entities.is_empty(), "expected 0 skipped".to_owned())?;

    let open_mesh = tri_lift.mesh;
    let emitted_open = emit_step_mesh("open_flange", &open_mesh).map_err(|err| err.to_string())?;
    check(
        emitted_open.contains("TESSELLATED_SOLID"),
        "non-watertight mesh should emit TESSELLATED_SOLID".to_owned(),
    )?;
    Ok(())
}

#[test]
fn iges_80_column_compliance_and_inspection() -> Result<(), String> {
    let (arena, solid_id) = build_turbopump_rotor_housing()?;
    let solid = arena.solid(solid_id).map_err(|err| err.to_string())?;
    let iges = emit_iges("rotor_housing", &arena, solid_id).map_err(|err| err.to_string())?;

    for (idx, line) in iges.lines().enumerate() {
        check(
            line.len() == 80 && line.is_ascii(),
            format!("line {} width is {}, expected 80 ASCII", idx.saturating_add(1), line.len()),
        )?;
    }

    let summary = look_iges(&iges).map_err(|err| err.to_string())?;
    check(summary.start_lines == 1, format!("unexpected S lines: {}", summary.start_lines))?;
    check(summary.entity_counts.contains_key(&116), "missing IGES 116 points".to_owned())?;
    check(summary.entity_counts.contains_key(&110), "missing IGES 110 lines".to_owned())?;
    check(summary.entity_counts.contains_key(&128), "missing IGES 128 surfaces".to_owned())?;
    check(summary.entity_counts.contains_key(&402), "missing IGES 402 group".to_owned())?;
    let bounds = summary.bounds.ok_or_else(|| "missing IGES bounds".to_owned())?;
    check(
        aabb_approx_eq(bounds, solid.aabb, 1e-7),
        format!("IGES bounds {bounds:?} != solid AABB {:?}", solid.aabb),
    )?;

    let short_line = format!("too short\n{iges}");
    check(look_iges(&short_line).is_err(), "expected short IGES record error".to_owned())?;
    let bad_term = iges.replace("T      1", "T      9");
    check(look_iges(&bad_term).is_err(), "expected IGES sequence mismatch error".to_owned())?;
    let broken_128 = iges.replace(
        "128,1,1,1,1,0,0,1,0,0,0,0,1,1",
        "128,1,1,1,1,0,0,1,0,0,0,0,1,0",
    );
    if broken_128 != iges {
        check(look_iges(&broken_128).is_err(), "expected non-monotonic IGES 128 knot error".to_owned())?;
    }
    let neg_weight = iges.replace("128,1,1,1,1,0,0,1,0,0,0,0,1,1,0,0,1,1,1,1,1,1", "128,1,1,1,1,0,0,1,0,0,0,0,1,1,0,0,1,1,0,1,1,1");
    if neg_weight != iges {
        check(look_iges(&neg_weight).is_err(), "expected zero IGES 128 weight error".to_owned())?;
    }
    let (cone_arena, cone_id) = build_injector_pintle()?;
    let cone_iges = emit_iges("injector_pintle", &cone_arena, cone_id).map_err(|err| err.to_string())?;
    let cone_summary = look_iges(&cone_iges).map_err(|err| err.to_string())?;
    check(cone_summary.entity_counts.get(&128) == Some(&3), "expected 3 valid IGES 128 surfaces on cone".to_owned())?;
    Ok(())
}

#[test]
fn ply_and_3mf_lossless_round_trip_and_xyz_stats() -> Result<(), String> {
    let (arena, solid_id) = build_injector_pintle()?;
    let orig = tessellate_solid(&arena, solid_id, TessOptions::default()).map_err(|err| err.to_string())?;
    let orig_vol = orig.signed_volume().map_err(|err| err.to_string())?;
    let orig_aabb = orig.aabb().map_err(|err| err.to_string())?;

    let ply = emit_ply_ascii(&orig).map_err(|err| err.to_string())?;
    let ply_info = lift_ply_ascii(&ply).map_err(|err| err.to_string())?;
    check(
        ply_info.vertex_count == orig.vertex_count(),
        "PLY vertex count mismatch".to_owned(),
    )?;
    check(
        ply_info.face_count == orig.triangle_count(),
        "PLY face count mismatch".to_owned(),
    )?;
    check(ply_info.watertight.is_watertight, "PLY round-trip not watertight".to_owned())?;
    let ply_vol = ply_info.mesh.signed_volume().map_err(|err| err.to_string())?;
    check(approx_eq(orig_vol, ply_vol, 1e-8), format!("PLY vol {ply_vol} != {orig_vol}"))?;
    check(aabb_approx_eq(orig_aabb, ply_info.bounds, 1e-8), "PLY AABB mismatch".to_owned())?;

    let bad_ply = "ply\nformat ascii 1.0\nelement vertex 1\nend_header\n0 0\n";
    check(lift_ply_ascii(bad_ply).is_err(), "expected malformed PLY rejection".to_owned())?;
    let bad_ply_magic = "notply\nformat ascii 1.0\n";
    check(lift_ply_ascii(bad_ply_magic).is_err(), "expected bad PLY magic rejection".to_owned())?;

    let xml = emit_3mf_model("injector_pintle", &orig).map_err(|err| err.to_string())?;
    let parsed = parse_3mf_model(&xml).map_err(|err| err.to_string())?;
    check(parsed.unit == "millimeter", format!("unexpected 3MF unit {}", parsed.unit))?;
    check(
        parsed.metadata.get("ArcVersion").map(String::as_str) == Some(CODEC_VERSION),
        "3MF missing ArcVersion 0.1.0".to_owned(),
    )?;
    check(
        parsed.metadata.get("Application").map(String::as_str) == Some(GENERATOR),
        "3MF missing Application generator".to_owned(),
    )?;
    let digest_ok = parsed
        .metadata
        .get("GeometryDigest")
        .is_some_and(|d| d.starts_with("blake3:"));
    check(digest_ok, "3MF missing blake3 GeometryDigest".to_owned())?;
    let parsed_vol = parsed.mesh.signed_volume().map_err(|err| err.to_string())?;
    check(approx_eq(orig_vol, parsed_vol, 1e-8), "3MF volume mismatch".to_owned())?;
    let parsed_aabb = parsed.mesh.aabb().map_err(|err| err.to_string())?;
    check(aabb_approx_eq(orig_aabb, parsed_aabb, 1e-8), "3MF AABB mismatch".to_owned())?;

    let tampered = xml.replace("<vertex x=\"0\" ", "<vertex x=\"0.5\" ");
    let final_tampered = if tampered == xml {
        xml.replace("v1=\"0\" v2=\"", "v1=\"1\" v2=\"")
    } else {
        tampered
    };
    check(
        matches!(parse_3mf_model(&final_tampered), Err(StepError::DigestMismatch { .. })),
        "expected DigestMismatch on tampered 3MF".to_owned(),
    )?;

    let mut scan_pts = Vec::new();
    for k in 0..16_u32 {
        let angle = f64::from(k) * std::f64::consts::TAU / 16.0;
        scan_pts.push(Vec3::new(0.05 * angle.cos(), 0.05 * angle.sin(), 0.02));
    }
    scan_pts.push(Vec3::new(0.95, 0.0, 0.02));
    let xyz = emit_xyz(&scan_pts).map_err(|err| err.to_string())?;
    let (lifted_pts, stats) = parse_xyz(&xyz, 2.0).map_err(|err| err.to_string())?;
    check(lifted_pts.len() == scan_pts.len(), "XYZ count mismatch".to_owned())?;
    check(stats.point_count == scan_pts.len(), "XYZ stats count mismatch".to_owned())?;
    check(stats.outlier_count == 1, format!("expected 1 outlier, got {}", stats.outlier_count))?;
    check(
        approx_eq(stats.bounds.max.x, 0.95, 1e-9),
        format!("unexpected XYZ max x {}", stats.bounds.max.x),
    )?;
    check(parse_xyz("1.0 2.0\n", 2.0).is_err(), "expected malformed XYZ error".to_owned())?;
    Ok(())
}

#[test]
fn every_format_is_known_by_its_first_bytes() -> Result<(), String> {
    let (arena, solid_id) = build_turbopump_rotor_housing()?;
    let mesh = tessellate_solid(&arena, solid_id, TessOptions::default()).map_err(|err| err.to_string())?;
    let step = emit_step_solid("housing", &arena, solid_id, TessOptions::default())
        .map_err(|err| err.to_string())?;
    let iges = emit_iges("housing", &arena, solid_id).map_err(|err| err.to_string())?;
    let ply = emit_ply_ascii(&mesh).map_err(|err| err.to_string())?;
    let xyz = emit_xyz(&[Vec3::new(0.01, 0.02, 0.03), Vec3::new(0.04, 0.05, 0.06)])
        .map_err(|err| err.to_string())?;
    let mf = emit_3mf_model("housing", &mesh).map_err(|err| err.to_string())?;

    let cases = [
        ("cad/housing.step", step.as_str(), "step"),
        ("cad/housing.stp", step.as_str(), "step"),
        ("cad/housing.igs", iges.as_str(), "iges"),
        ("scan/housing.ply", ply.as_str(), "ply"),
        ("scan/cloud.xyz", xyz.as_str(), "xyz"),
        ("print/housing.3mf", mf.as_str(), "3mf"),
    ];
    for (path, content, expected) in cases {
        for path in [path, "no_ending"] {
            let row = detect(&FORMATS, path, content.as_bytes()).ok_or(format!("{path}: no format"))?;
            check(row.name == expected, format!("{path}: {} is not {expected}", row.name))?;
            let read = row.read.ok_or(format!("{expected}: no reader"))?;
            let found = read(content.as_bytes())?;
            check(found.count > 0, format!("{path}: nothing was read"))?;
        }
    }
    check(detect(&FORMATS, "part.iges", b"").is_some_and(|row| row.name == "iges"), "by ending".to_owned())?;
    check(detect(&FORMATS, "blob.bin", &[0x00, 0xff, 0x10]).is_none(), "a blob has no format".to_owned())?;
    Ok(())
}

#[test]
fn threemf_parser_ignores_suffixed_attribute_names() -> Result<(), String> {
    let (arena, solid_id) = build_injector_pintle()?;
    let orig = tessellate_solid(&arena, solid_id, TessOptions::default()).map_err(|err| err.to_string())?;
    let xml = emit_3mf_model("pintle", &orig).map_err(|err| err.to_string())?;
    let with_prefix = xml.replace(
        "<model unit=\"millimeter\"",
        "<model custom_unit=\"inch\" unit=\"millimeter\"",
    );
    let parsed = parse_3mf_model(&with_prefix).map_err(|err| err.to_string())?;
    check(
        parsed.unit == "millimeter",
        format!("expected millimeter, got {}", parsed.unit),
    )?;
    Ok(())
}

#[test]
fn iges_step_threemf_handle_control_chars_and_long_names() -> Result<(), String> {
    let (arena, solid_id) = build_injector_pintle()?;
    let orig = tessellate_solid(&arena, solid_id, TessOptions::default()).map_err(|err| err.to_string())?;
    check(
        emit_3mf_model("bad\nname", &orig).is_err(),
        "3MF must reject control characters in model name".to_owned(),
    )?;
    check(
        emit_iges("bad\nname", &arena, solid_id).is_err(),
        "IGES must reject control characters in name".to_owned(),
    )?;
    let long_name = "injector_pintle_housing_rev_c_long_ascii_identifier";
    let iges = emit_iges(long_name, &arena, solid_id).map_err(|err| err.to_string())?;
    for line in iges.lines() {
        check(line.len() == 80, format!("IGES line width {} != 80", line.len()))?;
    }
    let step = emit_step_solid("part\n'quoted", &arena, solid_id, TessOptions::default())
        .map_err(|err| err.to_string())?;
    check(
        step.contains("FILE_NAME('part ''quoted.stp'"),
        "STEP FILE_NAME must escape single quote and sanitize newline".to_owned(),
    )?;
    Ok(())
}
