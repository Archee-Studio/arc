use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use acadrust::EntityType;
use acadrust::entities::BoundaryEdge;
use arc_cad::P2;

use super::{Entry, Sheet, flat, pair, tidy};
use crate::page::{short, spot};

#[derive(Clone, Copy)]
struct AsciiLower<'a>(&'a str);

impl PartialEq for AsciiLower<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(other.0)
    }
}

impl Eq for AsciiLower<'_> {}

impl Hash for AsciiLower<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for byte in self.0.bytes() {
            state.write_u8(byte.to_ascii_lowercase());
        }
        state.write_u8(0xff);
    }
}

pub(super) const fn units(code: i16) -> &'static str {
    match code {
        1 => "inches",
        2 => "feet",
        3 => "miles",
        4 => "mm",
        5 => "cm",
        6 => "m",
        7 => "km",
        8 => "microinches",
        9 => "mils",
        10 => "yards",
        14 => "dm",
        _ => "no unit set",
    }
}

fn kind_name(entity: &EntityType) -> &'static str {
    let name = entity.as_entity().entity_type();
    if name.starts_with("DIMENSION_") {
        "DIMENSION"
    } else {
        name
    }
}

fn format_kinds(found: BTreeMap<&'static str, usize>) -> (usize, Vec<String>) {
    let mut most: Vec<(&'static str, usize)> = found.into_iter().collect();
    most.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let all = most.iter().map(|(_, count)| count).sum();
    let words = most
        .into_iter()
        .map(|(name, count)| format!("{name} {count}"));
    (all, words.collect())
}

pub(super) fn kinds<'e>(entities: impl Iterator<Item = &'e EntityType>) -> (usize, Vec<String>) {
    let mut found: BTreeMap<&'static str, usize> = BTreeMap::new();
    for entity in entities {
        *found.entry(kind_name(entity)).or_default() += 1;
    }
    format_kinds(found)
}

pub(super) fn layers(sheet: &Sheet<'_>) -> Vec<Entry> {
    let layer_refs: Vec<_> = sheet.doc.layers.iter().collect();
    let mut by_name: HashMap<AsciiLower<'_>, usize> = HashMap::with_capacity(layer_refs.len());
    let mut buckets: Vec<BTreeMap<&'static str, usize>> =
        (0..layer_refs.len()).map(|_| BTreeMap::new()).collect();
    for (idx, layer) in layer_refs.iter().enumerate() {
        by_name.entry(AsciiLower(&layer.name)).or_insert(idx);
    }
    for (entity, _) in sheet.shown() {
        if let Some(&idx) = by_name.get(&AsciiLower(&entity.common().layer))
            && let Some(bucket) = buckets.get_mut(idx)
        {
            *bucket.entry(kind_name(entity)).or_default() += 1;
        }
    }
    let mut out = Vec::with_capacity(layer_refs.len());
    for (layer, bucket) in layer_refs.into_iter().zip(buckets) {
        let (count, found) = format_kinds(bucket);
        let weight = layer
            .line_weight
            .millimeters()
            .map_or_else(String::new, |own| format!(", {} mm", short(own)));
        let line = if layer.line_type.is_empty() {
            "continuous".to_owned()
        } else {
            layer.line_type.to_ascii_lowercase()
        };
        let mut flags = Vec::new();
        if !layer.is_plottable {
            flags.push("no plot");
        }
        if layer.is_frozen() {
            flags.push("frozen");
        }
        if layer.is_locked() {
            flags.push("locked");
        }
        if layer.is_off() {
            flags.push("off");
        }
        let state = if flags.is_empty() {
            String::new()
        } else {
            format!(", {}", flags.join(", "))
        };
        let said = if found.is_empty() {
            "empty".to_owned()
        } else {
            found.join(", ")
        };
        let shown = format!("{}  {line}{weight}{state}: {said}", layer.name);
        out.push(Entry {
            name: layer.name.clone(),
            kind: "layer",
            text: Some(line),
            count: Some(count),
            shown,
            kinds: found,
            ..Entry::default()
        });
    }
    out
}

