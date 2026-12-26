mod angle;

use std::f64::consts::PI;

use acadrust::entities::{
    Arc, Block, BlockEnd, Dimension, DimensionAligned, DimensionDiameter, DimensionLinear,
    DimensionRadius, EntityType, Line, Text, TextHorizontalAlignment, TextVerticalAlignment,
};
use acadrust::tables::BlockRecord;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::ops::Measure;

use crate::change::act::put;
use crate::change::facts::bare;

type Done<T> = Result<T, String>;

const HEIGHT: f64 = 3.5;
pub(in crate::change) const ARROW: f64 = 2.5;
const GAP: f64 = 1.0;
const OVER: f64 = 2.0;

struct Bow {
    centre: [f64; 2],
    r: f64,
    angles: [f64; 2],
}

struct Picture {
    bow: Option<Bow>,
    lines: Vec<[f64; 4]>,
    words: String,
    spot: [f64; 2],
    turn: f64,
    value: f64,
    k: f64,
}

impl Picture {
    fn new(k: f64) -> Self {
        Self {
            bow: None,
            lines: Vec::new(),
            words: String::new(),
            spot: [0.0, 0.0],
            turn: 0.0,
            value: 0.0,
            k,
        }
    }

    fn line(&mut self, a: [f64; 2], b: [f64; 2]) {
        self.lines.push([a[0], a[1], b[0], b[1]]);
    }

    fn arrow(&mut self, tip: [f64; 2], dx: f64, dy: f64) {
        for side in [-1.0, 1.0] {
            let angle = dy.atan2(dx) + side * (PI / 12.0);
            self.line(
                tip,
                [
                    (ARROW * self.k).mul_add(angle.cos(), tip[0]),
                    (ARROW * self.k).mul_add(angle.sin(), tip[1]),
                ],
            );
        }
    }

    fn reach(&mut self, from: [f64; 2], to: [f64; 2]) {
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        if long < 1e-9 {
            return;
        }
        let (ux, uy) = ((to[0] - from[0]) / long, (to[1] - from[1]) / long);
        let (gap, over) = (GAP * self.k, OVER * self.k);
        self.line(
            [ux.mul_add(gap, from[0]), uy.mul_add(gap, from[1])],
            [ux.mul_add(over, to[0]), uy.mul_add(over, to[1])],
        );
    }

    fn above(&mut self, at: [f64; 2], turn: f64) {
        let (sin, cos) = (turn + 90.0).to_radians().sin_cos();
        let gap = GAP * self.k;
        self.spot = [cos.mul_add(gap, at[0]), sin.mul_add(gap, at[1])];
        self.turn = turn;
    }
}

fn readable(turn: f64) -> f64 {
    let level = turn.rem_euclid(180.0);
    if level > 90.0 + 1e-6 {
        level - 180.0
    } else {
        level
    }
}

pub(in crate::change) fn spoken(value: f64, prefix: &str) -> String {
    let fixed = format!("{value:.2}");
    let trimmed = if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.')
    } else {
        fixed.as_str()
    };
    format!("{prefix}{}", trimmed.replace('.', ","))
}

fn four(p: &[f64]) -> Done<[f64; 4]> {
    match p {
        [a, b, c, d] if p.iter().all(|value| value.is_finite()) => Ok([*a, *b, *c, *d]),
        _ => Err("a dimension takes two points, x, y, x, y".to_owned()),
    }
}

fn two(at: &[f64]) -> Done<[f64; 2]> {
    match at {
        [x, y] if x.is_finite() && y.is_finite() => Ok([*x, *y]),
        _ => Err("a dimension is placed at one x, y pair".to_owned()),
    }
}

