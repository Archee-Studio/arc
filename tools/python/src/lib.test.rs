use super::*;
use acadrust::CadDocument;
use acadrust::entities::{EntityType, Line};
use acadrust::types::Vector3;

fn sample_dxf() -> Result<Vec<u8>, String> {
    let mut doc = CadDocument::new();
    let line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(50.0, 25.0, 0.0));
    doc.add_entity(EntityType::Line(line))
        .map_err(|err| err.to_string())?;
    DxfWriter::new(&doc)
        .write_to_vec()
        .map_err(|err| err.to_string())
}

#[test]
fn round_trip_dxf_dwg_dxf() -> Result<(), String> {
    let dxf = sample_dxf()?;
    let dwg = convert_dxf_to_dwg(&dxf)?;
    if !dwg.starts_with(b"AC10") {
        return Err("converted DWG missing AC10 header".to_owned());
    }
    let back = convert_dwg_to_dxf(&dwg)?;
    let parsed = DxfReader::from_reader(Cursor::new(back))
        .and_then(DxfReader::read)
        .map_err(|err| err.to_string())?;
    let lines = parsed
        .entities()
        .filter(|entity| matches!(entity, EntityType::Line(_)))
        .count();
    if lines != 1 {
        return Err(format!("expected 1 line after round-trip, got {lines}"));
    }
    Ok(())
}

#[test]
fn rejects_invalid_and_pdf_bytes() {
    assert!(convert_dwg_to_dxf(b"%PDF-1.7").is_err());
    assert!(convert_dwg_to_dxf(b"not a dwg").is_err());
    assert!(convert_dwg_to_dxf(b"AC10").is_err());
    assert!(convert_dwg_to_dxf(b"").is_err());
    assert!(convert_dxf_to_dwg(b"%PDF-1.7").is_err());
    assert!(convert_dxf_to_dwg(b"").is_err());
    assert!(convert_dxf_to_dwg(b"AC1032").is_err());
    assert!(convert_dxf_to_dwg(b"not a valid dxf file").is_err());
}

#[test]
fn probe_and_review_json_round_trip() -> Result<(), String> {
    let dxf = sample_dxf()?;
    let dwg = convert_dxf_to_dwg(&dxf)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| err.to_string())?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("arc-python-test-{stamp}"));
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let path = dir.join("sample.dwg");
    let run = (|| -> Result<(), String> {
        std::fs::write(&path, &dwg).map_err(|err| err.to_string())?;
        let path_str = path.to_string_lossy().into_owned();
        let probed = probe_drawing_json(&path_str, "layers")?;
        let rows: serde_json::Value =
            serde_json::from_str(&probed).map_err(|err| err.to_string())?;
        if !rows.is_array() {
            return Err("expected probe JSON array".to_owned());
        }
        let reviewed = review_drawing_json(&path_str)?;
        let summary: serde_json::Value =
            serde_json::from_str(&reviewed).map_err(|err| err.to_string())?;
        if !summary.is_object() || summary.get("findings").is_none() {
            return Err("expected review JSON object with findings".to_owned());
        }
        if probe_drawing_json(&path_str, "bogus").is_ok() {
            return Err("expected unknown probe kind to fail".to_owned());
        }
        Ok(())
    })();
    let _removed = std::fs::remove_dir_all(&dir);
    run
}

fn sample_step(name: &str, shift_x: f64, radius: f64) -> Result<Vec<u8>, String> {
    let block = Shape::Extrude {
        outline: Outline::polygon(&[(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)]),
        length: 30.0,
    };
    let bore = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, radius), (0.0, radius)]),
        sweep: std::f64::consts::TAU,
    };
    let body = Body {
        path: name.to_owned(),
        leaves: vec![
            Leaf::new("plate", block, Pose::shift(V3::new(shift_x, 0.0, 0.0))),
            Leaf::new(
                "bore",
                bore,
                Pose::new(V3::new(shift_x + 15.0, 0.0, -20.0), V3::Z, V3::X),
            )
            .hole(),
        ],
    };
    let skin = arc_mesh::whole(&body, arc_mesh::FINE).map_err(|err| err.to_string())?;
    let solid = arc_mesh::brep(&skin);
    arc_mesh::step(name, &[(name.to_owned(), solid)]).map_err(|err| err.to_string())
}

