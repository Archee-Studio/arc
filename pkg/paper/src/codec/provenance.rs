use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use acadrust::objects::{Group, ObjectType};
use acadrust::xdata::XDataValue;
use acadrust::{CadDocument, EntityType, Handle};

use crate::codec::acadrust::ops::read_doc_bytes;
use crate::codec::layers::{ink_from_layer_and_line, ink_label};
use crate::error::PaperError;
use crate::ink::flat::Ink;

pub const OWNER_APP_ID: &str = "ARC_OWNER";

const SAMPLE_STEPS: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct PartPicture {
    pub part: String,
    pub view_index: usize,
    pub group_name: String,
    pub entity_count: usize,
    pub kinds: BTreeMap<String, usize>,
    pub low: [f64; 2],
    pub high: [f64; 2],
    pub handles: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetProvenance {
    pub units: String,
    pub entity_count: usize,
    pub layers: BTreeMap<String, usize>,
    pub parts: Vec<PartPicture>,
}

fn units_label(code: i16) -> &'static str {
    match code {
        1 => "in",
        2 => "ft",
        4 => "mm",
        5 => "cm",
        6 => "m",
        _ => "unitless",
    }
}

fn owner_xdata(entity: &EntityType) -> Option<String> {
    let rec = entity.common().extended_data.get_record(OWNER_APP_ID)?;
    rec.values.iter().find_map(|val| match val {
        XDataValue::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    })
}

fn push_point(out: &mut Vec<[f64; 2]>, x: f64, y: f64) {
    if x.is_finite() && y.is_finite() {
        out.push([x, y]);
    }
}

fn sample_segment(out: &mut Vec<[f64; 2]>, a: [f64; 2], b: [f64; 2]) {
    let ax = a.first().copied().unwrap_or(0.0);
    let ay = a.get(1).copied().unwrap_or(0.0);
    let dx = b.first().copied().unwrap_or(0.0) - ax;
    let dy = b.get(1).copied().unwrap_or(0.0) - ay;
    let steps = dx.hypot(dy).ceil().clamp(1.0, 256.0);
    let count = if steps > 256.0 {
        256_usize
    } else {
        format!("{steps:.0}").parse::<usize>().unwrap_or(16).max(1)
    };
    let denom = f64::from(u32::try_from(count).unwrap_or(1));
    for idx in 0..=count {
        let t = f64::from(u32::try_from(idx).unwrap_or(0)) / denom;
        push_point(out, ax + dx * t, ay + dy * t);
    }
}

fn sample_entity(entity: &EntityType) -> Vec<[f64; 2]> {
    let mut pts = Vec::new();
    match entity {
        EntityType::Line(line) => {
            sample_segment(
                &mut pts,
                [line.start.x, line.start.y],
                [line.end.x, line.end.y],
            );
        }
        EntityType::Circle(circle) => {
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..SAMPLE_STEPS {
                let angle = TAU * f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                push_point(
                    &mut pts,
                    circle.radius.mul_add(angle.cos(), circle.center.x),
                    circle.radius.mul_add(angle.sin(), circle.center.y),
                );
            }
        }
        EntityType::Arc(arc) => {
            let sweep = arc.sweep_angle();
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..=SAMPLE_STEPS {
                let t = f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                let angle = sweep.mul_add(t, arc.start_angle);
                push_point(
                    &mut pts,
                    arc.radius.mul_add(angle.cos(), arc.center.x),
                    arc.radius.mul_add(angle.sin(), arc.center.y),
                );
            }
        }
        EntityType::Ellipse(ellipse) => {
            let mx = ellipse.major_axis.x;
            let my = ellipse.major_axis.y;
            let minor_x = -my * ellipse.minor_axis_ratio;
            let minor_y = mx * ellipse.minor_axis_ratio;
            let span = ellipse.end_parameter - ellipse.start_parameter;
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..=SAMPLE_STEPS {
                let t = f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                let param = span.mul_add(t, ellipse.start_parameter);
                let (s, c) = param.sin_cos();
                push_point(
                    &mut pts,
                    ellipse.center.x + mx * c + minor_x * s,
                    ellipse.center.y + my * c + minor_y * s,
                );
            }
        }
        EntityType::LwPolyline(poly) => {
            for pair in poly.vertices.windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    sample_segment(
                        &mut pts,
                        [a.location.x, a.location.y],
                        [b.location.x, b.location.y],
                    );
                }
            }
            if poly.is_closed
                && let (Some(last), Some(first)) = (poly.vertices.last(), poly.vertices.first())
            {
                sample_segment(
                    &mut pts,
                    [last.location.x, last.location.y],
                    [first.location.x, first.location.y],
                );
            }
        }
        EntityType::Text(text) => {
            let pt = text.alignment_point.unwrap_or(text.insertion_point);
            push_point(&mut pts, pt.x, pt.y);
        }
        EntityType::MText(mtext) => {
            push_point(&mut pts, mtext.insertion_point.x, mtext.insertion_point.y);
        }
        _ => {}
    }
    pts
}