fn round(p: [f64; 4], at: [f64; 2], measure: Measure, k: f64) -> Done<Picture> {
    let whole = measure == Measure::Diameter;
    let [cx, cy, px, py] = p;
    let r = (px - cx).hypot(py - cy);
    if r <= 1e-9 {
        return Err("a radius needs a point away from the centre".to_owned());
    }
    let (ux, uy) = ((px - cx) / r, (py - cy) / r);
    let far = if whole {
        [ux.mul_add(-r, cx), uy.mul_add(-r, cy)]
    } else {
        [cx, cy]
    };
    let mut out = Picture::new(k);
    out.line(far, [px, py]);
    out.arrow([px, py], -ux, -uy);
    if whole {
        out.arrow(far, ux, uy);
    }
    out.line([px, py], at);
    out.value = if whole { 2.0 * r } else { r };
    out.words = spoken(out.value, if whole { "Ø" } else { "R" });
    out.spot = at;
    Ok(out)
}

fn level(p: [f64; 4], at: [f64; 2]) -> bool {
    let (mx, my) = (f64::midpoint(p[0], p[2]), f64::midpoint(p[1], p[3]));
    (at[1] - my).abs() >= (at[0] - mx).abs()
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Level,
    Upright,
    Turned(f64),
    Along,
}

impl Way {
    fn of(asked: &Asked<'_>, p: [f64; 4], at: [f64; 2]) -> Done<Self> {
        match (asked.measure, asked.turn) {
            (Measure::Linear, Some(turn)) if turn.is_finite() => Ok(Self::Turned(turn)),
            (Measure::Linear, Some(_)) => Err("a dimension turns by a plain angle".to_owned()),
            (Measure::Linear, None) if level(p, at) => Ok(Self::Level),
            (Measure::Linear, None) => Ok(Self::Upright),
            _ => Ok(Self::Along),
        }
    }
}

fn straight(p: [f64; 4], at: [f64; 2], way: Way, k: f64) -> Picture {
    let [x0, y0, x1, y1] = p;
    let (mut a, mut b) = ([x0, y0], [x1, y1]);
    if let Way::Turned(turn) = way {
        let (uy, ux) = turn.to_radians().sin_cos();
        for foot in [&mut a, &mut b] {
            let along = (foot[0] - at[0]).mul_add(ux, (foot[1] - at[1]) * uy);
            *foot = [ux.mul_add(along, at[0]), uy.mul_add(along, at[1])];
        }
    } else if way == Way::Level {
        (a[1], b[1]) = (at[1], at[1]);
    } else if way == Way::Upright {
        (a[0], b[0]) = (at[0], at[0]);
    } else {
        let long = (x1 - x0).hypot(y1 - y0);
        let long = if long > 0.0 { long } else { 1.0 };
        let (nx, ny) = (-(y1 - y0) / long, (x1 - x0) / long);
        let off = (at[0] - x0).mul_add(nx, (at[1] - y0) * ny);
        a = [nx.mul_add(off, x0), ny.mul_add(off, y0)];
        b = [nx.mul_add(off, x1), ny.mul_add(off, y1)];
    }
    let mut out = Picture::new(k);
    for (from, to) in [([x0, y0], a), ([x1, y1], b)] {
        out.reach(from, to);
    }
    out.line(a, b);
    let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
    out.arrow(a, angle.cos(), angle.sin());
    out.arrow(b, -angle.cos(), -angle.sin());
    out.value = (b[0] - a[0]).hypot(b[1] - a[1]);
    let middle = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
    out.above(middle, readable(angle.to_degrees()));
    out.words = spoken(out.value, "");
    out
}

