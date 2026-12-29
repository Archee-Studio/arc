use std::collections::BTreeSet;

use arc_cad::bim::{
    BimError, BuildingModel, CrossSection, DEFAULT_CLASH_TOL_M, DEFAULT_GAMMA_M, ElementKind,
    ElementSpec, IFC_SCHEMA_VERSION, MaterialGrade, NORM_EC3_AXIAL, NORM_TCVN_SLENDERNESS,
    compute_quantities, detect_clashes, emit_ifc4, looks_ifc4, min_clearance_to_other,
    validate_ifc_guid, verify_axial, verify_model, verify_slenderness, write_ifc4,
};
use arc_kernel::geom::Vec3;
use arc_sys::fs::{Fs, MemFs};

fn col_section() -> CrossSection {
    CrossSection::HSection { depth_m: 0.400, width_m: 0.400, web_t_m: 0.013, flange_t_m: 0.021 }
}

fn beam_section() -> CrossSection {
    CrossSection::HSection { depth_m: 0.400, width_m: 0.300, web_t_m: 0.011, flange_t_m: 0.018 }
}

fn brace_section() -> CrossSection {
    CrossSection::CircularHollow { outer_d_m: 0.2191, wall_t_m: 0.0082 }
}

fn pipe_section() -> CrossSection {
    CrossSection::CircularHollow { outer_d_m: 0.2191, wall_t_m: 0.0082 }
}

fn slab_section() -> CrossSection {
    CrossSection::RectSolid { width_m: 10.0, depth_m: 10.0 }
}

