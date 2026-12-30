mod bow;
mod dedup;
mod dims;
mod group;
mod hatch;
mod label;
mod origin;
mod setup;
mod sign;
mod table;
mod tie;

use acadrust::entities::{
    Arc, Circle, Ellipse, Leader, LeaderCreationType, Line, LwPolyline, LwVertex, Solid, Text,
    TextHorizontalAlignment,
};
use acadrust::{CadDocument, DwgWriter, DxfVersion, DxfWriter, EntityType, Handle, Vector2, Vector3};

use crate::codec::dxf::dedup::{ROLE_AXIS, ROLE_MADE, ROLE_THIN};
use crate::codec::dxf::label::measured;
use crate::codec::dxf::setup::{DOTTED, STYLE, block, page, start};
use crate::codec::dxf::tie::{Grid, bind, react};
pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{
    ARROW, Anchor, Dim, Item, Lead, Look, Sheet, TEXT, Words, short_mark,
};
pub(crate) use crate::ink::radius::Radius;
pub(crate) use crate::layout::rules::steer::Steer;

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
        text.oblique_angle = self.look.lean;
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