fn flat(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn record(doc: &mut CadDocument, reuse: Option<&str>) -> Done<(String, Handle)> {
    if let Some(name) = reuse
        && let Some(old) = doc.block_records.get(name).cloned()
        && old.is_anonymous()
    {
        for handle in old.entity_handles {
            doc.remove_entity(handle);
        }
        if let Some(own) = doc.block_records.get_mut(name) {
            own.entity_handles.clear();
        }
        return Ok((name.to_owned(), old.handle));
    }
    let name = (1..100_000_u32)
        .map(|at| format!("*D{at}"))
        .find(|name| !doc.block_records.contains(name))
        .ok_or("the drawing has no free name for the picture of a size")?;
    let mut record = BlockRecord::new(&name);
    record.handle = doc.allocate_handle();
    record.flags.anonymous = true;
    let (begin, end) = (doc.allocate_handle(), doc.allocate_handle());
    (record.block_entity_handle, record.block_end_handle) = (begin, end);
    let owner = record.handle;
    doc.block_records
        .add(record)
        .map_err(|err| err.to_string())?;
    let mut head = EntityType::Block(Block::new(&name, Vector3::ZERO));
    let mut tail = EntityType::BlockEnd(BlockEnd::new());
    for (entity, handle) in [(&mut head, begin), (&mut tail, end)] {
        let common = entity.common_mut();
        (common.handle, common.owner_handle) = (handle, owner);
        "0".clone_into(&mut common.layer);
    }
    put(doc, head)?;
    put(doc, tail)?;
    Ok((name, owner))
}

pub(in crate::change) struct Asked<'a> {
    pub(in crate::change) p: &'a [f64],
    pub(in crate::change) at: &'a [f64],
    pub(in crate::change) measure: Measure,
    pub(in crate::change) turn: Option<f64>,
    pub(in crate::change) layer: &'a str,
    pub(in crate::change) style: &'a str,
    pub(in crate::change) look: &'a str,
    pub(in crate::change) text: &'a str,
    pub(in crate::change) scale: f64,
}

fn printed_so() -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".to_owned()));
    record.add_value(XDataValue::ControlString("{".to_owned()));
    for (code, value) in [(78, 8), (271, 2), (278, 44)] {
        record.add_value(XDataValue::Integer16(code));
        record.add_value(XDataValue::Integer16(value));
    }
    record.add_value(XDataValue::ControlString("}".to_owned()));
    record
}

fn worded(text: &str, value: &str) -> String {
    let Some((before, _)) = text.split_once("<>") else {
        return if text.is_empty() {
            value.to_owned()
        } else {
            bare(text)
        };
    };
    let marked = bare(before).ends_with(['Ø', '\u{2300}', 'R']);
    let value = if marked {
        value.trim_start_matches(['Ø', 'R'])
    } else {
        value
    };
    bare(&text.replace("<>", value))
}

pub(in crate::change) fn scale_of(doc: &CadDocument, block: &str) -> f64 {
    let handles = doc
        .block_records
        .get(block)
        .map(|own| own.entity_handles.clone())
        .unwrap_or_default();
    handles
        .iter()
        .find_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::Text(own)) => Some(own.height / HEIGHT),
            _ => None,
        })
        .filter(|k| k.is_finite() && *k > 0.0)
        .unwrap_or(1.0)
}

pub(in crate::change) fn look_for(doc: &CadDocument, kept: Option<&str>) -> String {
    let held = |name: &str| doc.dim_styles.contains(name);
    kept.filter(|name| held(name))
        .map(str::to_owned)
        .or_else(|| Some(doc.header.current_dimstyle_name.clone()).filter(|name| held(name)))
        .or_else(|| doc.dim_styles.names().next().map(str::to_owned))
        .unwrap_or_else(|| "Standard".to_owned())
}

