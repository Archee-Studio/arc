use arc_kernel::geom::{BrepArena, TopoId, Transform3};
use arc_kernel::mesh::TessOptions;
use arc_cad::mcad::{
    emit_step_with_pmi, import_step_pmi, lift_step, look_step, validate_pmi, PmiBundle, PmiDatum,
    PmiDimension, PmiGdt, PmiGdtKind, PmiModifier, PmiSurfaceFinish, PmiTolerance, StepError,
};

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg)
    }
}

fn topo(scope: &str, key: &str) -> Result<TopoId, String> {
    TopoId::derive("arc.step.pmi.test.0.1.0", scope, key).map_err(|err| err.to_string())
}

fn build_rotor_hub() -> Result<(BrepArena, arc_kernel::geom::SolidId, PmiBundle), String> {
    let mut arena = BrepArena::new();
    let solid_id = arena
        .make_tube("turbopump.rotor_hub.0.1.0", 0.020, 0.048, 0.060, Transform3::IDENTITY)
        .map_err(|err| err.to_string())?;

    let bore = topo("face", "hub_bore_40")?;
    let face_a = topo("face", "datum_face_a")?;
    let axis_b = topo("face", "datum_axis_b")?;
    let flange = topo("face", "mounting_flange")?;
    let journal = topo("face", "bearing_journal")?;

    let pmi = PmiBundle {
        dimensions: vec![
            PmiDimension {
                id: "D1".to_owned(),
                topo_id: bore,
                nominal_mm: 40.0,
                tolerance: PmiTolerance::IsoFit {
                    class: "H7/k6".to_owned(),
                    upper_um: 25.0,
                    lower_um: 0.0,
                },
                norm_ref: Some("ISO 286-1".to_owned()),
            },
            PmiDimension {
                id: "D2".to_owned(),
                topo_id: flange,
                nominal_mm: 60.0,
                tolerance: PmiTolerance::Symmetric(0.05),
                norm_ref: Some("ISO 2768-m".to_owned()),
            },
            PmiDimension {
                id: "D3".to_owned(),
                topo_id: journal,
                nominal_mm: 96.0,
                tolerance: PmiTolerance::Asymmetric {
                    upper_mm: 0.03,
                    lower_mm: -0.01,
                },
                norm_ref: None,
            },
        ],
        datums: vec![
            PmiDatum {
                label: "A".to_owned(),
                topo_id: face_a,
            },
            PmiDatum {
                label: "B".to_owned(),
                topo_id: axis_b,
            },
        ],
        gdts: vec![
            PmiGdt {
                id: "G1".to_owned(),
                topo_id: face_a,
                kind: PmiGdtKind::Flatness,
                tolerance_mm: 0.01,
                modifier: PmiModifier::Rfs,
                datums: vec![],
                norm_ref: Some("ISO 1101".to_owned()),
            },
            PmiGdt {
                id: "G2".to_owned(),
                topo_id: bore,
                kind: PmiGdtKind::Position,
                tolerance_mm: 0.05,
                modifier: PmiModifier::Mmc,
                datums: vec!["A".to_owned(), "B".to_owned()],
                norm_ref: Some("ASME Y14.5".to_owned()),
            },
            PmiGdt {
                id: "G3".to_owned(),
                topo_id: bore,
                kind: PmiGdtKind::Cylindricity,
                tolerance_mm: 0.008,
                modifier: PmiModifier::Rfs,
                datums: vec![],
                norm_ref: None,
            },
            PmiGdt {
                id: "G4".to_owned(),
                topo_id: flange,
                kind: PmiGdtKind::Perpendicularity,
                tolerance_mm: 0.02,
                modifier: PmiModifier::Rfs,
                datums: vec!["A".to_owned()],
                norm_ref: None,
            },
            PmiGdt {
                id: "G5".to_owned(),
                topo_id: flange,
                kind: PmiGdtKind::Parallelism,
                tolerance_mm: 0.015,
                modifier: PmiModifier::Lmc,
                datums: vec!["A".to_owned()],
                norm_ref: None,
            },
            PmiGdt {
                id: "G6".to_owned(),
                topo_id: journal,
                kind: PmiGdtKind::CircularRunout,
                tolerance_mm: 0.012,
                modifier: PmiModifier::Rfs,
                datums: vec!["B".to_owned()],
                norm_ref: None,
            },
            PmiGdt {
                id: "G7".to_owned(),
                topo_id: journal,
                kind: PmiGdtKind::TotalRunout,
                tolerance_mm: 0.025,
                modifier: PmiModifier::Rfs,
                datums: vec!["A".to_owned(), "B".to_owned()],
                norm_ref: None,
            },
        ],
        finishes: {
            let mut list = vec![
                PmiSurfaceFinish {
                    topo_id: bore,
                    ra_um: 0.4,
                    rz_um: Some(1.6),
                },
                PmiSurfaceFinish {
                    topo_id: face_a,
                    ra_um: 0.8,
                    rz_um: None,
                },
            ];
            list.sort_by_key(|a| a.topo_id.to_hex());
            list
        },
    };
    Ok((arena, solid_id, pmi))
}

