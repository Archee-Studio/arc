mod bow;
mod dedup;
mod group;
mod hatch;
mod label;
mod origin;
mod setup;
mod sign;
mod table;
mod tie;

use acadrust::entities::{
    Arc, Circle, Dimension, DimensionAngular3Pt, DimensionDiameter, DimensionLinear,
    DimensionRadius, Ellipse, Leader, LeaderCreationType, Line, LwPolyline, LwVertex, Solid, Text,
    TextHorizontalAlignment,
};
use acadrust::{CadDocument, DwgWriter, DxfVersion, DxfWriter, EntityType, Handle, Vector2, Vector3};

pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{
    ARROW, Anchor, Dim, Item, Lead, Sheet, TEXT, Words, short_mark,
};
pub(crate) use crate::ink::radius::Radius;
pub(crate) use crate::rules::standard::Look;
pub(crate) use crate::rules::steer::Steer;
use crate::write::outfile::dedup::{ROLE_AXIS, ROLE_MADE, ROLE_THIN};
use crate::write::outfile::label::measured;
use crate::write::outfile::setup::{DOTTED, STYLE, block, page, start};
use crate::write::outfile::tie::{Grid, bind, react};

type Made<T> = Result<T, String>;

fn tidy(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 1e9).round() / 1e9;
    if !rounded.is_finite() {
        value
    } else if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