#[test]
fn step_to_glb_svg_and_inspect() -> Result<(), String> {
    let raw = sample_step("bracket", 0.0, 4.0)?;
    let glb = convert_step_to_glb(&raw)?;
    if glb.get(..4) != Some(b"glTF".as_slice()) || !glb.len().is_multiple_of(4) {
        return Err("expected valid GLB output".to_owned());
    }
    let svg = convert_step_to_svg(&raw)?;
    if !svg.starts_with("<svg ") || !svg.ends_with("</svg>") {
        return Err("expected valid SVG silhouette".to_owned());
    }
    let summary_raw = inspect_step_json(&raw)?;
    let summary: serde_json::Value =
        serde_json::from_str(&summary_raw).map_err(|err| err.to_string())?;
    if summary
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .is_none()
    {
        return Err("missing STEP schema".to_owned());
    }
    let cylinders = summary
        .get("cylinders")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "missing cylinders array".to_owned())?;
    if cylinders.len() != 1 {
        return Err(format!("expected 1 cylinder, got {}", cylinders.len()));
    }
    let total_faces = summary
        .get("faces")
        .and_then(|faces| faces.get("total"))
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| "missing face count".to_owned())?;
    if total_faces != 7 {
        return Err(format!("expected 7 faces, got {total_faces}"));
    }
    Ok(())
}

#[test]
fn step_clash_and_errors() -> Result<(), String> {
    let first = sample_step("bracket_a", 0.0, 4.0)?;
    let overlapping = sample_step("bracket_b", 10.0, 4.0)?;
    let clear = sample_step("bracket_c", 40.0, 4.0)?;

    let hits_raw = clash_step_json(&first, &overlapping, 0.05)?;
    let hits: serde_json::Value = serde_json::from_str(&hits_raw).map_err(|err| err.to_string())?;
    if hits.as_array().map(Vec::len) != Some(1) {
        return Err(format!("expected 1 clash, got {hits_raw}"));
    }

    let empty_raw = clash_step_json(&first, &clear, 0.05)?;
    let empty: serde_json::Value =
        serde_json::from_str(&empty_raw).map_err(|err| err.to_string())?;
    if empty.as_array().map(Vec::len) != Some(0) {
        return Err(format!("expected 0 clashes, got {empty_raw}"));
    }

    if convert_step_to_glb(b"%PDF-1.7").is_ok()
        || convert_step_to_svg(b"not step").is_ok()
        || inspect_step_json(b"").is_ok()
        || clash_step_json(&first, &clear, -1.0).is_ok()
    {
        return Err("expected invalid STEP inputs to fail".to_owned());
    }
    Ok(())
}

fn write_temp_arcl(label: &str, source: &str) -> Result<(std::path::PathBuf, String), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| err.to_string())?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("arc-python-{label}-{stamp}"));
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let path = dir.join("sweep.arcl");
    std::fs::write(&path, source).map_err(|err| err.to_string())?;
    let path_str = path.to_string_lossy().into_owned();
    Ok((dir, path_str))
}

