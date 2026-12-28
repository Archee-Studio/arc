use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::Instant;

use acadrust::entities::{BoundaryEdge, EntityType, Hatch};
use acadrust::io::dwg::DwgReadOptions;
use acadrust::io::dxf::DxfReaderConfiguration;
use acadrust::types::Vector3;
use acadrust::{CadDocument as AcadDocument, DwgReader, DxfReader};
pub use cadaver_rs::DwgVersion;

const BBOX_TOLERANCE: f64 = 1e-4;
const DEFAULT_SVG_WIDTH: u64 = 1024;
const DEFAULT_SVG_HEIGHT: u64 = 768;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bbox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowSummary {
    pub version: String,
    pub format: String,
    pub entity_count: u64,
    pub by_kind: BTreeMap<String, u64>,
    pub layer_count: u64,
    pub bbox: Option<Bbox>,
    pub audit_clean: bool,
    pub errors: u64,
    pub warnings: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowSide {
    pub entity_count: u64,
    pub layer_count: u64,
    pub bbox: Option<Bbox>,
    pub elapsed_us: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowDiff {
    pub acadrust: ShadowSide,
    pub cadaver: ShadowSide,
    pub cadaver_summary: ShadowSummary,
    pub entity_count_match: bool,
    pub layer_count_match: bool,
    pub bbox_match: bool,
    pub max_bbox_delta: Option<f64>,
}

fn elapsed_us(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX)
}

fn open_cadaver_doc(bytes: &[u8]) -> Result<cadaver_rs::CadDocument, String> {
    if is_dwg(bytes) {
        cadaver_rs::DwgReader::from_bytes(bytes).map_err(|err| err.to_string())
    } else {
        cadaver_rs::DxfReader::from_bytes(bytes).map_err(|err| err.to_string())
    }
}

fn is_dwg(bytes: &[u8]) -> bool {
    bytes.get(..6).is_some_and(|head| {
        (head.starts_with(b"AC10") || head.starts_with(b"AD10"))
            && head
                .get(4..6)
                .is_some_and(|digits| digits.iter().all(u8::is_ascii_digit))
    })
}

fn open_acadrust_doc(bytes: &[u8]) -> Result<AcadDocument, String> {
    if is_dwg(bytes) {
        let strict = DwgReader::from_stream(Cursor::new(bytes.to_vec())).read();
        match strict {
            Ok(doc) => Ok(doc),
            Err(first) => {
                let recovered = DwgReader::from_stream_with_options(
                    Cursor::new(bytes.to_vec()),
                    DwgReadOptions::failsafe(),
                )
                .read();
                recovered.map_err(|second| format!("{first} (failsafe recovery failed: {second})"))
            }
        }
    } else {
        let strict = DxfReader::from_reader(Cursor::new(bytes.to_vec())).and_then(DxfReader::read);
        match strict {
            Ok(doc) => Ok(doc),
            Err(first) => {
                let config = DxfReaderConfiguration {
                    failsafe: true,
                    default_encoding: None,
                };
                let recovered = DxfReader::from_reader(Cursor::new(bytes.to_vec()))
                    .map(|reader| reader.with_configuration(config))
                    .and_then(DxfReader::read);
                recovered.map_err(|second| format!("{first} (failsafe recovery failed: {second})"))
            }
        }
    }
}

fn extend_point(bbox: &mut Option<Bbox>, p: Vector3) {
    if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
        return;
    }
    match bbox {
        Some(box3) => {
            box3.min[0] = box3.min[0].min(p.x);
            box3.min[1] = box3.min[1].min(p.y);
            box3.min[2] = box3.min[2].min(p.z);
            box3.max[0] = box3.max[0].max(p.x);
            box3.max[1] = box3.max[1].max(p.y);
            box3.max[2] = box3.max[2].max(p.z);
        }
        None => {
            *bbox = Some(Bbox {
                min: [p.x, p.y, p.z],
                max: [p.x, p.y, p.z],
            });
        }
    }
}