#[must_use]
pub(crate) fn coded(text: &str) -> String {
    crate::ink::paper::coded(text)
        .replace('\u{2300}', "%%c")
        .replace('\u{b0}', "%%d")
        .replace('\u{b1}', "%%p")
        .chars()
        .filter_map(|ch| match ch {
            '\r' | '\n' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

struct Writer {
    doc: CadDocument,
    grid: Grid,
    blocks: usize,
    tables: usize,
    size: f64,
    kept: Vec<(String, Vec<Item>)>,
    look: Look,
    held: group::Held,
    steer: Steer,
}

const FITS: f64 = 0.999;

impl Writer {
    fn v2(&self, p: P2) -> Vector2 {
        Vector2::new(tidy(p.x * self.size), tidy(p.y * self.size))
    }

    fn v3(&self, p: P2) -> Vector3 {
        Vector3::new(tidy(p.x * self.size), tidy(p.y * self.size), 0.0)
    }

    fn flat(&self, p: P2) -> P2 {
        let p = self.v2(p);
        P2::new(p.x, p.y)
    }

    fn put(&mut self, mut entity: EntityType, ink: Ink, owner: Option<Handle>) -> Made<Handle> {
        let common = entity.common_mut();
        self.steer
            .layer_for(&self.look, ink)
            .clone_into(&mut common.layer);
        if let Some(owner) = owner {
            common.owner_handle = owner;
        }
        self.doc.add_entity(entity).map_err(|err| err.to_string())
    }

    fn path(&mut self, path: &Path2, ink: Ink, owner: Option<Handle>) -> Made<Handle> {
        let mut entity = match path {
            Path2::Line(a, b) => EntityType::Line(Line::from_points(self.v3(*a), self.v3(*b))),
            Path2::Arc { center, radius, .. } if path.closed() => EntityType::Circle(
                Circle::from_center_radius(self.v3(*center), tidy(*radius * self.size)),
            ),
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => {
                let (start, end) = ordered(*from, *sweep);
                EntityType::Arc(Arc::from_center_radius_angles(
                    self.v3(*center),
                    tidy(*radius * self.size),
                    start,
                    end,
                ))
            }
            Path2::Ellipse {
                center,
                major,
                ratio,
                from,
                sweep,
            } => {
                let (start, end) = if path.closed() {
                    (0.0, std::f64::consts::TAU)
                } else {
                    ordered(*from, *sweep)
                };
                EntityType::Ellipse(Ellipse {
                    center: self.v3(*center),
                    major_axis: self.v3(*major),
                    minor_axis_ratio: *ratio,
                    start_parameter: start,
                    end_parameter: end,
                    ..Ellipse::default()
                })
            }
            Path2::Bend(points) => {
                let closed = path.closed();
                let kept = points.len() - usize::from(closed);
                EntityType::LwPolyline(LwPolyline {
                    vertices: points
                        .iter()
                        .take(kept)
                        .map(|(p, bulge)| LwVertex {
                            bulge: *bulge,
                            ..LwVertex::new(self.v2(*p))
                        })
                        .collect(),
                    is_closed: closed,
                    ..LwPolyline::new()
                })
            }
            Path2::Poly(points) => EntityType::LwPolyline(LwPolyline {
                vertices: points.iter().map(|p| LwVertex::new(self.v2(*p))).collect(),
                ..LwPolyline::new()
            }),
        };
        if ink == Ink::Center
            && matches!(path, Path2::Line(..))
            && let Some(scale) = short_mark(path.length(), &self.look.pen(ink).dash)
        {
            entity.common_mut().linetype_scale = scale * FITS;
        }
        self.put(entity, ink, owner)
    }

    fn words(&mut self, words: &Words, owner: Option<Handle>) -> Made<()> {
        for one in words.split() {
            self.word(&one, owner)?;
        }
        Ok(())
    }

    fn word(&mut self, words: &Words, owner: Option<Handle>) -> Made<()> {
        let mut text = Text::with_value(coded(&words.text), self.v3(words.at))
            .with_height(words.height * self.size)
            .with_rotation(words.turn);
        STYLE.clone_into(&mut text.style);
        text.horizontal_alignment = match words.anchor {
            Anchor::Left => TextHorizontalAlignment::Left,
            Anchor::Middle => TextHorizontalAlignment::Center,
            Anchor::Right => TextHorizontalAlignment::Right,
        };
        if words.anchor != Anchor::Left {
            text.alignment_point = Some(self.v3(words.at));
        }
        self.put(EntityType::Text(text), words.ink, owner)
            .map(|_| ())
    }

    fn arrow(&mut self, tip: P2, from: P2, size: f64, owner: Option<Handle>) -> Made<()> {
        let way = tip.way(from);
        let base = tip.along(way, size);
        let side = way.left();
        let solid = Solid::triangle(
            self.v3(tip),
            self.v3(base.along(side, size / 6.0)),
            self.v3(base.along(side, -size / 6.0)),
        );
        self.put(EntityType::Solid(solid), Ink::Dim, owner)
            .map(|_| ())
    }

    fn fill(&mut self, points: &[P2], owner: Option<Handle>) -> Made<()> {
        let Some((first, rest)) = points.split_first() else {
            return Ok(());
        };
        let a = self.v3(*first);
        for pair in rest.windows(2) {
            let [b, c] = *pair else { continue };
            let solid = Solid::triangle(a, self.v3(b), self.v3(c));
            self.put(EntityType::Solid(solid), Ink::Dim, owner)?;
        }
        Ok(())
    }

    fn lead(
        &mut self,
        lead: &Lead,
        owner: Option<Handle>,
        to: Option<(Handle, LeaderCreationType)>,
    ) -> Made<()> {
        let points = lead.points.iter().map(|p| self.v3(*p)).collect();
        let mut leader = Leader::from_vertices(points);
        leader.creation_type = LeaderCreationType::NoAnnotation;
        leader.text_height = TEXT * self.size;
        leader.arrow_enabled = lead.arrow > 0.0;
        (if lead.dot { DOTTED } else { STYLE }).clone_into(&mut leader.dimension_style);
        if let Some((handle, kind)) = to {
            leader.creation_type = kind;
            leader.annotation_handle = handle;
        }
        let made = self.put(EntityType::Leader(leader), Ink::Dim, owner)?;
        if let Some((handle, _)) = to {
            react(&mut self.doc, handle, made);
        }
        Ok(())
    }

    fn dim(&mut self, dim: &Dim) -> Made<()> {
        let prev = std::mem::replace(&mut self.steer.layer, dim.layer.clone());
        let res = self.dim_inner(dim);
        self.steer.layer = prev;
        res
    }

    fn dim_inner(&mut self, dim: &Dim) -> Made<()> {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name)?);
        for (a, b) in dim.lines() {
            self.path(&Path2::Line(a, b), Ink::Dim, owner)?;
        }
        for (tip, from) in dim.arrows() {
            self.arrow(tip, from, dim.head(), owner)?;
        }
        let words = dim.words();
        self.words(&words, owner)?;
        let mut linear = DimensionLinear::rotated(self.v3(dim.a), self.v3(dim.b), dim.turn);
        linear.definition_point = self.v3(dim.ends().1);
        linear.base.definition_point = linear.definition_point;
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        linear.base.text_middle_point = self.v3(words.at.along(up, TEXT / 2.0));
        linear.base.text_user_positioned = true;
        let (from, to) = (self.flat(dim.a), self.flat(dim.b));
        let way = P2::new(dim.turn.cos(), dim.turn.sin());
        let real = tidy(P2::new(to.x - from.x, to.y - from.y).dot(way).abs());
        linear.base.text = if (real - dim.value).abs() < 0.02 {
            measured(&dim.label, dim.value)
        } else {
            coded(&dim.label)
        };
        linear.base.user_text = Some(linear.base.text.clone());
        STYLE.clone_into(&mut linear.base.style_name);
        linear.base.block_name = name;
        linear.base.actual_measurement = real;
        let made = EntityType::Dimension(Box::new(Dimension::Linear(linear)));
        let handle = self.put(made, Ink::Dim, None)?;
        bind(&mut self.doc, &self.grid, handle, (from, to));
        Ok(())
    }

    fn angle(&mut self, angle: &Angle) -> Made<()> {
        let prev = std::mem::replace(&mut self.steer.layer, angle.layer.clone());
        let res = self.angle_inner(angle);
        self.steer.layer = prev;
        res
    }

    fn angle_inner(&mut self, angle: &Angle) -> Made<()> {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name)?);
        for part in angle.parts() {
            self.item(&part, owner)?;
        }
        let spot = |r: f64, turn: f64| {
            let r = if r < 0.01 { angle.r } else { r };
            self.v3(angle.center.polar(r, turn))
        };
        let end = angle.from + angle.sweep;
        let mut made = DimensionAngular3Pt::new(
            self.v3(angle.center),
            spot(angle.starts.0, angle.from),
            spot(angle.starts.1, end),
        );
        made.definition_point = spot(angle.r, angle.from + angle.sweep / 2.0);
        made.base.definition_point = made.definition_point;
        let words = angle.words();
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        made.base.text_middle_point = self.v3(words.at.along(up, TEXT / 2.0));
        made.base.text_user_positioned = true;
        made.base.text = coded(&angle.label);
        made.base.user_text = Some(made.base.text.clone());
        STYLE.clone_into(&mut made.base.style_name);
        made.base.block_name = name;
        made.base.actual_measurement = tidy(angle.sweep);
        let made = EntityType::Dimension(Box::new(Dimension::Angular3Pt(made)));
        self.put(made, Ink::Dim, None).map(|_| ())
    }

    fn radius(&mut self, radius: &Radius) -> Made<()> {
        let prev = std::mem::replace(&mut self.steer.layer, radius.layer.clone());
        let res = self.radius_inner(radius);
        self.steer.layer = prev;
        res
    }

    fn radius_inner(&mut self, radius: &Radius) -> Made<()> {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name)?);
        for part in radius.parts() {
            self.item(&part, owner)?;
        }
        let (center, tip) = (radius.center, radius.tip);
        let far = center.along(tip.way(center), center.to(tip));
        let mut made = if radius.whole {
            Dimension::Diameter(DimensionDiameter::new(self.v3(tip), self.v3(far)))
        } else {
            Dimension::Radius(DimensionRadius::new(self.v3(center), self.v3(tip)))
        };
        let spot = if radius.whole { far } else { center };
        let (spot, text) = (self.v3(spot), self.v3(radius.text));
        let real = if radius.whole { 2.0 } else { 1.0 } * center.to(tip) * self.size;
        let base = made.base_mut();
        base.definition_point = spot;
        base.text_middle_point = text;
        base.text_user_positioned = true;
        base.text = if (real - radius.value).abs() < 0.02 {
            measured(&radius.label, radius.value)
        } else {
            coded(&radius.label)
        };
        base.user_text = Some(base.text.clone());
        STYLE.clone_into(&mut base.style_name);
        base.block_name = name;
        base.actual_measurement = tidy(real);
        let made = EntityType::Dimension(Box::new(made));
        self.put(made, Ink::Dim, None).map(|_| ())
    }

    fn stroke(&mut self, stroke: &Stroke, owner: Option<Handle>, role: u8) -> Made<()> {
        let handle = self.path(&stroke.path, stroke.ink, owner)?;
        if owner.is_none() {
            let path = stroke.path.moved(self.size, 0.0, P2::default());
            if role & (ROLE_MADE | ROLE_THIN) != 0 {
                self.held.lines.push((handle, stroke.path.clone()));
            }
            if role & ROLE_AXIS != 0 {
                self.held.axes.push((handle, stroke.path.clone()));
            }
            if role & ROLE_MADE != 0 {
                self.grid.add(handle, path);
            } else if role & (ROLE_AXIS | ROLE_THIN) == (ROLE_AXIS | ROLE_THIN) {
                self.grid.axis(handle, path.clone());
                self.grid.thin(handle, path);
            } else if role & ROLE_AXIS != 0 {
                self.grid.axis(handle, path);
            } else if role & ROLE_THIN != 0 {
                self.grid.thin(handle, path);
            }
        }
        Ok(())
    }

    fn item(&mut self, item: &Item, owner: Option<Handle>) -> Made<()> {
        match item {
            Item::Stroke(stroke) => self.stroke(stroke, owner, dedup::role(stroke.ink)),
            Item::Words(words) => self.words(words, owner),
            Item::Dim(dim) => self.dim(dim),
            Item::Angle(angle) => match angle.long {
                Some(long) => self.bow(angle, long),
                None => self.angle(angle),
            },
            Item::Radius(radius) => self.radius(radius),
            Item::Hatch(hatch) => self.hatch(hatch),
            Item::Arrow { tip, from } => self.arrow(*tip, *from, ARROW, owner),
            Item::Lead(lead) => self.lead(lead, owner, None),
            Item::Fill(points) => self.fill(points, owner),
            Item::Shade { .. } => Ok(()),
            Item::Sign(sign) => self.sign(sign, owner),
        }
    }
}