fn entity(measure: Measure, way: Way, [x0, y0, x1, y1]: [f64; 4], at: [f64; 2]) -> Dimension {
    let (a, b) = (flat(x0, y0), flat(x1, y1));
    match (measure, way) {
        (Measure::Radius, _) => Dimension::Radius(DimensionRadius::new(a, b)),
        (Measure::Diameter, _) => {
            let r = (x1 - x0).hypot(y1 - y0);
            let (ux, uy) = ((x1 - x0) / r, (y1 - y0) / r);
            let far = flat(ux.mul_add(-r, x0), uy.mul_add(-r, y0));
            Dimension::Diameter(DimensionDiameter::new(b, far))
        }
        (_, Way::Level) => {
            let mut own = DimensionLinear::horizontal(a, b);
            own.definition_point = flat(x1, at[1]);
            Dimension::Linear(own)
        }
        (_, Way::Upright) => {
            let mut own = DimensionLinear::vertical(a, b);
            own.definition_point = flat(at[0], y1);
            Dimension::Linear(own)
        }
        (_, Way::Turned(turn)) => {
            let mut own = DimensionLinear::rotated(a, b, turn.to_radians());
            let (uy, ux) = turn.to_radians().sin_cos();
            let along = (x1 - at[0]).mul_add(ux, (y1 - at[1]) * uy);
            own.definition_point = flat(ux.mul_add(along, at[0]), uy.mul_add(along, at[1]));
            Dimension::Linear(own)
        }
        (_, Way::Along) => {
            let mut own = DimensionAligned::new(a, b);
            let long = (x1 - x0).hypot(y1 - y0);
            let long = if long > 0.0 { long } else { 1.0 };
            let (nx, ny) = (-(y1 - y0) / long, (x1 - x0) / long);
            let off = (at[0] - x0).mul_add(nx, (at[1] - y0) * ny);
            own.definition_point = flat(nx.mul_add(off, x1), ny.mul_add(off, y1));
            Dimension::Aligned(own)
        }
    }
}

pub(in crate::change) fn sized(
    doc: &mut CadDocument,
    asked: &Asked<'_>,
    reuse: Option<&str>,
) -> Done<EntityType> {
    let at = two(asked.at)?;
    let (picture, mut size) = if asked.measure == Measure::Angular {
        let p = angle::six(asked.p)?;
        (angle::picture(p, at, asked.scale)?, angle::entity(p, at))
    } else {
        let p = four(asked.p)?;
        let way = Way::of(asked, p, at)?;
        let picture = match asked.measure {
            Measure::Radius | Measure::Diameter => round(p, at, asked.measure, asked.scale)?,
            _ => straight(p, at, way, asked.scale),
        };
        (picture, entity(asked.measure, way, p, at))
    };
    let (name, owner) = record(doc, reuse)?;
    let mut drawn: Vec<EntityType> = picture
        .lines
        .iter()
        .map(|[x0, y0, x1, y1]| EntityType::Line(Line::from_points(flat(*x0, *y0), flat(*x1, *y1))))
        .collect();
    drawn.extend(picture.bow.as_ref().map(|bow| {
        EntityType::Arc(Arc::from_center_radius_angles(
            flat(bow.centre[0], bow.centre[1]),
            bow.r,
            bow.angles[0].to_radians(),
            bow.angles[1].to_radians(),
        ))
    }));
    let spot = flat(picture.spot[0], picture.spot[1]);
    let mut words = Text::with_value(worded(asked.text, &picture.words), spot)
        .with_height(HEIGHT * asked.scale);
    words.horizontal_alignment = TextHorizontalAlignment::Center;
    words.vertical_alignment = TextVerticalAlignment::Bottom;
    words.alignment_point = Some(spot);
    words.rotation = picture.turn.to_radians();
    asked.style.clone_into(&mut words.style);
    drawn.push(EntityType::Text(words));
    for mut entity in drawn {
        let common = entity.common_mut();
        common.owner_handle = owner;
        asked.layer.clone_into(&mut common.layer);
        put(doc, entity)?;
    }
    let base = size.base_mut();
    base.block_name = name;
    base.text_middle_point = spot;
    base.text_user_positioned = true;
    base.actual_measurement = picture.value;
    asked.text.clone_into(&mut base.text);
    asked.layer.clone_into(&mut base.common.layer);
    asked.look.clone_into(&mut base.style_name);
    base.common.extended_data.upsert_record(printed_so());
    Ok(EntityType::Dimension(Box::new(size)))
}

#[cfg(test)]
#[path = "dimension.test.rs"]
mod tests;