fn extend_ring(bbox: &mut Option<Bbox>, c: Vector3, r: f64) {
    if !r.is_finite() || r < 0.0 {
        return;
    }
    extend_point(bbox, Vector3::new(c.x - r, c.y - r, c.z));
    extend_point(bbox, Vector3::new(c.x + r, c.y + r, c.z));
}

fn extend_hatch(hatch: &Hatch, bbox: &mut Option<Bbox>) {
    for path in &hatch.paths {
        for edge in &path.edges {
            match edge {
                BoundaryEdge::Line(line) => {
                    extend_point(bbox, Vector3::new(line.start.x, line.start.y, 0.0));
                    extend_point(bbox, Vector3::new(line.end.x, line.end.y, 0.0));
                }
                BoundaryEdge::CircularArc(arc) => {
                    extend_ring(
                        bbox,
                        Vector3::new(arc.center.x, arc.center.y, 0.0),
                        arc.radius,
                    );
                }
                BoundaryEdge::EllipticArc(arc) => {
                    let r = arc.major_axis_endpoint.x.hypot(arc.major_axis_endpoint.y);
                    extend_ring(bbox, Vector3::new(arc.center.x, arc.center.y, 0.0), r);
                }
                BoundaryEdge::Spline(spline) => {
                    for p in &spline.control_points {
                        extend_point(bbox, *p);
                    }
                    for p in &spline.fit_points {
                        extend_point(bbox, Vector3::new(p.x, p.y, 0.0));
                    }
                }
                BoundaryEdge::Polyline(poly) => {
                    for v in &poly.vertices {
                        extend_point(bbox, Vector3::new(v.x, v.y, 0.0));
                    }
                }
            }
        }
    }
}

fn extend_entity(entity: &EntityType, bbox: &mut Option<Bbox>) {
    match entity {
        EntityType::Point(own) => extend_point(bbox, own.location),
        EntityType::Line(own) => {
            extend_point(bbox, own.start);
            extend_point(bbox, own.end);
        }
        EntityType::Circle(own) => extend_ring(bbox, own.center, own.radius),
        EntityType::Arc(own) => extend_ring(bbox, own.center, own.radius),
        EntityType::Ellipse(own) => {
            let r = own.major_axis.x.hypot(own.major_axis.y);
            extend_ring(bbox, own.center, r);
        }
        EntityType::Polyline(own) => {
            for v in &own.vertices {
                extend_point(bbox, v.location);
            }
        }
        EntityType::Polyline2D(own) => {
            for v in &own.vertices {
                extend_point(bbox, v.location);
            }
        }
        EntityType::Polyline3D(own) => {
            for v in &own.vertices {
                extend_point(bbox, v.position);
            }
        }
        EntityType::LwPolyline(own) => {
            for v in &own.vertices {
                extend_point(
                    bbox,
                    Vector3::new(v.location.x, v.location.y, own.elevation),
                );
            }
        }
        EntityType::Spline(own) => {
            for p in own.control_points.iter().chain(&own.fit_points) {
                extend_point(bbox, *p);
            }
        }
        EntityType::Solid(own) => {
            extend_point(bbox, own.first_corner);
            extend_point(bbox, own.second_corner);
            extend_point(bbox, own.third_corner);
            extend_point(bbox, own.fourth_corner);
        }
        EntityType::Hatch(own) => extend_hatch(own, bbox),
        EntityType::Leader(own) => {
            for p in &own.vertices {
                extend_point(bbox, *p);
            }
        }
        EntityType::Tolerance(own) => extend_point(bbox, own.insertion_point),
        EntityType::Text(own) => extend_point(bbox, own.insertion_point),
        EntityType::MText(own) => extend_point(bbox, own.insertion_point),
        EntityType::Insert(own) => extend_point(bbox, own.insert_point),
        EntityType::Dimension(own) => {
            let base = own.base();
            extend_point(bbox, base.definition_point);
            extend_point(bbox, base.text_middle_point);
        }
        _ => {}
    }
}