fn build_launch_service_tower() -> Result<BuildingModel, BimError> {
    let mut model = BuildingModel::new(
        "LaunchServiceTower",
        "Pad39A-FlameTrench",
        "ServiceTower-4S",
    )?;
    let pitch = 5.5_f64;
    let span = 8.0_f64;
    let storey_names = ["L0_PadDeck", "L1_Umbilical", "L2_Gantry", "L3_Fairing"];

    for (idx, name) in storey_names.iter().enumerate() {
        let elev_idx = u32::try_from(idx)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        model.add_storey(u64::from(elev_idx), name, f64::from(elev_idx) * pitch)?;
    }

    let foundation_id = 1_u64;
    let _fidx = model.add_element(ElementSpec {
        id: foundation_id,
        storey_id: 0,
        name: "FND_MAT_SLAB".to_owned(),
        kind: ElementKind::Slab,
        material: MaterialGrade::C3037,
        section: slab_section(),
        start: Vec3::new(4.0, 4.0, -0.8),
        end: Vec3::new(4.0, 4.0, 0.0),
        k_eff: 1.0,
        axial_force_n: 0.0,
    })?;

    let corners = [
        (0.0, 0.0, "SW"),
        (span, 0.0, "SE"),
        (span, span, "NE"),
        (0.0, span, "NW"),
    ];
    let mut next_id = 10_u64;
    let mut col_ids: Vec<[u64; 4]> = Vec::with_capacity(4);

    for storey in 0_u64..4_u64 {
        let s_u32 = u32::try_from(storey)
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        let z0 = f64::from(s_u32) * pitch;
        let z1 = z0 + pitch;
        let axial_top = 680_000.0 + f64::from(3_u32 - s_u32) * 195_000.0;
        let mut level_cols = [0_u64; 4];

        for (ci, &(cx, cy, tag)) in corners.iter().enumerate() {
            let cid = next_id;
            next_id += 1;
            let _idx = model.add_element(ElementSpec {
                id: cid,
                storey_id: storey,
                name: format!("COL_L{storey}_{tag}"),
                kind: ElementKind::Column,
                material: MaterialGrade::S355,
                section: col_section(),
                start: Vec3::new(cx, cy, z0),
                end: Vec3::new(cx, cy, z1),
                k_eff: 0.85,
                axial_force_n: axial_top,
            })?;
            if storey == 0 {
                model.connect(foundation_id, cid)?;
            } else if let Some(prev_cols) = col_ids.get(usize::try_from(storey - 1)
                .map_err(|err| BimError::Format { detail: err.to_string() })?)
                && let Some(&below_id) = prev_cols.get(ci)
            {
                model.connect(below_id, cid)?;
            }
            if let Some(slot) = level_cols.get_mut(ci) {
                *slot = cid;
            }
        }

        let beam_edges = [
            (0_usize, 1_usize, "S"),
            (1_usize, 2_usize, "E"),
            (2_usize, 3_usize, "N"),
            (3_usize, 0_usize, "W"),
        ];
        let mut level_beams = Vec::with_capacity(4);
        for (a_i, b_i, edge_tag) in beam_edges {
            let Some(&(ax, ay, _)) = corners.get(a_i) else {
                return Err(BimError::IntegerOverflow { context: "corner.a" });
            };
            let Some(&(bx, by, _)) = corners.get(b_i) else {
                return Err(BimError::IntegerOverflow { context: "corner.b" });
            };
            let Some(&col_a) = level_cols.get(a_i) else {
                return Err(BimError::IntegerOverflow { context: "col.a" });
            };
            let Some(&col_b) = level_cols.get(b_i) else {
                return Err(BimError::IntegerOverflow { context: "col.b" });
            };
            let bid = next_id;
            next_id += 1;
            let _idx = model.add_element(ElementSpec {
                id: bid,
                storey_id: storey,
                name: format!("BM_L{storey}_{edge_tag}"),
                kind: ElementKind::Beam,
                material: MaterialGrade::S355,
                section: beam_section(),
                start: Vec3::new(ax, ay, z1),
                end: Vec3::new(bx, by, z1),
                k_eff: 1.0,
                axial_force_n: 120_000.0,
            })?;
            model.connect(col_a, bid)?;
            model.connect(col_b, bid)?;
            level_beams.push(bid);
        }

        for prev_b in 0..level_beams.len() {
            let next_b = (prev_b + 1) % level_beams.len();
            if let (Some(&ba), Some(&bb)) = (level_beams.get(prev_b), level_beams.get(next_b)) {
                model.connect(ba, bb)?;
            }
        }

        let brace_specs = [
            (Vec3::new(0.0, 0.0, z0), Vec3::new(span, 0.0, z1), "SX1"),
            (Vec3::new(span, 0.0, z0), Vec3::new(0.0, 0.0, z1), "SX2"),
            (Vec3::new(0.0, span, z0), Vec3::new(span, span, z1), "NX1"),
            (Vec3::new(span, span, z0), Vec3::new(0.0, span, z1), "NX2"),
        ];
        let mut brace_ids = Vec::with_capacity(4);
        for (start, end, btag) in brace_specs {
            let br_id = next_id;
            next_id += 1;
            let _idx = model.add_element(ElementSpec {
                id: br_id,
                storey_id: storey,
                name: format!("BR_L{storey}_{btag}"),
                kind: ElementKind::Brace,
                material: MaterialGrade::S355,
                section: brace_section(),
                start,
                end,
                k_eff: 0.90,
                axial_force_n: 240_000.0,
            })?;
            brace_ids.push(br_id);
        }
        if let (Some(&sx1), Some(&sx2)) = (brace_ids.first(), brace_ids.get(1)) {
            model.connect(sx1, sx2)?;
        }
        if let (Some(&nx1), Some(&nx2)) = (brace_ids.get(2), brace_ids.get(3)) {
            model.connect(nx1, nx2)?;
        }

        if storey == 0 {
            for &brid in &brace_ids {
                model.connect(foundation_id, brid)?;
            }
        }
        col_ids.push(level_cols);
    }

    let node_eps = 1e-6_f64;
    for i in 0..model.elements.len() {
        for j in (i + 1)..model.elements.len() {
            let (Some(ea), Some(eb)) = (model.elements.get(i), model.elements.get(j)) else {
                continue;
            };
            let shares_node = ea.start.distance(eb.start) <= node_eps
                || ea.start.distance(eb.end) <= node_eps
                || ea.end.distance(eb.start) <= node_eps
                || ea.end.distance(eb.end) <= node_eps;
            if shares_node {
                let id_a = ea.id;
                let id_b = eb.id;
                model.connect(id_a, id_b)?;
            }
        }
    }

    Ok(model)
}