#[test]
fn hundred_row_lenient_batch_completes_with_infeasible_rows() -> Result<(), String> {
    let source = "arc 0.1.0\n\
part plate {\n\
  in w = 40 mm\n\
  material = \"steel\"\n\
  h = 10 mm\n\
  body = block { length = w, width = 20 mm, height = h }\n\
  mass = 0.5 kg\n\
  volume = w * 20 mm * h\n\
  ratio = w / h\n\
  check w >= 25 mm\n\
}\n";
    let (dir, file) = write_temp_arcl("batch-lenient", source)?;
    let run = (|| -> Result<(), String> {
        let exp = Arc::new(Experiment::open(file, &[], None).map_err(|e| e.to_string())?);
        let widths: Vec<f64> = (0..100).map(|i| 10.0 + f64::from(i)).collect();
        let columns = vec![Column {
            path: "w".to_owned(),
            values: widths,
            unit: "mm".to_owned(),
        }];
        let outputs = vec![("plate.ratio".to_owned(), String::new())];
        let (passed, unchecked, data, errors) =
            report::run_batch(&exp, Vec::new(), &columns, &outputs, BatchMode::Lenient)
                .map_err(|(_, msg)| msg)?;
        if passed.len() != 100 || errors.len() != 100 || unchecked.len() != 800 {
            return Err(format!(
                "expected 100 rows, got passed={} errors={} unchecked_bytes={}",
                passed.len(),
                errors.len(),
                unchecked.len()
            ));
        }
        let ratios = data
            .first()
            .ok_or_else(|| "missing output column".to_owned())?;
        if ratios.len() != 800 {
            return Err(format!("expected 800 output bytes, got {}", ratios.len()));
        }
        let failed_count = passed.iter().filter(|&&b| b == 0).count();
        let passed_count = passed.iter().filter(|&&b| b == 1).count();
        if failed_count != 15 || passed_count != 85 {
            return Err(format!(
                "expected 15 failed and 85 passed rows, got {failed_count} failed / {passed_count} passed"
            ));
        }

        let bad_outputs = vec![("plate.missing_fact".to_owned(), String::new())];
        let strict_res =
            report::run_batch(&exp, Vec::new(), &columns, &bad_outputs, BatchMode::Strict);
        if !matches!(strict_res, Err((Some(0), _))) {
            return Err("expected strict mode to abort on row 0".to_owned());
        }
        let (l_passed, _, l_data, l_errors) =
            report::run_batch(&exp, Vec::new(), &columns, &bad_outputs, BatchMode::Lenient)
                .map_err(|(_, msg)| msg)?;
        if l_passed.len() != 100 || l_errors.iter().filter(|e| e.is_some()).count() != 100 {
            return Err(
                "expected lenient mode to complete all 100 rows with error messages".to_owned(),
            );
        }
        let first_val = l_data
            .first()
            .and_then(|bytes| bytes.get(..8))
            .and_then(|s| s.try_into().ok())
            .map(f64::from_ne_bytes)
            .unwrap_or(0.0);
        if !first_val.is_nan() {
            return Err(format!(
                "expected NaN for failed output cell, got {first_val}"
            ));
        }

        let model = exp
            .solve(vec![Parameter {
                path: "w".to_owned(),
                value: 12.0,
                unit: "mm".to_owned(),
            }])
            .map_err(|e| e.to_string())?;
        let diag: serde_json::Value =
            serde_json::from_str(&report::diagnostics_json(&model)?).map_err(|e| e.to_string())?;
        if diag.get("pass").and_then(serde_json::Value::as_bool) != Some(false) {
            return Err(format!("expected failing diagnostics: {diag}"));
        }
        let diag_entries = diag
            .get("diagnostics")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "missing diagnostics array".to_owned())?;
        if diag_entries.is_empty()
            || diag_entries
                .first()
                .and_then(|e| e.get("code"))
                .and_then(serde_json::Value::as_str)
                .is_none()
        {
            return Err(format!("expected coded diagnostic entry: {diag}"));
        }
        let bom: serde_json::Value =
            serde_json::from_str(&report::bom_json(&model)?).map_err(|e| e.to_string())?;
        if bom
            .get("total_instances")
            .and_then(serde_json::Value::as_u64)
            != Some(1)
        {
            return Err(format!("expected 1 BOM instance: {bom}"));
        }
        let mass: serde_json::Value = serde_json::from_str(&report::mass_properties_json(&model)?)
            .map_err(|e| e.to_string())?;
        let total_mass = mass
            .get("total_mass_kg")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        if (total_mass - 0.5).abs() > 1e-6 {
            return Err(format!("expected 0.5 kg mass, got {mass}"));
        }
        let _clashes = report::clashes_json(&model)?;
        let _proofs = report::proofs_json(&model)?;
        Ok(())
    })();
    let _removed = std::fs::remove_dir_all(&dir);
    run
}
