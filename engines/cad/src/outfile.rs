mod bow;
mod curve;
mod dedup;
mod group;
mod hatch;
mod label;
mod marks;
mod order;
mod origin;
mod set;
mod setup;
mod sign;
mod table;
mod tie;

use std::io::Cursor;

use acadrust::entities::{
    Arc, Circle, Dimension, DimensionAngular3Pt, DimensionDiameter, DimensionLinear,
    DimensionRadius, Ellipse, Line, LwPolyline, LwVertex, MText, Text, TextHorizontalAlignment,
    mtext::AttachmentPoint,
};
use acadrust::{CadDocument, DwgWriter, DxfWriter, EntityType, Handle, Vector2, Vector3};

use crate::angle::Angle;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Anchor, Dim, Drawing, Item, Sheet, TEXT, Words, short_mark};
use crate::radius::Radius;
use crate::standard::Look;
use crate::steer::Steer;
use curve::curve;
use dedup::{ROLE_AXIS, ROLE_MADE, ROLE_THIN};
use label::measured;
pub use origin::{Kind, Origin, Said, origin, said};
pub use set::{Leaf, dwg_set, dxf_set};
use setup::{DOTTED, STYLE, block, page, start};
use tie::{Grid, bind, react};

type Made<T> = Result<T, String>;

fn tidy(value: f64) -> f64 {
    let value = (value * 1e9).round() / 1e9;
    if value == 0.0 { 0.0 } else { value }
}

#[must_use]
pub fn coded(text: &str) -> String {
    let base = crate::paper::coded(text)
        .replace('\u{2300}', "%%c")
        .replace('\u{b0}', "%%d")
        .replace('\u{b1}', "%%p");
    label::normalize_stack(&base)
}

struct Writer {
    doc: CadDocument,
    grid: Grid,
    blocks: usize,
    tables: usize,
    size: f64,
    line: f64,
    style: String,
    dotted: String,
    arrow: f64,
    kept: Vec<Kept>,
    look: Look,
    held: group::Held,
    steer: Steer,
}

struct Kept {
    name: String,
    parts: Vec<Item>,
    line: f64,
}

const FITS: f64 = 0.999;

impl Writer {
    fn new(doc: CadDocument, sheet: &Sheet) -> Self {
        Self {
            doc,
            grid: Grid::default(),
            blocks: 0,
            tables: 0,
            size: 1.0 / sheet.scale,
            line: 1.0,
            style: STYLE.to_owned(),
            dotted: DOTTED.to_owned(),
            arrow: sheet.arrow,
            kept: Vec::new(),
            look: sheet.look.clone(),
            held: group::Held::default(),
            steer: Steer::default(),
        }
    }

    fn model(&mut self, items: &[Item], parts: &[Drawing]) -> Made<()> {
        let steps = dedup::plan(items, self.size);
        let skip_parens = order::skip_redundant_parens(items);
        let last = |item: &Item| matches!(item, Item::Dim(_) | Item::Hatch(_));
        for ((item, (skip, role)), drop_paren) in items.iter().zip(&steps).zip(&skip_parens) {
            if !last(item) && !skip && !drop_paren {
                match item {
                    Item::Stroke(stroke) => self.stroke(stroke, None, *role)?,
                    _ => self.item(item, None)?,
                }
            }
        }
        for item in items.iter().filter(|item| last(item)) {
            self.item(item, None)?;
        }
        group::groups(&mut self.doc, parts, &self.held, &self.look);
        Ok(())
    }