#[test]
fn turbopump_rotor_hub_pmi_round_trip_and_blake3_determinism() -> Result<(), String> {
    let (arena, solid_id, pmi) = build_rotor_hub()?;
    validate_pmi(&pmi).map_err(|err| err.to_string())?;

    let opts = TessOptions::default();
    let step_a = emit_step_with_pmi("turbopump_rotor_hub", &arena, solid_id, opts, &pmi)
        .map_err(|err| err.to_string())?;

    let mut permuted = pmi.clone();
    permuted.dimensions.reverse();
    permuted.datums.reverse();
    permuted.gdts.reverse();
    permuted.finishes.reverse();
    let step_b = emit_step_with_pmi("turbopump_rotor_hub", &arena, solid_id, opts, &permuted)
        .map_err(|err| err.to_string())?;

    let hash_a = blake3::hash(step_a.as_bytes()).to_hex().to_string();
    let hash_b = blake3::hash(step_b.as_bytes()).to_hex().to_string();
    check(hash_a == hash_b, format!("BLAKE3 mismatch: {hash_a} != {hash_b}"))?;
    check(step_a == step_b, "STEP AP242 PMI emit must be byte-identical".to_owned())?;

    let required_entities = [
        "DIMENSIONAL_SIZE",
        "PLUS_MINUS_TOLERANCE",
        "LIMITS_AND_FITS",
        "DATUM_FEATURE",
        "FLATNESS_TOLERANCE",
        "CYLINDRICITY_TOLERANCE",
        "PERPENDICULARITY_TOLERANCE",
        "PARALLELISM_TOLERANCE",
        "POSITION_TOLERANCE",
        "CIRCULAR_RUNOUT_TOLERANCE",
        "TOTAL_RUNOUT_TOLERANCE",
        "SURFACE_TEXTURE_SPECIFICATION",
    ];
    let inspected = look_step(&step_a).map_err(|err| err.to_string())?;
    for name in required_entities {
        check(
            inspected.entity_counts.contains_key(name),
            format!("missing AP242 PMI entity {name}"),
        )?;
    }

    let lifted = lift_step(&step_a).map_err(|err| err.to_string())?;
    check(
        lifted.report.skipped_entities.is_empty(),
        format!("unexpected skipped entities: {:?}", lifted.report.skipped_entities),
    )?;
    lifted
        .report
        .verify_accounting(inspected.entity_count)
        .map_err(|err| err.to_string())?;

    let imported = import_step_pmi(&step_a).map_err(|err| err.to_string())?;
    check(imported == pmi, "round-tripped PmiBundle must match original exactly".to_owned())?;

    Ok(())
}

#[test]
fn pmi_validation_rejects_invalid_specs() -> Result<(), String> {
    let (_arena, _solid_id, base) = build_rotor_hub()?;

    let mut non_pos_sym = base.clone();
    if let Some(dim) = non_pos_sym.dimensions.get_mut(1) {
        dim.tolerance = PmiTolerance::Symmetric(0.0);
    }
    check(
        matches!(validate_pmi(&non_pos_sym), Err(StepError::InvalidPmi { .. })),
        "expected rejection of zero symmetric tolerance".to_owned(),
    )?;

    let mut nan_nominal = base.clone();
    if let Some(dim) = nan_nominal.dimensions.get_mut(0) {
        dim.nominal_mm = f64::NAN;
    }
    check(
        matches!(validate_pmi(&nan_nominal), Err(StepError::NonFiniteValue { .. })),
        "expected rejection of NaN nominal".to_owned(),
    )?;

    let mut bad_asym = base.clone();
    if let Some(dim) = bad_asym.dimensions.get_mut(2) {
        dim.tolerance = PmiTolerance::Asymmetric {
            upper_mm: -0.05,
            lower_mm: 0.01,
        };
    }
    check(
        matches!(validate_pmi(&bad_asym), Err(StepError::InvalidPmi { .. })),
        "expected rejection of upper_mm < lower_mm".to_owned(),
    )?;

    let mut bad_fit = base.clone();
    if let Some(dim) = bad_fit.dimensions.get_mut(0) {
        dim.tolerance = PmiTolerance::IsoFit {
            class: "H7/k6".to_owned(),
            upper_um: -5.0,
            lower_um: 10.0,
        };
    }
    check(
        matches!(validate_pmi(&bad_fit), Err(StepError::InvalidPmi { .. })),
        "expected rejection of iso fit upper_um < lower_um".to_owned(),
    )?;

    let mut flatness_with_datum = base.clone();
    if let Some(gdt) = flatness_with_datum.gdts.get_mut(0) {
        gdt.datums = vec!["A".to_owned()];
    }
    check(
        matches!(validate_pmi(&flatness_with_datum), Err(StepError::InvalidPmi { .. })),
        "expected rejection of datum on flatness".to_owned(),
    )?;

    let mut position_no_datum = base.clone();
    if let Some(gdt) = position_no_datum.gdts.get_mut(1) {
        gdt.datums.clear();
    }
    check(
        matches!(validate_pmi(&position_no_datum), Err(StepError::InvalidPmi { .. })),
        "expected rejection of position without datum".to_owned(),
    )?;

    let mut unknown_datum = base.clone();
    if let Some(gdt) = unknown_datum.gdts.get_mut(1) {
        gdt.datums = vec!["Z".to_owned()];
    }
    check(
        matches!(validate_pmi(&unknown_datum), Err(StepError::InvalidPmi { .. })),
        "expected rejection of undeclared datum Z".to_owned(),
    )?;

    let mut bad_ra = base.clone();
    if let Some(finish) = bad_ra.finishes.get_mut(0) {
        finish.ra_um = 0.0;
    }
    check(
        matches!(validate_pmi(&bad_ra), Err(StepError::InvalidPmi { .. })),
        "expected rejection of zero Ra".to_owned(),
    )?;

    let mut bad_rz = base.clone();
    if let Some(finish) = bad_rz.finishes.get_mut(0) {
        finish.rz_um = Some(-1.0);
    }
    check(
        matches!(validate_pmi(&bad_rz), Err(StepError::InvalidPmi { .. })),
        "expected rejection of negative Rz".to_owned(),
    )?;

    let mut unsorted = base.clone();
    unsorted.datums.reverse();
    check(
        matches!(validate_pmi(&unsorted), Err(StepError::InvalidPmi { .. })),
        "expected rejection of unsorted datums".to_owned(),
    )?;

    Ok(())
}

