use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use acadrust::entities::{AttributeEntity, Circle, EntityType, Insert, Line};
use acadrust::tables::{AppId, BlockRecord};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgWriter, DxfVersion, DxfWriter, Vector3};
use arc_drawing::{Entry, Probe, probe, review};

static COUNTER: AtomicU64 = AtomicU64::new(0);
type Done<T> = Result<T, Box<dyn Error>>;

macro_rules! ensure {
    ($ok:expr, $msg:expr $(,)?) => {
        if !$ok {
            return Err(($msg).into());
        }
    };
}

fn temp_path(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "arc_drawing_audit_{}_{}_{}",
        std::process::id(),
        id,
        name
    ))
}

fn sample_doc(version: DxfVersion) -> Done<CadDocument> {
    let mut doc = CadDocument::with_version(version);
    for app in ["ARCHEE", "ARC_ORIGIN", "GENIUS_TEST"] {
        let mut entry = AppId::new(app);
        entry.handle = doc.allocate_handle();
        doc.app_ids.add(entry)?;
    }
    let mut record = BlockRecord::new("BOLT");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    record.units = 4;
    let owner = record.handle;
    doc.block_records.add(record)?;
    let mut shaft = Circle::from_center_radius(Vector3::new(0.0, 0.0, 0.0), 5.0);
    shaft.common.owner_handle = owner;
    doc.add_entity(EntityType::Circle(shaft))?;

    let mut frame = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(100.0, 0.0, 0.0));
    let mut origin = ExtendedDataRecord::new("ARC_ORIGIN");
    origin.add_value(XDataValue::String("part:bolt.arcl".to_owned()));
    frame.common.extended_data.add_record(origin);
    let mut genius = ExtendedDataRecord::new("GENIUS_TEST");
    genius.add_value(XDataValue::String("AM_STD".to_owned()));
    frame.common.extended_data.add_record(genius);
    doc.add_entity(EntityType::Line(frame))?;

    let mut side = Line::from_points(
        Vector3::new(100.0, 0.0, 0.0),
        Vector3::new(100.0, 60.0, 0.0),
    );
    let mut agent = ExtendedDataRecord::new("ARCHEE");
    agent.add_value(XDataValue::String("id=bolt-1".to_owned()));
    side.common.extended_data.add_record(agent);
    doc.add_entity(EntityType::Line(side))?;

    for (a, b) in [((100.0, 60.0), (0.0, 60.0)), ((0.0, 60.0), (0.0, 0.0))] {
        let edge = Line::from_points(Vector3::new(a.0, a.1, 0.0), Vector3::new(b.0, b.1, 0.0));
        doc.add_entity(EntityType::Line(edge))?;
    }

    let mut insert = Insert::new("BOLT", Vector3::new(20.0, 30.0, 0.0));
    let mut attrib = AttributeEntity::new("SIZE".to_owned(), "M10".to_owned());
    attrib.insertion_point = Vector3::new(22.0, 32.0, 0.0);
    attrib.height = 3.5;
    insert.attributes.push(attrib);
    doc.add_entity(EntityType::Insert(insert))?;
    Ok(doc)
}

fn ask_ok(path: &Path, about: &str) -> Done<Vec<Entry>> {
    let answer = probe(path, about).ok_or_else(|| format!("unknown probe `{about}`"))?;
    Ok(answer?)
}

fn check_probes(path: &Path) -> Done<()> {
    for (word, kind) in [
        ("blocks", Probe::Blocks),
        ("attribs", Probe::Attribs),
        ("xdata", Probe::Xdata),
        ("audit", Probe::Audit),
    ] {
        ensure!(
            Probe::of(word) == Some(kind),
            format!("Probe::of({word}) mismatch")
        );
    }

    let blocks = ask_ok(path, "blocks")?;
    ensure!(
        blocks
            .iter()
            .any(|row| row.kind == "block" && row.name == "BOLT" && row.number == Some(1)),
        format!("missing BOLT block: {blocks:?}")
    );

    let attribs = ask_ok(path, "attribs")?;
    let size = attribs
        .iter()
        .find(|row| row.kind == "attrib" && row.tag.as_deref() == Some("SIZE"))
        .ok_or("missing SIZE attrib")?;
    ensure!(
        size.block.as_deref() == Some("BOLT")
            && size.text.as_deref() == Some("M10")
            && size.owner.is_some(),
        format!("unexpected SIZE attrib: {size:?}")
    );

    let near = ask_ok(path, "attribs@22,32,2")?;
    ensure!(
        near.iter().any(|row| row.tag.as_deref() == Some("SIZE")),
        format!("attribs@22,32,2 missed SIZE: {near:?}")
    );

    let xdata = ask_ok(path, "xdata")?;
    for app in ["ARCHEE", "ARC_ORIGIN", "GENIUS_TEST"] {
        ensure!(
            xdata
                .iter()
                .any(|row| row.kind == "xdata" && row.name == app),
            format!("missing {app}: {xdata:?}")
        );
    }

    let audit = ask_ok(path, "audit")?;
    ensure!(
        audit.iter().any(|row| row.kind == "audit"),
        format!("missing audit summary: {audit:?}")
    );
    Ok(())
}

#[test]
fn probes_blocks_attribs_xdata_and_audit_on_dxf_and_dwg_roundtrip() -> Done<()> {
    let doc = sample_doc(DxfVersion::AC1027)?;
    let dxf = temp_path("sample.dxf");
    fs::write(&dxf, DxfWriter::new(&doc).write_to_vec()?)?;
    check_probes(&dxf)?;
    fs::remove_file(&dxf)?;

    let dwg = temp_path("sample.dwg");
    fs::write(&dwg, DwgWriter::write_to_vec(&doc)?)?;
    check_probes(&dwg)?;
    let reviewed = review(&dwg)?;
    ensure!(
        !reviewed.checked.is_empty(),
        "empty review checked list".to_owned()
    );
    fs::remove_file(&dwg)?;
    Ok(())
}

#[test]
fn probe_reports_clear_error_for_misnamed_pdf_dwg() -> Done<()> {
    let path = temp_path("fake.dwg");
    fs::write(&path, b"%PDF-1.7\r\n%fake\r\n")?;
    let err = match probe(&path, "extents") {
        Some(Err(err)) => err,
        other => return Err(format!("expected Err, got {other:?}").into()),
    };
    fs::remove_file(&path)?;
    ensure!(
        err.contains("PDF") && err.contains(".dwg"),
        format!("unexpected error message: {err}")
    );
    Ok(())
}