    fn frame(&mut self, sheet: &Sheet, owner: Handle) -> Made<()> {
        self.size = 1.0;
        let skip_frame = order::skip_redundant_parens(&sheet.frame);
        for (item, drop_paren) in sheet.frame.iter().zip(&skip_frame) {
            if !drop_paren {
                self.item(item, Some(owner))?;
            }
        }
        Ok(())
    }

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
        if self.steer.layer.is_some() {
            let pen = self.look.pen(ink);
            common.line_weight = setup::weight(pen.width);
            pen.line.clone_into(&mut common.linetype);
        }
        if (self.line - 1.0).abs() > 1e-9 {
            common.linetype_scale *= self.line;
        }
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
            Path2::Poly(points) => {
                let bent: Vec<Vector3> = points.iter().map(|p| self.v3(*p)).collect();
                match curve(&bent) {
                    Some(spline) => EntityType::Spline(spline),
                    None => {
                        let closed = path.closed();
                        let kept = points.len() - usize::from(closed);
                        EntityType::LwPolyline(LwPolyline {
                            vertices: points
                                .iter()
                                .take(kept)
                                .map(|p| LwVertex::new(self.v2(*p)))
                                .collect(),
                            is_closed: closed,
                            ..LwPolyline::new()
                        })
                    }
                }
            }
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
        if words.text.contains(crate::paper::STACK) {
            let mut mtext = MText::with_value(coded(&words.text), self.v3(words.at));
            mtext.height = words.height * self.size;
            mtext.rotation = words.turn;
            mtext.rectangle_width = 0.0;
            STYLE.clone_into(&mut mtext.style);
            mtext.attachment_point = match words.anchor {
                Anchor::Left => AttachmentPoint::BottomLeft,
                Anchor::Middle => AttachmentPoint::BottomCenter,
                Anchor::Right => AttachmentPoint::BottomRight,
            };
            return self
                .put(EntityType::MText(Box::new(mtext)), words.ink, owner)
                .map(|_| ());
        }
        self.word(words, owner)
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
        self.style.clone_into(&mut linear.base.style_name);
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
        self.style.clone_into(&mut made.base.style_name);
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
        self.style.clone_into(&mut base.style_name);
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
            Item::Shade { points, gray } if *gray >= 1.0 - 1e-6 => self.wipeout(points, owner),
            Item::Shade { .. } => Ok(()),
            Item::Sign(sign) => self.sign(sign, owner),
        }
    }
}

fn ordered(from: f64, sweep: f64) -> (f64, f64) {
    let whole = std::f64::consts::TAU;
    let low = if sweep < 0.0 { from + sweep } else { from }.rem_euclid(whole);
    (low, (low + sweep.abs()).rem_euclid(whole))
}

fn reach(sheet: &Sheet) -> Option<Box2> {
    let size = 1.0 / sheet.scale;
    let area = crate::sheet::extent(&sheet.items)?;
    let go = |p: P2| P2::new(p.x * size, p.y * size);
    Some(Box2 {
        low: go(area.low),
        high: go(area.high),
    })
}

fn build(sheet: &Sheet) -> Made<CadDocument> {
    let mut writer = Writer::new(start(sheet)?, sheet);
    writer.model(&sheet.items, &sheet.parts)?;
    order::apply_draw_order(&mut writer.doc);
    let owner = page(&mut writer.doc, sheet, reach(sheet))?;
    writer.frame(sheet, owner)?;
    origin::keep(&mut writer.doc, sheet.source.as_deref());
    Ok(writer.doc)
}

pub fn entities(items: &[Item], size: f64) -> Result<Vec<(Ink, EntityType)>, String> {
    let sheet = Sheet {
        width: 1.0,
        height: 1.0,
        items: items.to_vec(),
        ..Sheet::blank(1.0 / size)
    };
    let doc = build(&sheet)?;
    let mut out = Vec::new();
    for entity in doc.model_space_entities() {
        let ink = Ink::ALL.into_iter().chain(Ink::RARE);
        let ink = ink
            .into_iter()
            .find(|ink| sheet.look.pen(*ink).name == entity.common().layer);
        let mut entity = entity.clone();
        let common = entity.common_mut();
        common.handle = Handle::NULL;
        common.owner_handle = Handle::NULL;
        common.reactors.clear();
        common.xdictionary_handle = None;
        common.layer_handle = None;
        common.linetype_handle = None;
        if let EntityType::Hatch(fill) = &mut entity {
            fill.is_associative = false;
            for path in &mut fill.paths {
                path.boundary_handles.clear();
            }
        }
        out.push((ink.unwrap_or(Ink::Outline), entity));
    }
    Ok(out)
}

pub fn dxf(sheet: &Sheet) -> Result<Vec<u8>, String> {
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

pub fn dwg(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let mut doc = build(sheet)?;
    if let Some(source) = &sheet.source {
        doc.summary_info.keywords.clone_from(source);
    }
    let mut out = Cursor::new(Vec::new());
    DwgWriter::write_to_writer(&mut out, &doc).map_err(|err| err.to_string())?;
    Ok(out.into_inner())
}
