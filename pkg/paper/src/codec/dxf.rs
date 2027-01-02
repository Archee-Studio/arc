mod bow;
mod dedup;
mod dims;
mod doc;
mod doc_init;
mod emit;
mod emit_ent;
mod emit_obj;
mod group;
mod hatch;
mod label;
mod origin;
mod setup;
mod sign;
mod table;
mod tie;

use crate::codec::dxf::dedup::{ROLE_AXIS, ROLE_MADE, ROLE_THIN};
use crate::codec::dxf::doc::{Common, Doc, EntityKind, Handle, LwVertex, TextAlign, Vec2, Vec3};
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
    doc: Doc,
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
    fn v2(&self, p: P2) -> Vec2 {
        Vec2::new(tidy(p.x * self.size), tidy(p.y * self.size))
    }

    fn v3(&self, p: P2) -> Vec3 {
        Vec3::new(tidy(p.x * self.size), tidy(p.y * self.size), 0.0)
    }

    fn flat(&self, p: P2) -> P2 {
        let p = self.v2(p);
        P2::new(p.x, p.y)
    }

    fn put_common(
        &mut self,
        mut common: Common,
        kind: EntityKind,
        ink: Ink,
        owner: Option<Handle>,
    ) -> Handle {
        common.layer = self.steer.layer_for(&self.look, ink).to_owned();
        if let Some(owner) = owner {
            common.owner = owner;
        }
        self.doc.add_entity(common, kind)
    }

    fn put(&mut self, kind: EntityKind, ink: Ink, owner: Option<Handle>) -> Handle {
        self.put_common(Common::default(), kind, ink, owner)
    }

    fn path(&mut self, path: &Path2, ink: Ink, owner: Option<Handle>) -> Handle {
        let kind = match path {
            Path2::Line(a, b) => EntityKind::Line {
                start: self.v3(*a),
                end: self.v3(*b),
            },
            Path2::Arc { center, radius, .. } if path.closed() => EntityKind::Circle {
                center: self.v3(*center),
                radius: tidy(*radius * self.size),
            },
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => {
                let (start_rad, end_rad) = ordered(*from, *sweep);
                EntityKind::Arc {
                    center: self.v3(*center),
                    radius: tidy(*radius * self.size),
                    start_rad,
                    end_rad,
                }
            }
            Path2::Ellipse {
                center,
                major,
                ratio,
                from,
                sweep,
            } => {
                let (start_param, end_param) = if path.closed() {
                    (0.0, std::f64::consts::TAU)
                } else {
                    ordered(*from, *sweep)
                };
                EntityKind::Ellipse {
                    center: self.v3(*center),
                    major: self.v3(*major),
                    ratio: *ratio,
                    start_param,
                    end_param,
                }
            }
            Path2::Bend(points) => {
                let closed = path.closed();
                let kept = points.len() - usize::from(closed);
                EntityKind::LwPolyline {
                    vertices: points
                        .iter()
                        .take(kept)
                        .map(|(p, bulge)| LwVertex {
                            p: self.v2(*p),
                            bulge: *bulge,
                        })
                        .collect(),
                    closed,
                    constant_width: 0.0,
                }
            }
            Path2::Poly(points) => EntityKind::LwPolyline {
                vertices: points
                    .iter()
                    .map(|p| LwVertex {
                        p: self.v2(*p),
                        bulge: 0.0,
                    })
                    .collect(),
                closed: false,
                constant_width: 0.0,
            },
        };
        let mut common = Common::default();
        if ink == Ink::Center
            && matches!(path, Path2::Line(..))
            && let Some(scale) = short_mark(path.length(), &self.look.pen(ink).dash)
        {
            common.linetype_scale = scale * FITS;
        }
        self.put_common(common, kind, ink, owner)
    }

    fn words(&mut self, words: &Words, owner: Option<Handle>) {
        for one in words.split() {
            self.word(&one, owner);
        }
    }

    fn word(&mut self, words: &Words, owner: Option<Handle>) {
        let halign = match words.anchor {
            Anchor::Left => TextAlign::Left,
            Anchor::Middle => TextAlign::Center,
            Anchor::Right => TextAlign::Right,
        };
        let insert = self.v3(words.at);
        let align = (words.anchor != Anchor::Left).then_some(insert);
        let kind = EntityKind::Text {
            value: coded(&words.text),
            insert,
            align,
            halign,
            height: words.height * self.size,
            rotation_rad: words.turn,
            oblique_rad: self.look.lean,
            style: STYLE.to_owned(),
        };
        let _h = self.put(kind, words.ink, owner);
    }

    fn arrow(&mut self, tip: P2, from: P2, size: f64, owner: Option<Handle>) {
        let way = tip.way(from);
        let base = tip.along(way, size);
        let side = way.left();
        let kind = EntityKind::Solid {
            a: self.v3(tip),
            b: self.v3(base.along(side, size / 6.0)),
            c: self.v3(base.along(side, -size / 6.0)),
        };
        let _h = self.put(kind, Ink::Dim, owner);
    }

    fn fill(&mut self, points: &[P2], owner: Option<Handle>) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let a = self.v3(*first);
        for pair in rest.windows(2) {
            let [b, c] = *pair else { continue };
            let kind = EntityKind::Solid {
                a,
                b: self.v3(b),
                c: self.v3(c),
            };
            let _h = self.put(kind, Ink::Dim, owner);
        }
    }

    fn lead(&mut self, lead: &Lead, owner: Option<Handle>, to: Option<(Handle, i16)>) {
        let (annotation, creation_type) = to.unwrap_or((Handle::NULL, 3));
        let kind = EntityKind::Leader {
            vertices: lead.points.iter().map(|p| self.v3(*p)).collect(),
            dimstyle: (if lead.dot { DOTTED } else { STYLE }).to_owned(),
            text_height: TEXT * self.size,
            arrow_enabled: lead.arrow > 0.0,
            creation_type,
            annotation,
        };
        let made = self.put(kind, Ink::Dim, owner);
        if let Some((handle, _)) = to {
            react(&mut self.doc, handle, made);
        }
    }

    fn stroke(&mut self, stroke: &Stroke, owner: Option<Handle>, role: u8) {
        let handle = self.path(&stroke.path, stroke.ink, owner);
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
            Item::Shade { .. } => {}
            Item::Sign(sign) => self.sign(sign, owner)?,
        }
        Ok(())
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

fn build(sheet: &Sheet) -> Made<Doc> {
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
                Item::Stroke(stroke) => writer.stroke(stroke, None, *role),
                _ => writer.item(item, None)?,
            }
        }
    }
    for item in sheet.items.iter().filter(|item| last(item)) {
        writer.item(item, None)?;
    }
    group::groups(&mut writer.doc, &sheet.parts, &writer.held);
    let owner = page(&mut writer.doc, sheet, reach(sheet));
    writer.size = 1.0;
    for item in &sheet.frame {
        writer.item(item, Some(owner))?;
    }
    origin::keep(&mut writer.doc, sheet.source.as_deref());
    Ok(writer.doc)
}

pub(crate) fn dxf(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let doc = build(sheet)?;
    let body = emit::emit_dxf(&doc);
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