#[test]
fn import_step_pmi_rejects_dangling_or_missing_tolerance() -> Result<(), String> {
    let missing_tol = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#1 = DIMENSIONAL_SIZE('D1','arc.topo.0000000000000000000000000000000000000000000000000000000000000001',40.,$);\nENDSEC;\nEND-ISO-10303-21;";
    check(
        matches!(import_step_pmi(missing_tol), Err(StepError::InvalidPmi { .. })),
        "expected rejection of DIMENSIONAL_SIZE without tolerance".to_owned(),
    )?;

    let dangling_datum = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#1 = POSITION_TOLERANCE('G1','arc.topo.0000000000000000000000000000000000000000000000000000000000000001',0.05,'MMC',(#99),$);\nENDSEC;\nEND-ISO-10303-21;";
    check(
        matches!(import_step_pmi(dangling_datum), Err(StepError::InvalidPmi { .. })),
        "expected rejection of dangling datum reference".to_owned(),
    )?;

    let dup_tol = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\nENDSEC;\nDATA;\n#1 = DIMENSIONAL_SIZE('D1','arc.topo.0000000000000000000000000000000000000000000000000000000000000001',40.,$);\n#2 = PLUS_MINUS_TOLERANCE('SYM',#1,0.05,$);\n#3 = PLUS_MINUS_TOLERANCE('SYM',#1,0.1,$);\nENDSEC;\nEND-ISO-10303-21;";
    check(
        matches!(import_step_pmi(dup_tol), Err(StepError::InvalidPmi { .. })),
        "expected rejection of duplicate tolerance on same DIMENSIONAL_SIZE".to_owned(),
    )?;

    Ok(())
}

#[test]
fn pmi_diff_reports_surface_finish_changes() -> Result<(), String> {
    let (_arena, _solid_id, before) = build_rotor_hub()?;
    let mut after = before.clone();
    if let Some(first) = after.finishes.first_mut() {
        first.ra_um = 0.2;
        first.rz_um = Some(0.8);
    }
    let report = arc_cad::mcad::pmi_diff::diff_pmi_bundles(&before, &after);
    check(!report.identical, "finish change must not be identical".to_owned())?;
    check(report.breaking_count >= 1, "tightened finish must be breaking".to_owned())?;

    let mut removed = before.clone();
    let _ = removed.finishes.pop();
    let rem_report = arc_cad::mcad::pmi_diff::diff_pmi_bundles(&before, &removed);
    check(rem_report.breaking_count == 1, "removed finish must be breaking".to_owned())?;

    let same_report = arc_cad::mcad::pmi_diff::diff_pmi_bundles(&before, &before);
    check(same_report.identical, "identical bundles must report identical".to_owned())?;

    let mut nan_bundle = before.clone();
    if let Some(first) = nan_bundle.finishes.first_mut() {
        first.ra_um = f64::NAN;
    }
    let nan_report = arc_cad::mcad::pmi_diff::diff_pmi_bundles(&nan_bundle, &nan_bundle);
    check(!nan_report.identical, "NaN finish must not compare identical".to_owned())?;
    Ok(())
}