#[inline]
fn extend_point(bbox: &mut Option<(P2, P2)>, p: P2) {
    match bbox {
        Some((low, high)) => {
            if p.x < low.x {
                low.x = p.x;
            }
            if p.y < low.y {
                low.y = p.y;
            }
            if p.x > high.x {
                high.x = p.x;
            }
            if p.y > high.y {
                high.y = p.y;
            }
        }
        None => *bbox = Some((p, p)),
    }
}

#[inline]
fn extend_ring(bbox: &mut Option<(P2, P2)>, c: P2, r: f64) {
    extend_point(bbox, c.shift(-r, -r));
    extend_point(bbox, c.shift(r, r));
}

fn extend_hatch_bounds(hatch: &acadrust::entities::Hatch, bbox: &mut Option<(P2, P2)>) {
    for path in &hatch.paths {
        for edge in &path.edges {
            match edge {
                BoundaryEdge::Line(line) => {
                    extend_point(bbox, P2::new(line.start.x, line.start.y));
                    extend_point(bbox, P2::new(line.end.x, line.end.y));
                }
                BoundaryEdge::CircularArc(arc) => {
                    extend_ring(bbox, P2::new(arc.center.x, arc.center.y), arc.radius);
                }
                BoundaryEdge::EllipticArc(arc) => {
                    let r = arc.major_axis_endpoint.x.hypot(arc.major_axis_endpoint.y);
                    extend_ring(bbox, P2::new(arc.center.x, arc.center.y), r);
                }
                BoundaryEdge::Spline(spline) => {
                    for p in &spline.control_points {
                        extend_point(bbox, flat(*p));
                    }
                    for p in &spline.fit_points {
                        extend_point(bbox, P2::new(p.x, p.y));
                    }
                }
                BoundaryEdge::Polyline(poly) => {
                    for v in &poly.vertices {
                        extend_point(bbox, P2::new(v.x, v.y));
                    }
                }
            }
        }
    }
}

fn extend_entity_bounds(entity: &EntityType, bbox: &mut Option<(P2, P2)>) {
    match entity {
        EntityType::Point(own) => extend_point(bbox, flat(own.location)),
        EntityType::Line(own) => {
            extend_point(bbox, flat(own.start));
            extend_point(bbox, flat(own.end));
        }
        EntityType::Circle(own) => extend_ring(bbox, flat(own.center), own.radius),
        EntityType::Arc(own) => extend_ring(bbox, flat(own.center), own.radius),
        EntityType::Ellipse(own) => {
            let r = own.major_axis.x.hypot(own.major_axis.y);
            extend_ring(bbox, flat(own.center), r);
        }
        EntityType::Polyline(own) => {
            for v in &own.vertices {
                extend_point(bbox, flat(v.location));
            }
        }
        EntityType::Polyline2D(own) => {
            for v in &own.vertices {
                extend_point(bbox, flat(v.location));
            }
        }
        EntityType::Polyline3D(own) => {
            for v in &own.vertices {
                extend_point(bbox, flat(v.position));
            }
        }
        EntityType::LwPolyline(own) => {
            for v in &own.vertices {
                extend_point(bbox, P2::new(v.location.x, v.location.y));
            }
        }
        EntityType::Spline(own) => {
            for p in own.control_points.iter().chain(&own.fit_points) {
                extend_point(bbox, flat(*p));
            }
        }
        EntityType::Solid(own) => {
            extend_point(bbox, flat(own.first_corner));
            extend_point(bbox, flat(own.second_corner));
            extend_point(bbox, flat(own.third_corner));
            extend_point(bbox, flat(own.fourth_corner));
        }
        EntityType::Hatch(own) => extend_hatch_bounds(own, bbox),
        EntityType::Leader(own) => {
            for p in &own.vertices {
                extend_point(bbox, flat(*p));
            }
        }
        EntityType::Tolerance(own) => extend_point(bbox, flat(own.insertion_point)),
        EntityType::Table(own) => {
            let p = flat(own.insertion_point);
            extend_point(bbox, p);
            extend_point(bbox, p.shift(own.total_width(), -own.total_height()));
        }
        EntityType::Text(own) => extend_point(bbox, flat(own.insertion_point)),
        EntityType::MText(own) => extend_point(bbox, flat(own.insertion_point)),
        EntityType::Insert(own) => extend_point(bbox, flat(own.insert_point)),
        EntityType::Dimension(own) => {
            let base = own.base();
            extend_point(bbox, flat(base.definition_point));
            extend_point(bbox, flat(base.text_middle_point));
        }
        _ => {}
    }
}