fn acadrust_bbox(doc: &AcadDocument) -> Option<Bbox> {
    let mut bbox = None;
    for entity in doc.entities() {
        extend_entity(entity, &mut bbox);
    }
    bbox
}

fn compare_bboxes(a: Option<Bbox>, b: Option<Bbox>) -> (bool, Option<f64>) {
    match (a, b) {
        (None, None) => (true, Some(0.0)),
        (Some(ba), Some(bb)) => {
            let mut max_delta = 0.0_f64;
            for i in 0..3 {
                max_delta = max_delta.max((ba.min[i] - bb.min[i]).abs());
                max_delta = max_delta.max((ba.max[i] - bb.max[i]).abs());
            }
            (max_delta <= BBOX_TOLERANCE, Some(max_delta))
        }
        _ => (false, None),
    }
}

pub fn open_and_summarize(bytes: &[u8]) -> Result<ShadowSummary, String> {
    let doc = open_cadaver_doc(bytes)?;
    let summary = doc.summary().map_err(|err| err.to_string())?;
    let audit = doc.audit(false).map_err(|err| err.to_string())?;
    let bbox = summary.extents.map(|ext| Bbox {
        min: ext.min,
        max: ext.max,
    });
    Ok(ShadowSummary {
        version: summary.version,
        format: summary.format,
        entity_count: summary.entity_count,
        by_kind: summary.counts,
        layer_count: summary.layer_count,
        bbox,
        audit_clean: audit.clean,
        errors: audit.errors,
        warnings: audit.warnings,
    })
}

pub fn shadow_compare(bytes: &[u8]) -> Result<ShadowDiff, String> {
    let acad_start = Instant::now();
    let acad_doc = open_acadrust_doc(bytes)?;
    let acad_entity_count = u64::try_from(acad_doc.entities().count()).unwrap_or(u64::MAX);
    let acad_layer_count = u64::try_from(acad_doc.layers.len()).unwrap_or(u64::MAX);
    let acad_bbox = acadrust_bbox(&acad_doc);
    let acad_elapsed = elapsed_us(acad_start);

    let cad_start = Instant::now();
    let cad_summary = open_and_summarize(bytes)?;
    let cad_elapsed = elapsed_us(cad_start);

    let (bbox_match, max_bbox_delta) = compare_bboxes(acad_bbox, cad_summary.bbox);
    let entity_count_match = acad_entity_count == cad_summary.entity_count;
    let layer_count_match = acad_layer_count == cad_summary.layer_count;

    Ok(ShadowDiff {
        acadrust: ShadowSide {
            entity_count: acad_entity_count,
            layer_count: acad_layer_count,
            bbox: acad_bbox,
            elapsed_us: acad_elapsed,
        },
        cadaver: ShadowSide {
            entity_count: cad_summary.entity_count,
            layer_count: cad_summary.layer_count,
            bbox: cad_summary.bbox,
            elapsed_us: cad_elapsed,
        },
        cadaver_summary: cad_summary,
        entity_count_match,
        layer_count_match,
        bbox_match,
        max_bbox_delta,
    })
}

pub fn convert_and_roundtrip(bytes: &[u8], version: DwgVersion) -> Result<Vec<u8>, String> {
    let doc = open_cadaver_doc(bytes)?;
    let out = cadaver_rs::DwgWriter::to_bytes(&doc, version).map_err(|err| err.to_string())?;
    let reopened = open_cadaver_doc(&out)?;
    let audit = reopened.audit(false).map_err(|err| err.to_string())?;
    if !audit.clean {
        return Err(format!(
            "round-trip audit failed: {} errors, {} warnings",
            audit.errors, audit.warnings
        ));
    }
    Ok(out)
}

pub fn render_svg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let doc = open_cadaver_doc(bytes)?;
    doc.render_svg(DEFAULT_SVG_WIDTH, DEFAULT_SVG_HEIGHT)
        .map_err(|err| err.to_string())
}

pub fn export_glb(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let doc = open_cadaver_doc(bytes)?;
    doc.export_glb().map_err(|err| err.to_string())
}
