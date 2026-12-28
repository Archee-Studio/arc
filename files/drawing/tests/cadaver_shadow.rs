use std::error::Error;
use std::io::Write as _;

use acadrust::entities::{
    Arc, Circle, Dimension, DimensionLinear, EntityType, Insert, Line, LwPolyline, LwVertex, Text,
};
use acadrust::tables::{BlockRecord, Layer};
use acadrust::{CadDocument, DwgWriter, DxfVersion, DxfWriter, Vector2, Vector3};
use arc_drawing::cadaver::{
    DwgVersion, convert_and_roundtrip, export_glb, open_and_summarize, render_svg, shadow_compare,
};

type Done<T> = Result<T, Box<dyn Error>>;

fn write_line(msg: &str) -> Done<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(msg.as_bytes())?;
    out.write_all(b"\n")?;
    Ok(())
}

fn synthetic_doc(version: DxfVersion, scale: f64, include_dim: bool) -> Done<CadDocument> {
    let mut doc = CadDocument::with_version(version);
    for layer_name in ["OUTLINE", "HOLES", "NOTES", "DIMS"] {
        let mut layer = Layer::new(layer_name);
        layer.handle = doc.allocate_handle();
        doc.layers.add(layer)?;
    }

    let mut block = BlockRecord::new("MARKER");
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let owner = block.handle;
    doc.block_records.add(block)?;
    let mut mark_circle = Circle::from_center_radius(Vector3::new(0.0, 0.0, 0.0), 2.5 * scale);
    mark_circle.common.owner_handle = owner;
    doc.add_entity(EntityType::Circle(mark_circle))?;

    for (a, b) in [
        ((0.0, 0.0), (120.0 * scale, 0.0)),
        ((120.0 * scale, 0.0), (120.0 * scale, 80.0 * scale)),
        ((120.0 * scale, 80.0 * scale), (0.0, 80.0 * scale)),
        ((0.0, 80.0 * scale), (0.0, 0.0)),
    ] {
        let mut line = Line::from_points(Vector3::new(a.0, a.1, 0.0), Vector3::new(b.0, b.1, 0.0));
        line.common.layer = "OUTLINE".to_owned();
        doc.add_entity(EntityType::Line(line))?;
    }

    let mut circle = Circle::from_center_radius(
        Vector3::new(30.0 * scale, 40.0 * scale, 0.0),
        12.0 * scale,
    );
    circle.common.layer = "HOLES".to_owned();
    doc.add_entity(EntityType::Circle(circle))?;

    let mut arc = Arc::from_center_radius_angles(
        Vector3::new(90.0 * scale, 40.0 * scale, 0.0),
        10.0 * scale,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    arc.common.layer = "OUTLINE".to_owned();
    doc.add_entity(EntityType::Arc(arc))?;

    let mut poly = LwPolyline::new();
    poly.common.layer = "OUTLINE".to_owned();
    poly.vertices = vec![
        LwVertex {
            location: Vector2::new(50.0 * scale, 20.0 * scale),
            start_width: 0.0,
            end_width: 0.0,
            bulge: 0.0,
            vertex_id: 0,
        },
        LwVertex {
            location: Vector2::new(70.0 * scale, 20.0 * scale),
            start_width: 0.0,
            end_width: 0.0,
            bulge: 0.0,
            vertex_id: 0,
        },
        LwVertex {
            location: Vector2::new(70.0 * scale, 60.0 * scale),
            start_width: 0.0,
            end_width: 0.0,
            bulge: 0.0,
            vertex_id: 0,
        },
        LwVertex {
            location: Vector2::new(50.0 * scale, 60.0 * scale),
            start_width: 0.0,
            end_width: 0.0,
            bulge: 0.0,
            vertex_id: 0,
        },
    ];
    poly.close();
    doc.add_entity(EntityType::LwPolyline(poly))?;

    let mut text = Text::with_value("PLATE A", Vector3::new(10.0 * scale, 10.0 * scale, 0.0));
    text.height = 4.0 * scale;
    text.common.layer = "NOTES".to_owned();
    doc.add_entity(EntityType::Text(text))?;

    if include_dim {
        let mut dim = DimensionLinear::new(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(120.0 * scale, 0.0, 0.0),
        );
        dim.base.definition_point = Vector3::new(120.0 * scale, -12.0 * scale, 0.0);
        dim.base.text_middle_point = Vector3::new(60.0 * scale, -12.0 * scale, 0.0);
        dim.base.common.layer = "DIMS".to_owned();
        doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(dim))))?;
    }

    let mut insert = Insert::new("MARKER", Vector3::new(15.0 * scale, 65.0 * scale, 0.0));
    insert.common.layer = "NOTES".to_owned();
    doc.add_entity(EntityType::Insert(insert))?;

    Ok(doc)
}