fn bounds(points: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let first = points.first()?;
    let (mut lx, mut ly) = (first.first().copied()?, first.get(1).copied()?);
    let (mut hx, mut hy) = (lx, ly);
    for pt in points.iter().skip(1) {
        if let (Some(&x), Some(&y)) = (pt.first(), pt.get(1)) {
            lx = lx.min(x);
            ly = ly.min(y);
            hx = hx.max(x);
            hy = hy.max(y);
        }
    }
    Some(([lx, ly], [hx, hy]))
}

fn named_groups(doc: &CadDocument) -> Vec<&Group> {
    let mut out: Vec<&Group> = doc
        .objects
        .values()
        .filter_map(|obj| match obj {
            ObjectType::Group(group) if !group.description.is_empty() => Some(group),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| (&a.description, &a.name).cmp(&(&b.description, &b.name)));
    out
}

struct EntityInfo {
    kind: &'static str,
    points: Vec<[f64; 2]>,
    owner_tag: Option<String>,
}

fn collect_entities(doc: &CadDocument) -> (HashMap<Handle, EntityInfo>, BTreeMap<String, usize>) {
    let mut by_handle = HashMap::new();
    let mut layers: BTreeMap<String, usize> = BTreeMap::new();
    for entity in doc.model_space_entities() {
        let common = entity.common();
        if common.invisible {
            continue;
        }
        let count = layers.entry(common.layer.clone()).or_default();
        *count = count.saturating_add(1);
        let ink = ink_from_layer_and_line(&common.layer, &common.linetype).unwrap_or(Ink::Outline);
        let points = sample_entity(entity);
        let owner_tag = owner_xdata(entity);
        let _prev = by_handle.insert(
            common.handle,
            EntityInfo {
                kind: ink_label(ink),
                points,
                owner_tag,
            },
        );
    }
    (by_handle, layers)
}

fn build_picture(
    part: String,
    group_name: String,
    view_index: usize,
    handles: &[Handle],
    entities: &HashMap<Handle, EntityInfo>,
) -> Option<(PartPicture, Vec<[f64; 2]>)> {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut touched = Vec::new();
    let mut raw_handles = Vec::new();
    for handle in handles {
        let Some(info) = entities.get(handle) else {
            continue;
        };
        let slot = kinds.entry(info.kind.to_owned()).or_default();
        *slot = slot.saturating_add(1);
        touched.extend_from_slice(&info.points);
        raw_handles.push(handle.value());
    }
    let (low, high) = bounds(&touched)?;
    let entity_count = kinds.values().sum();
    Some((
        PartPicture {
            part,
            view_index,
            group_name,
            entity_count,
            kinds,
            low,
            high,
            handles: raw_handles,
        },
        touched,
    ))
}

fn read_provenance_with_points(doc: &CadDocument) -> (SheetProvenance, Vec<Vec<[f64; 2]>>) {
    let (entities, layers) = collect_entities(doc);
    let mut view_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut claimed: BTreeSet<Handle> = BTreeSet::new();
    let mut parts = Vec::new();
    let mut all_points = Vec::new();

    for group in named_groups(doc) {
        let next = view_counts.entry(group.description.clone()).or_default();
        *next = next.saturating_add(1);
        let view_index = *next;
        if let Some((pic, pts)) = build_picture(
            group.description.clone(),
            group.name.clone(),
            view_index,
            &group.entities,
            &entities,
        ) {
            for handle in &group.entities {
                let _ins = claimed.insert(*handle);
            }
            parts.push(pic);
            all_points.push(pts);
        } else {
            *next = next.saturating_sub(1);
        }
    }

    let mut xdata_groups: BTreeMap<String, Vec<Handle>> = BTreeMap::new();
    for (&handle, info) in &entities {
        if claimed.contains(&handle) {
            continue;
        }
        if let Some(tag) = &info.owner_tag {
            xdata_groups.entry(tag.clone()).or_default().push(handle);
        }
    }
    for (owner, mut handles) in xdata_groups {
        handles.sort_by_key(|h| h.value());
        let next = view_counts.entry(owner.clone()).or_default();
        *next = next.saturating_add(1);
        let view_index = *next;
        let group_name = format!("xdata_{owner}_{view_index}");
        if let Some((pic, pts)) = build_picture(owner, group_name, view_index, &handles, &entities)
        {
            parts.push(pic);
            all_points.push(pts);
        }
    }

    let prov = SheetProvenance {
        units: units_label(doc.header.insertion_units).to_owned(),
        entity_count: entities.len(),
        layers,
        parts,
    };
    (prov, all_points)
}

#[must_use]
pub fn read_provenance_doc(doc: &CadDocument) -> SheetProvenance {
    read_provenance_with_points(doc).0
}

pub fn read_provenance_bytes(bytes: &[u8]) -> Result<SheetProvenance, PaperError> {
    let doc = read_doc_bytes(bytes)?;
    Ok(read_provenance_doc(&doc))
}

pub fn read_provenance_at_bytes(
    bytes: &[u8],
    x: f64,
    y: f64,
    radius: f64,
) -> Result<Vec<PartPicture>, PaperError> {
    let doc = read_doc_bytes(bytes)?;
    let (prov, points) = read_provenance_with_points(&doc);
    let r = if radius.is_finite() && radius >= 0.0 {
        radius
    } else {
        0.0
    };
    let mut hits = Vec::new();
    for (pic, pts) in prov.parts.into_iter().zip(points) {
        let near = pts.iter().any(|pt| {
            let (Some(&px), Some(&py)) = (pt.first(), pt.get(1)) else {
                return false;
            };
            (px - x).hypot(py - y) <= r
        });
        if near {
            hits.push(pic);
        }
    }
    Ok(hits)
}

impl SheetProvenance {
    #[must_use]
    pub fn sources<'a>(
        &self,
        spans: &'a [arc_compiler::check::SpanRecord],
    ) -> BTreeMap<u64, &'a arc_compiler::check::SpanRecord> {
        let mut symbols = BTreeMap::new();
        for span in spans {
            symbols.entry(span.symbol.as_str()).and_modify(|v| *v = None).or_insert(Some(span));
        }
        let mut owners = BTreeMap::new();
        for part in &self.parts {
            let leaf = part.part.rsplit('.').next().unwrap_or_default();
            let source = symbols.get(part.part.as_str()).or_else(|| symbols.get(leaf)).copied().flatten();
            for &handle in &part.handles {
                let current = owners.entry(handle).or_insert(source);
                if *current != source {
                    *current = None;
                }
            }
        }
        owners.into_iter().filter_map(|(h, s)| Some((h, s?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use acadrust::entities::Line;
    use acadrust::tables::AppId;
    use acadrust::xdata::{ExtendedDataRecord, XDataValue};
    use acadrust::{CadDocument, EntityType, Vector3};

    use super::{OWNER_APP_ID, read_provenance_at_bytes, read_provenance_bytes};
    use crate::codec::{CadCodec, Release, acadrust::AcadrustCodec};
    use crate::error::PaperError;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Drawing, Item, Sheet};

    fn check(cond: bool, msg: &str) -> Result<(), PaperError> {
        if cond {
            Ok(())
        } else {
            Err(PaperError::Design(msg.to_owned()))
        }
    }

    #[test]
    fn provenance_reads_groups_and_hit_tests_spot() -> Result<(), PaperError> {
        let mut sheet = Sheet::blank(1.0);
        let plate_edge = Path2::Line(P2::new(10.0, 10.0), P2::new(90.0, 10.0));
        let post_axis = Path2::Line(P2::new(50.0, 10.0), P2::new(50.0, 60.0));
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: plate_edge.clone(),
        }));
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: post_axis.clone(),
        }));
        sheet.parts.push(Drawing {
            part: "stand.foot".to_owned(),
            paths: vec![plate_edge],
            axes: Vec::new(),
            faces: Vec::new(),
            layer: None,
            cast: false,
        });
        sheet.parts.push(Drawing {
            part: "stand.post".to_owned(),
            paths: Vec::new(),
            axes: vec![post_axis],
            faces: Vec::new(),
            layer: None,
            cast: false,
        });
        let dxf = AcadrustCodec::new().encode(&sheet, Release::DXF)?;
        let prov = read_provenance_bytes(&dxf)?;
        check(prov.units == "mm", "units")?;
        check(prov.parts.len() == 2, "parts len")?;
        let foot = prov
            .parts
            .iter()
            .find(|p| p.part == "stand.foot")
            .ok_or_else(|| PaperError::Design("missing stand.foot".to_owned()))?;
        check(foot.view_index == 1, "view_index")?;
        check(foot.kinds.get("visible edge") == Some(&1), "visible edge")?;
        check(foot.low == [10.0, 10.0], "low")?;
        check(foot.high == [90.0, 10.0], "high")?;
        let post = prov.parts.iter().find(|p| p.part == "stand.post");
        check(post.and_then(|p| p.kinds.get("axis")) == Some(&1), "axis")?;
        let hits = read_provenance_at_bytes(&dxf, 20.0, 10.0, 2.0)?;
        check(hits.len() == 1, "hits len")?;
        check(
            hits.first().map(|p| p.part.as_str()) == Some("stand.foot"),
            "hit part",
        )?;
        let dwg = AcadrustCodec::new().encode(&sheet, Release::DWG)?;
        let dwg_prov = read_provenance_bytes(&dwg)?;
        check(dwg_prov.parts.len() == 2, "dwg parts len")?;
        Ok(())
    }

    #[test]
    fn provenance_reads_xdata_fallback_and_handles_loose_sheet() -> Result<(), PaperError> {
        let mut doc = CadDocument::with_version(acadrust::DxfVersion::AC1032);
        let mut app = AppId::new(OWNER_APP_ID);
        app.handle = doc.allocate_handle();
        let _add = doc.app_ids.add(app);
        let mut line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(25.0, 0.0, 0.0));
        let mut rec = ExtendedDataRecord::new(OWNER_APP_ID);
        rec.add_value(XDataValue::String("housing.wall".to_owned()));
        line.common.extended_data.upsert_record(rec);
        let _h = doc.add_entity(EntityType::Line(line));
        let bytes = acadrust::DxfWriter::new(&doc)
            .write_to_vec()
            .map_err(|e| PaperError::Write(e.to_string()))?;
        let prov = read_provenance_bytes(&bytes)?;
        check(prov.parts.len() == 1, "xdata parts len")?;
        check(
            prov.parts.first().map(|p| p.part.as_str()) == Some("housing.wall"),
            "xdata part",
        )?;

        let mut loose = Sheet::blank(1.0);
        loose.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(0.0, 0.0), P2::new(10.0, 0.0)),
        }));
        let loose_dxf = AcadrustCodec::new().encode(&loose, Release::DXF)?;
        let loose_prov = read_provenance_bytes(&loose_dxf)?;
        check(loose_prov.parts.is_empty(), "loose empty")?;
        Ok(())
    }
}