pub(super) fn extents(sheet: &Sheet<'_>) -> Vec<Entry> {
    let header = &sheet.doc.header;
    let limits = (
        P2::new(
            header.model_space_limits_min.x,
            header.model_space_limits_min.y,
        ),
        P2::new(
            header.model_space_limits_max.x,
            header.model_space_limits_max.y,
        ),
    );
    let set = limits.0.to(limits.1) > 1e-9;
    let units = units(header.insertion_units);
    let version = sheet.doc.version.to_string();
    let system = if header.measurement == 1 {
        "metric"
    } else {
        "imperial"
    };
    let lw = if header.lineweight_display {
        "lwdisplay on"
    } else {
        "lwdisplay off"
    };
    let pstyle = if header.plotstyle_mode { "CTB" } else { "STB" };
    let dimassoc = header.dimension_associativity;
    let limit = if set {
        format!(", limits {} to {}", spot(limits.0), spot(limits.1))
    } else {
        String::new()
    };
    let mut out = Vec::with_capacity(sheet.spaces.len() + 1);
    out.push(Entry {
        name: "header".to_owned(),
        kind: "header",
        text: Some(version.clone()),
        low: set.then(|| pair(limits.0)),
        high: set.then(|| pair(limits.1)),
        shown: format!(
            "header  {version}, units {units}, {system}, {lw}, {pstyle}, dimassoc {dimassoc}{limit}"
        ),
        ..Entry::default()
    });
    let mut space_kinds: Vec<BTreeMap<&'static str, usize>> =
        (0..sheet.spaces.len()).map(|_| BTreeMap::new()).collect();
    let mut space_spans: Vec<Option<(P2, P2)>> = vec![None; sheet.spaces.len()];
    for entity in sheet.doc.entities() {
        if entity.common().invisible {
            continue;
        }
        let owner = entity.common().owner_handle;
        let Some(idx) = sheet.spaces.iter().position(|own| own.record == owner) else {
            continue;
        };
        if let Some(bucket) = space_kinds.get_mut(idx) {
            *bucket.entry(kind_name(entity)).or_default() += 1;
        }
        if let Some(bbox) = space_spans.get_mut(idx) {
            extend_entity_bounds(entity, bbox);
        }
    }
    for ((space, bucket), span) in sheet.spaces.iter().zip(space_kinds).zip(space_spans) {
        let (count, found) = format_kinds(bucket);
        let spans = span.map_or_else(String::new, |(low, high)| {
            format!(
                ", spans {} to {}, {} x {}",
                spot(low),
                spot(high),
                short(high.x - low.x),
                short(high.y - low.y)
            )
        });
        let paper = space.paper.map_or_else(String::new, |[wide, high]| {
            format!(", paper {} x {} mm", short(wide), short(high))
        });
        let said = if found.is_empty() {
            "empty".to_owned()
        } else {
            found.join(", ")
        };
        out.push(Entry {
            name: space.name.clone(),
            kind: "layout",
            count: Some(count),
            low: span.map(|(low, _)| pair(low)),
            high: span.map(|(_, high)| pair(high)),
            points: space
                .paper
                .map(|[wide, high]| vec![[tidy(wide), tidy(high)]])
                .unwrap_or_default(),
            shown: format!("{}  {count} entities{spans}{paper}: {said}", space.name),
            kinds: found,
            ..Entry::default()
        });
    }
    out
}

#[cfg(test)]
#[path = "count.test.rs"]
mod tests;