#[test]
fn shadow_compare_dxf_and_dwg_roundtrip() -> Done<()> {
    let clean_doc = synthetic_doc(DxfVersion::AC1032, 1.0, false)?;
    let clean_dxf = DxfWriter::new(&clean_doc).write_to_vec()?;
    let clean_dwg = DwgWriter::write_to_vec(&clean_doc)?;

    for (label, bytes) in [
        ("nodim-dxf-r2018", clean_dxf.as_slice()),
        ("nodim-dwg-r2018", clean_dwg.as_slice()),
    ] {
        let diff = shadow_compare(bytes)?;
        write_line(&format!(
            "{label}: acad(ent={}, layers={}, us={}) cad(ent={}, layers={}, us={}, clean={}) match(ent={}, layers={}, bbox={}, delta={:?})",
            diff.acadrust.entity_count,
            diff.acadrust.layer_count,
            diff.acadrust.elapsed_us,
            diff.cadaver.entity_count,
            diff.cadaver.layer_count,
            diff.cadaver.elapsed_us,
            diff.cadaver_summary.audit_clean,
            diff.entity_count_match,
            diff.layer_count_match,
            diff.bbox_match,
            diff.max_bbox_delta
        ))?;
        assert!(diff.cadaver_summary.audit_clean, "{label}: audit not clean");
        assert!(diff.entity_count_match, "{label}: entity count mismatch");
        assert!(diff.layer_count_match, "{label}: layer count mismatch");
        assert!(
            diff.bbox_match,
            "{label}: bbox mismatch delta={:?}",
            diff.max_bbox_delta
        );
    }

    let doc_r2018 = synthetic_doc(DxfVersion::AC1032, 1.0, true)?;
    let dxf_bytes = DxfWriter::new(&doc_r2018).write_to_vec()?;
    let dwg_r2018 = DwgWriter::write_to_vec(&doc_r2018)?;

    let doc_r2013 = synthetic_doc(DxfVersion::AC1027, 1.5, true)?;
    let dwg_r2013 = DwgWriter::write_to_vec(&doc_r2013)?;

    for (label, bytes, expect_clean) in [
        ("dim-dxf-r2018", dxf_bytes.as_slice(), false),
        ("dim-dwg-r2018", dwg_r2018.as_slice(), true),
        ("dim-dwg-r2013", dwg_r2013.as_slice(), true),
    ] {
        let diff = shadow_compare(bytes)?;
        write_line(&format!(
            "{label}: acad(ent={}, layers={}, us={}) cad(ver={}, ent={}, layers={}, us={}, clean={}, err={}, warn={}) match(ent={}, layers={}, bbox={}, delta={:?})",
            diff.acadrust.entity_count,
            diff.acadrust.layer_count,
            diff.acadrust.elapsed_us,
            diff.cadaver_summary.version,
            diff.cadaver.entity_count,
            diff.cadaver.layer_count,
            diff.cadaver.elapsed_us,
            diff.cadaver_summary.audit_clean,
            diff.cadaver_summary.errors,
            diff.cadaver_summary.warnings,
            diff.entity_count_match,
            diff.layer_count_match,
            diff.bbox_match,
            diff.max_bbox_delta
        ))?;
        assert!(diff.entity_count_match, "{label}: entity count mismatch");
        assert!(diff.layer_count_match, "{label}: layer count mismatch");
        if expect_clean {
            assert!(diff.cadaver_summary.audit_clean, "{label}: audit not clean");
        }
    }

    let rt_r2018 = convert_and_roundtrip(&dwg_r2018, DwgVersion::Ac1032)?;
    assert!(rt_r2018.starts_with(b"AC1032"));
    let rt_summary = open_and_summarize(&rt_r2018)?;
    assert!(rt_summary.audit_clean);

    let rt_r2004 = convert_and_roundtrip(&dwg_r2018, DwgVersion::Ac1018)?;
    assert!(rt_r2004.starts_with(b"AC1018"));

    let rt_from_dxf = convert_and_roundtrip(&dxf_bytes, DwgVersion::Ac1032)?;
    assert!(rt_from_dxf.starts_with(b"AC1032"));

    let svg = render_svg(&dwg_r2018)?;
    assert!(!svg.is_empty());
    assert!(std::str::from_utf8(&svg)?.contains("<svg"));

    let glb = export_glb(&dwg_r2018)?;
    assert!(glb.starts_with(b"glTF"));

    write_line(&format!(
        "exports: rt_ac32={}B rt_ac18={}B rt_dxf_ac32={}B svg={}B glb={}B",
        rt_r2018.len(),
        rt_r2004.len(),
        rt_from_dxf.len(),
        svg.len(),
        glb.len()
    ))?;
    Ok(())
}