fn check(cond: bool, msg: impl Into<String>) -> Result<(), BimError> {
    if cond {
        Ok(())
    } else {
        Err(BimError::Format { detail: msg.into() })
    }
}

fn check_eq<T: PartialEq + std::fmt::Debug>(
    actual: T,
    expected: T,
    label: &str,
) -> Result<(), BimError> {
    if actual == expected {
        Ok(())
    } else {
        Err(BimError::Format {
            detail: format!("{label}: expected {expected:?}, got {actual:?}"),
        })
    }
}

#[test]
fn clean_four_storey_launch_tower_passes_code_and_clash_checks() -> Result<(), BimError> {
    let model = build_launch_service_tower()?;
    let report = verify_model(&model, DEFAULT_GAMMA_M, DEFAULT_CLASH_TOL_M)?;
    check(report.clashes.is_empty(), format!("clashes: {:?}", report.clashes))?;
    check(report.slenderness.iter().all(|c| c.passed), "slenderness failure")?;
    check(report.axial.iter().all(|c| c.passed), "axial failure")?;
    check(report.all_checks_passed, "all_checks_passed")?;
    check_eq(report.slenderness.len(), 48, "slenderness count")?;
    check_eq(report.axial.len(), 48, "axial count")?;
    for c in &report.slenderness {
        check(c.passed, format!("slenderness failed for {}", c.name))?;
        check_eq(c.norm_ref.canonical_id(), NORM_TCVN_SLENDERNESS.to_owned(), "slender norm")?;
    }
    for c in &report.axial {
        check(c.passed, format!("axial failed for {}", c.name))?;
        check_eq(c.norm_ref.canonical_id(), NORM_EC3_AXIAL.to_owned(), "axial norm")?;
    }
    check_eq(report.takeoff.steel_member_count, 48, "steel member count")?;
    check_eq(report.takeoff.concrete_member_count, 1, "concrete member count")?;

    let col_area = col_section().area_m2()?;
    let bm_area = beam_section().area_m2()?;
    let br_area = brace_section().area_m2()?;
    let brace_len = (8.0_f64.powi(2) + 5.5_f64.powi(2)).sqrt();
    let expected_steel_kg = 16.0 * (col_area * 5.5 + bm_area * 8.0 + br_area * brace_len) * 7850.0;
    check((report.takeoff.total_steel_mass_kg - expected_steel_kg).abs() < 1e-3, "steel mass")?;
    check((report.takeoff.total_concrete_volume_m3 - 80.0).abs() < 1e-6, "concrete vol")?;
    let expected_paint = 16.0
        * (col_section().perimeter_m()? * 5.5
            + beam_section().perimeter_m()? * 8.0
            + brace_section().perimeter_m()? * brace_len);
    check((report.takeoff.total_painted_surface_m2 - expected_paint).abs() < 1e-3, "paint area")?;
    check(min_clearance_to_other(&model, 10)?.is_some(), "expected clearance result")?;
    Ok(())
}

