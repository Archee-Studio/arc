use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use crate::codec::cadaver::CadaverCodec;
use crate::codec::cadaver::read::{RawEntity, RawKind, ink_for, is_ascii_dxf, is_model_space, parse_dxf};
use crate::codec::layers::ink_label;
use crate::error::PaperError;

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

fn push_point(out: &mut Vec<[f64; 2]>, x: f64, y: f64) {
    if x.is_finite() && y.is_finite() {
        out.push([x, y]);
    }
}

fn sample_segment(out: &mut Vec<[f64; 2]>, a: [f64; 2], b: [f64; 2]) {
    let [ax, ay] = a;
    let [bx, by] = b;
    let dx = bx - ax;
    let dy = by - ay;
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

fn sample_raw(entity: &RawEntity) -> Vec<[f64; 2]> {
    let mut pts = Vec::new();
    match &entity.kind {
        RawKind::Line { start, end } => sample_segment(&mut pts, *start, *end),
        RawKind::Circle { center, radius } => {
            let [cx, cy] = *center;
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..SAMPLE_STEPS {
                let angle = TAU * f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                push_point(
                    &mut pts,
                    radius.mul_add(angle.cos(), cx),
                    radius.mul_add(angle.sin(), cy),
                );
            }
        }
        RawKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            let [cx, cy] = *center;
            let start = start_deg.to_radians();
            let sweep = (end_deg - start_deg).to_radians().rem_euclid(TAU);
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..=SAMPLE_STEPS {
                let t = f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                let angle = sweep.mul_add(t, start);
                push_point(
                    &mut pts,
                    radius.mul_add(angle.cos(), cx),
                    radius.mul_add(angle.sin(), cy),
                );
            }
        }
        RawKind::Ellipse {
            center,
            major,
            ratio,
            start_param,
            end_param,
        } => {
            let [cx, cy] = *center;
            let [mx, my] = *major;
            let minor_x = -my * ratio;
            let minor_y = mx * ratio;
            let span = end_param - start_param;
            let denom = f64::from(u32::try_from(SAMPLE_STEPS).unwrap_or(1));
            for step in 0..=SAMPLE_STEPS {
                let t = f64::from(u32::try_from(step).unwrap_or(0)) / denom;
                let (s, c) = span.mul_add(t, *start_param).sin_cos();
                push_point(&mut pts, cx + mx * c + minor_x * s, cy + my * c + minor_y * s);
            }
        }
        RawKind::LwPolyline { vertices, closed } => {
            for pair in vertices.windows(2) {
                if let (Some((a, _)), Some((b, _))) = (pair.first(), pair.get(1)) {
                    sample_segment(&mut pts, *a, *b);
                }
            }
            if *closed
                && let (Some((last, _)), Some((first, _))) = (vertices.last(), vertices.first())
            {
                sample_segment(&mut pts, *last, *first);
            }
        }
        RawKind::Text {
            insert,
            align,
            has_align,
            halign,
            valign,
            ..
        } => {
            let [x, y] = if *has_align && (*halign != 0 || *valign != 0) {
                *align
            } else {
                *insert
            };
            push_point(&mut pts, x, y);
        }
        RawKind::MText { insert, .. } => {
            let [x, y] = *insert;
            push_point(&mut pts, x, y);
        }
        RawKind::Other => {}
    }
    pts
}

fn bounds(points: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let &[mut lx, mut ly] = points.first()?;
    let (mut hx, mut hy) = (lx, ly);
    for &[x, y] in points.iter().skip(1) {
        lx = lx.min(x);
        ly = ly.min(y);
        hx = hx.max(x);
        hy = hy.max(y);
    }
    Some(([lx, ly], [hx, hy]))
}

struct EntityInfo {
    kind: &'static str,
    points: Vec<[f64; 2]>,
    owner_tag: Option<String>,
}