#[test]
fn shadow_compare_parallel_threads() -> Done<()> {
    let mut payloads = Vec::new();
    for i in 1..=8_u32 {
        let doc = synthetic_doc(DxfVersion::AC1032, f64::from(i), false)?;
        let dxf = DxfWriter::new(&doc).write_to_vec()?;
        let dwg = DwgWriter::write_to_vec(&doc)?;
        payloads.push((format!("dxf-{i}"), dxf));
        payloads.push((format!("dwg-{i}"), dwg));
    }

    let results: Vec<Result<(String, bool, bool, bool, bool), String>> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = payloads
                .iter()
                .map(|(name, bytes)| {
                    let label = name.as_str();
                    scope.spawn(move || {
                        let diff = shadow_compare(bytes)?;
                        Ok((
                            label.to_owned(),
                            diff.entity_count_match,
                            diff.layer_count_match,
                            diff.bbox_match,
                            diff.cadaver_summary.audit_clean,
                        ))
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .map_err(|_| "worker thread panicked".to_owned())?
                })
                .collect()
        });

    for res in results {
        let (label, ent_ok, layer_ok, bbox_ok, clean) = res?;
        assert!(
            ent_ok && layer_ok && bbox_ok && clean,
            "{label}: parallel shadow failed"
        );
    }
    write_line("parallel: 16/16 drawings verified across threads")?;
    Ok(())
}

#[test]
fn shadow_compare_env_files() -> Done<()> {
    let Ok(list) = std::env::var("ARC_SHADOW_FILES") else {
        return Ok(());
    };
    for raw in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let path = std::path::Path::new(raw);
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(raw);
        let bytes = std::fs::read(path)?;
        let diff = shadow_compare(&bytes)?;
        let svg_len = render_svg(&bytes).map(|b| b.len()).unwrap_or(0);
        let glb_len = export_glb(&bytes).map(|b| b.len()).unwrap_or(0);
        let rt = convert_and_roundtrip(&bytes, DwgVersion::Ac1032)
            .map(|b| format!("ok({}B)", b.len()))
            .unwrap_or_else(|e| format!("err({e})"));
        write_line(&format!(
            "file {name}: {}B acad(ent={}, layers={}, us={}, bbox={:?}) cad(ver={}, fmt={}, ent={}, layers={}, us={}, bbox={:?}, clean={}, err={}, warn={}) match(ent={}, layers={}, bbox={}, delta={:?}) svg={}B glb={}B rt={rt}",
            bytes.len(),
            diff.acadrust.entity_count,
            diff.acadrust.layer_count,
            diff.acadrust.elapsed_us,
            diff.acadrust.bbox,
            diff.cadaver_summary.version,
            diff.cadaver_summary.format,
            diff.cadaver.entity_count,
            diff.cadaver.layer_count,
            diff.cadaver.elapsed_us,
            diff.cadaver.bbox,
            diff.cadaver_summary.audit_clean,
            diff.cadaver_summary.errors,
            diff.cadaver_summary.warnings,
            diff.entity_count_match,
            diff.layer_count_match,
            diff.bbox_match,
            diff.max_bbox_delta,
            svg_len,
            glb_len
        ))?;
    }
    Ok(())
}