#[test]
fn detects_deliberate_pipe_column_and_brace_clashes() -> Result<(), BimError> {
    let mut model = build_launch_service_tower()?;
    let _p1 = model.add_element(ElementSpec {
        id: 900,
        storey_id: 1,
        name: "PIPE_CRYO_LOX_CLASH_COL".to_owned(),
        kind: ElementKind::Pipe,
        material: MaterialGrade::S355,
        section: pipe_section(),
        start: Vec3::new(-1.0, 0.0, 7.5),
        end: Vec3::new(1.5, 0.0, 7.5),
        k_eff: 1.0,
        axial_force_n: 0.0,
    })?;
    let clashes = detect_clashes(&model, DEFAULT_CLASH_TOL_M)?;
    check(!clashes.is_empty(), "expected pipe-column clash")?;
    check(
        clashes.iter().any(|c| {
            c.name_b == "PIPE_CRYO_LOX_CLASH_COL" || c.name_a == "PIPE_CRYO_LOX_CLASH_COL"
        }),
        "missing PIPE_CRYO_LOX_CLASH_COL in clash report",
    )?;

    let mut brace_model = BuildingModel::new("BraceClashTest", "Pad", "Bay")?;
    brace_model.add_storey(0, "L0", 0.0)?;
    let _br = brace_model.add_element(ElementSpec {
        id: 1,
        storey_id: 0,
        name: "BR_DIAG".to_owned(),
        kind: ElementKind::Brace,
        material: MaterialGrade::S355,
        section: brace_section(),
        start: Vec3::new(0.0, 0.0, 0.0),
        end: Vec3::new(8.0, 0.0, 5.5),
        k_eff: 0.9,
        axial_force_n: 200_000.0,
    })?;
    let _pipe_clear = brace_model.add_element(ElementSpec {
        id: 2,
        storey_id: 0,
        name: "PIPE_CLEAR_CORNER".to_owned(),
        kind: ElementKind::Pipe,
        material: MaterialGrade::S355,
        section: pipe_section(),
        start: Vec3::new(1.0, -1.0, 4.8),
        end: Vec3::new(1.0, 1.0, 4.8),
        k_eff: 1.0,
        axial_force_n: 0.0,
    })?;
    check(
        detect_clashes(&brace_model, DEFAULT_CLASH_TOL_M)?.is_empty(),
        "corner pipe should clear diagonal brace",
    )?;

    let _pipe_hit = brace_model.add_element(ElementSpec {
        id: 3,
        storey_id: 0,
        name: "PIPE_HIT_BRACE".to_owned(),
        kind: ElementKind::Pipe,
        material: MaterialGrade::S355,
        section: pipe_section(),
        start: Vec3::new(4.0, -1.0, 2.75),
        end: Vec3::new(4.0, 1.0, 2.75),
        k_eff: 1.0,
        axial_force_n: 0.0,
    })?;
    let diag_clashes = detect_clashes(&brace_model, DEFAULT_CLASH_TOL_M)?;
    check_eq(diag_clashes.len(), 1, "brace clash count")?;
    let Some(hit) = diag_clashes.first() else {
        return Err(BimError::EmptyModel);
    };
    check_eq(hit.id_a, 1, "clash id_a")?;
    check_eq(hit.id_b, 3, "clash id_b")?;
    check(hit.mesh_contacts > 0, "expected mesh contacts")?;
    Ok(())
}

#[test]
fn catches_slenderness_and_axial_violations_and_bad_gamma_m() -> Result<(), BimError> {
    let mut model = BuildingModel::new("SlendernessCheck", "Pad", "Tower")?;
    model.add_storey(0, "L0", 0.0)?;
    let _c1 = model.add_element(ElementSpec {
        id: 1,
        storey_id: 0,
        name: "COL_SLENDER".to_owned(),
        kind: ElementKind::Column,
        material: MaterialGrade::S355,
        section: col_section(),
        start: Vec3::new(0.0, 0.0, 0.0),
        end: Vec3::new(0.0, 0.0, 14.0),
        k_eff: 1.0,
        axial_force_n: 9_500_000.0,
    })?;
    let slender = verify_slenderness(&model)?;
    check_eq(slender.len(), 1, "slender count")?;
    let Some(sc) = slender.first() else {
        return Err(BimError::EmptyModel);
    };
    check(!sc.passed, "expected slenderness failure")?;
    check(sc.lambda > 120.0, "expected lambda > 120")?;

    let axial = verify_axial(&model, DEFAULT_GAMMA_M)?;
    let Some(ac) = axial.first() else {
        return Err(BimError::EmptyModel);
    };
    check(!ac.passed, "expected axial failure")?;
    check(ac.utilization > 1.0, "expected utilization > 1")?;

    let bad_gm = verify_axial(&model, 0.95);
    check(
        matches!(bad_gm, Err(BimError::InvalidMaterialFactor { .. })),
        "expected InvalidMaterialFactor",
    )?;

    let q = compute_quantities(&model)?;
    check_eq(q.steel_member_count, 1, "steel count")?;
    check_eq(q.concrete_member_count, 0, "concrete count")?;
    Ok(())
}