fn ordered(from: f64, sweep: f64) -> (f64, f64) {
    if !from.is_finite() || !sweep.is_finite() {
        return (0.0, 0.0);
    }
    let whole = std::f64::consts::TAU;
    let low = if sweep < 0.0 { from + sweep } else { from }.rem_euclid(whole);
    (low, (low + sweep.abs()).rem_euclid(whole))
}

fn reach(sheet: &Sheet) -> Option<Box2> {
    let size = 1.0 / sheet.scale;
    let area = crate::layout::sheet::extent(&sheet.items)?;
    let go = |p: P2| P2::new(p.x * size, p.y * size);
    Some(Box2 {
        low: go(area.low),
        high: go(area.high),
    })
}

fn build(sheet: &Sheet) -> Made<CadDocument> {
    if !sheet.scale.is_finite() || sheet.scale <= 0.0 {
        return Err("the drawing scale must be finite and positive".to_owned());
    }
    if !sheet.width.is_finite()
        || !sheet.height.is_finite()
        || sheet.width <= 0.0
        || sheet.height <= 0.0
    {
        return Err("the sheet size must be finite and positive".to_owned());
    }
    let mut writer = Writer {
        doc: start(sheet)?,
        grid: Grid::default(),
        blocks: 0,
        tables: 0,
        kept: Vec::new(),
        size: 1.0 / sheet.scale,
        look: sheet.look.clone(),
        held: group::Held::default(),
        steer: Steer::default(),
    };
    let steps = dedup::plan(&sheet.items, writer.size);
    let last = |item: &Item| matches!(item, Item::Dim(_) | Item::Hatch(_));
    for (item, (skip, role)) in sheet.items.iter().zip(&steps) {
        if !last(item) && !skip {
            match item {
                Item::Stroke(stroke) => writer.stroke(stroke, None, *role)?,
                _ => writer.item(item, None)?,
            }
        }
    }
    for item in sheet.items.iter().filter(|item| last(item)) {
        writer.item(item, None)?;
    }
    group::groups(&mut writer.doc, &sheet.parts, &writer.held);
    let owner = page(&mut writer.doc, sheet, reach(sheet))?;
    writer.size = 1.0;
    for item in &sheet.frame {
        writer.item(item, Some(owner))?;
    }
    origin::keep(&mut writer.doc, sheet.source.as_deref());
    Ok(writer.doc)
}

pub(crate) fn dxf(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let doc = build(sheet)?;
    let body = DxfWriter::new(&doc)
        .write_to_vec()
        .map_err(|err| err.to_string())?;
    let Some(source) = &sheet.source else {
        return Ok(body);
    };
    let mut out = Vec::with_capacity(source.len() + 16 + body.len());
    for line in source.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        for part in line.split('\r') {
            out.extend_from_slice(b"999\r\n");
            out.extend_from_slice(part.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
    }
    out.extend(body);
    Ok(out)
}

pub(crate) fn dwg(sheet: &Sheet, version: DxfVersion) -> Result<Vec<u8>, String> {
    let mut doc = build(sheet)?;
    doc.version = version;
    DwgWriter::write_to_vec(&doc).map_err(|err| err.to_string())
}