fn build_picture(
    part: String,
    group_name: String,
    view_index: usize,
    handles: &[u64],
    entities: &HashMap<u64, EntityInfo>,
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
        raw_handles.push(*handle);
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

type PartPoints = Vec<Vec<[f64; 2]>>;
type ProvenanceWithPoints = (SheetProvenance, PartPoints);

pub(crate) fn read_dxf_provenance(bytes: &[u8]) -> Result<ProvenanceWithPoints, PaperError> {
    let parsed = parse_dxf(bytes)?;
    let mut entities: HashMap<u64, EntityInfo> = HashMap::new();
    let mut layers: BTreeMap<String, usize> = BTreeMap::new();
    for entity in &parsed.entities {
        if !is_model_space(entity, parsed.model_space_handle) || entity.invisible {
            continue;
        }
        let count = layers.entry(entity.layer.clone()).or_default();
        *count = count.saturating_add(1);
        let ink = ink_for(&entity.layer, &entity.linetype);
        let _prev = entities.insert(
            entity.handle,
            EntityInfo {
                kind: ink_label(ink),
                points: sample_raw(entity),
                owner_tag: entity.owner_tag.clone(),
            },
        );
    }

    let mut groups: Vec<(String, String, &[u64])> = parsed
        .groups
        .iter()
        .filter(|g| !g.description.is_empty())
        .map(|g| {
            let name = parsed
                .group_names
                .get(&g.handle)
                .cloned()
                .unwrap_or_else(|| format!("{:X}", g.handle));
            (g.description.clone(), name, g.entities.as_slice())
        })
        .collect();
    groups.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));

    let mut view_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    let mut parts = Vec::new();
    let mut all_points = Vec::new();

    for (desc, name, handles) in groups {
        let next = view_counts.entry(desc.clone()).or_default();
        *next = next.saturating_add(1);
        let view_index = *next;
        if let Some((pic, pts)) = build_picture(desc, name, view_index, handles, &entities) {
            for handle in handles {
                let _ins = claimed.insert(*handle);
            }
            parts.push(pic);
            all_points.push(pts);
        } else {
            *next = next.saturating_sub(1);
        }
    }

    let mut xdata_groups: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for (&handle, info) in &entities {
        if claimed.contains(&handle) {
            continue;
        }
        if let Some(tag) = &info.owner_tag {
            xdata_groups.entry(tag.clone()).or_default().push(handle);
        }
    }
    for (owner, mut handles) in xdata_groups {
        handles.sort_unstable();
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
        units: units_label(parsed.header.insunits).to_owned(),
        entity_count: entities.len(),
        layers,
        parts,
    };
    Ok((prov, all_points))
}

fn read_with_points(bytes: &[u8]) -> Result<ProvenanceWithPoints, PaperError> {
    if is_ascii_dxf(bytes) {
        return read_dxf_provenance(bytes);
    }
    let cadaver = CadaverCodec::detect().ok_or_else(|| {
        PaperError::Write(
            "reading DWG or binary DXF provenance requires cadaver (build with `--features cadaver` or install cadaver)".to_owned(),
        )
    })?;
    let dxf = cadaver.to_ascii_dxf(bytes)?;
    read_dxf_provenance(&dxf)
}

pub fn read_provenance_bytes(bytes: &[u8]) -> Result<SheetProvenance, PaperError> {
    Ok(read_with_points(bytes)?.0)
}

pub fn read_provenance_at_bytes(
    bytes: &[u8],
    x: f64,
    y: f64,
    radius: f64,
) -> Result<Vec<PartPicture>, PaperError> {
    let (prov, points) = read_with_points(bytes)?;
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
            symbols
                .entry(span.symbol.as_str())
                .and_modify(|v| *v = None)
                .or_insert(Some(span));
        }
        let mut owners = BTreeMap::new();
        for part in &self.parts {
            let leaf = part.part.rsplit('.').next().unwrap_or_default();
            let source = symbols
                .get(part.part.as_str())
                .or_else(|| symbols.get(leaf))
                .copied()
                .flatten();
            for &handle in &part.handles {
                let current = owners.entry(handle).or_insert(source);
                if *current != source {
                    *current = None;
                }
            }
        }
        owners
            .into_iter()
            .filter_map(|(h, s)| Some((h, s?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{read_provenance_at_bytes, read_provenance_bytes};
    use crate::codec::cadaver::CadaverCodec;
    use crate::codec::{CadCodec, Release, dxf};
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
        let dxf_bytes = dxf::dxf(&sheet).map_err(PaperError::Write)?;
        let prov = read_provenance_bytes(&dxf_bytes)?;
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
        let hits = read_provenance_at_bytes(&dxf_bytes, 20.0, 10.0, 2.0)?;
        check(hits.len() == 1, "hits len")?;
        check(
            hits.first().map(|p| p.part.as_str()) == Some("stand.foot"),
            "hit part",
        )?;
        if let Some(cadaver) = CadaverCodec::detect()
            && cadaver.available()
        {
            let dwg = cadaver.encode(&sheet, Release::DWG)?;
            let dwg_prov = read_provenance_bytes(&dwg)?;
            check(dwg_prov.parts.len() == 2, "dwg parts len")?;
        }
        Ok(())
    }

    #[test]
    fn provenance_reads_xdata_fallback_and_handles_loose_sheet() -> Result<(), PaperError> {
        let bytes = concat!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n",
            "0\nSECTION\n2\nENTITIES\n",
            "0\nLINE\n5\n100\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n25.0\n21\n0.0\n31\n0.0\n",
            "1001\nARC_OWNER\n1000\nhousing.wall\n",
            "0\nENDSEC\n0\nEOF\n"
        )
        .as_bytes();
        let prov = read_provenance_bytes(bytes)?;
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
        let loose_dxf = dxf::dxf(&loose).map_err(PaperError::Write)?;
        let loose_prov = read_provenance_bytes(&loose_dxf)?;
        check(loose_prov.parts.is_empty(), "loose empty")?;
        Ok(())
    }
}