#[test]
fn ifc4_emit_fs_write_looks_roundtrip_and_determinism() -> Result<(), BimError> {
    let model_a = build_launch_service_tower()?;
    let model_b = build_launch_service_tower()?;

    let mut fs = MemFs::new();
    let art_a = write_ifc4(&model_a, &mut fs, "out/launch_tower_a.ifc")?;
    let art_b = write_ifc4(&model_b, &mut fs, "out/launch_tower_b.ifc")?;
    check_eq(art_a.content.clone(), art_b.content, "deterministic IFC4 content")?;
    check_eq(art_a.digest, art_b.digest, "deterministic IFC4 digest")?;

    let disk_bytes = fs.read("out/launch_tower_a.ifc")?;
    let disk_str = String::from_utf8(disk_bytes)?;
    check_eq(disk_str.clone(), emit_ifc4(&model_a)?, "fs round-trip")?;

    let report = looks_ifc4(&disk_str)?;
    check_eq(report.schema.as_str(), IFC_SCHEMA_VERSION, "schema")?;
    let expected_storeys = vec![
        "L0_PadDeck".to_owned(),
        "L1_Umbilical".to_owned(),
        "L2_Gantry".to_owned(),
        "L3_Fairing".to_owned(),
    ];
    check_eq(report.storey_names, expected_storeys, "storey names")?;
    for (entity, count) in [
        ("IFCPROJECT", 1),
        ("IFCSITE", 1),
        ("IFCBUILDING", 1),
        ("IFCBUILDINGSTOREY", 4),
        ("IFCCOLUMN", 16),
        ("IFCBEAM", 16),
        ("IFCMEMBER", 16),
        ("IFCSLAB", 1),
        ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 4),
        ("IFCEXTRUDEDAREASOLID", 49),
    ] {
        check_eq(report.counts_by_type.get(entity).copied(), Some(count), entity)?;
    }
    check(report.ref_edge_count > 100, "expected ref edges > 100")?;

    let mut unique_guids = BTreeSet::new();
    for guid in &report.guids {
        validate_ifc_guid(guid)?;
        check(unique_guids.insert(guid.clone()), format!("duplicate guid {guid}"))?;
    }
    check_eq(unique_guids.len(), 56, "unique guid count")?;

    let tampered = disk_str.replace(
        "ENDSEC;\nEND-ISO-10303-21;",
        "#99999=IFCCOLUMN('0000000000000000000001',$,'BAD','S355',$,#88888,#88887,'999');\nENDSEC;\nEND-ISO-10303-21;",
    );
    check(
        matches!(
            looks_ifc4(&tampered),
            Err(BimError::DanglingEntityRef { from_id: 99999, target_id: 88888 })
        ),
        "expected DanglingEntityRef",
    )?;

    let bad_schema = disk_str.replace("FILE_SCHEMA(('IFC4'));", "FILE_SCHEMA(('IFC2X3'));");
    check(
        matches!(looks_ifc4(&bad_schema), Err(BimError::InvalidSchema { .. })),
        "expected InvalidSchema",
    )?;

    let quoted_hash = disk_str.replace("'FND_MAT_SLAB'", "'FND_#999999_SLAB'");
    let q_report = looks_ifc4(&quoted_hash)?;
    check_eq(q_report.schema.as_str(), IFC_SCHEMA_VERSION, "quoted hash schema")?;
    Ok(())
}
