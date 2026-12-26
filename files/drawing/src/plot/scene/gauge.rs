use acadrust::entities::{Dimension, DimensionBase};
use acadrust::tables::DimStyle;
use acadrust::types::{Handle, Vector3};
use acadrust::xdata::XDataValue;
use acadrust::{CadDocument, EntityType};
use arc_geom::sheet::{
    ALIGNED, ANGULAR, CORNER, DIAMETER, Form, Gauge, LINEAR, RADIUS, TOLERANCE, signed,
};
use arc_geom::sheet::{Item, Lettering, Mark};

use super::super::code::Face;
use super::Reader;
use super::mark::{decode, dimension_kind, layers};
use super::stack::stacked;

const DECIMAL: f64 = 2.0;
const WINDOWS: f64 = 6.0;

#[derive(Clone, Debug)]
pub struct Picture {
    pub kind: u8,
    pub block: String,
    pub gauge: Gauge,
    pub items: Vec<Item>,
}

#[must_use]
pub fn picture(doc: &CadDocument, handle: Handle) -> Option<Picture> {
    let entity = doc.get_entity(handle)?;
    let mut reader = Reader::new(doc, &layers(doc));
    let Mark::Dimension {
        kind,
        block,
        gauge: Some(gauge),
        ..
    } = reader.item(entity)?.mark
    else {
        return None;
    };
    let handles = pieces(doc, &block)?;
    let items = reader.items(&handles, None);
    Some(Picture {
        kind,
        block,
        gauge: *gauge,
        items,
    })
}

#[must_use]
pub fn frame_width(doc: &CadDocument, handle: Handle) -> Option<f64> {
    let mut reader = Reader::new(doc, &layers(doc));
    let Mark::Dimension {
        kind: TOLERANCE,
        block,
        gauge: Some(gauge),
        ..
    } = reader.item(doc.get_entity(handle)?)?.mark
    else {
        return None;
    };
    let [x, y, dx, dy, _] = *gauge.points.as_slice() else {
        return None;
    };
    let ends = reader
        .frames
        .get(&block)?
        .iter()
        .filter_map(|item| match item.mark {
            Mark::Line([ax, ay, bx, by]) => Some([[ax, ay], [bx, by]]),
            _ => None,
        });
    ends.flatten()
        .map(|[px, py]| (px - x).mul_add(dx, (py - y) * dy))
        .max_by(f64::total_cmp)
}

#[must_use]
pub fn worded(doc: &CadDocument, entity: &EntityType) -> Option<Lettering> {
    let mut reader = Reader::new(doc, &[]);
    match reader.item(entity)?.mark {
        Mark::Text(own) => Some(own),
        _ => None,
    }
}

pub(super) fn pieces(doc: &CadDocument, name: &str) -> Option<Vec<Handle>> {
    let record = doc
        .block_records
        .iter()
        .find(|block| block.name.eq_ignore_ascii_case(name))?;
    Some(record.entity_handles.clone())
}

struct Style<'a> {
    own: &'a DimensionBase,
    style: Option<&'a DimStyle>,
}

impl<'a> Style<'a> {
    fn of(doc: &'a CadDocument, own: &'a DimensionBase) -> Self {
        let named = |style: &&DimStyle| style.name.eq_ignore_ascii_case(&own.style_name);
        Self {
            own,
            style: doc.dim_styles.iter().find(named),
        }
    }

    fn held(&self, code: i16) -> Option<&'a XDataValue> {
        let values = &self.own.common.extended_data.get_record("ACAD")?.values;
        let start = values
            .iter()
            .position(|value| matches!(value, XDataValue::String(name) if name == "DSTYLE"))?;
        let mut rest = values.iter().skip(start.saturating_add(2));
        while let Some(XDataValue::Integer16(own)) = rest.next() {
            let held = rest.next()?;
            if *own == code {
                return Some(held);
            }
        }
        None
    }

    fn number(&self, code: i16, of: impl Fn(&DimStyle) -> f64, plain: f64) -> f64 {
        match self.held(code) {
            Some(XDataValue::Real(own)) => *own,
            Some(XDataValue::Integer16(own)) => f64::from(*own),
            Some(XDataValue::Integer32(own)) => f64::from(*own),
            _ => self.style.map_or(plain, of),
        }
    }

    fn row(&self) -> f64 {
        let scale = self.number(40, |own| own.dimscale, 1.0);
        let row = self.number(43, |own| own.dimdli, 0.0) * if scale > 0.0 { scale } else { 1.0 };
        if row.is_finite() { row.max(0.0) } else { 0.0 }
    }

    fn small(&self, code: i16, of: fn(&DimStyle) -> i16, plain: i16) -> u8 {
        let own = self.number(code, |style| f64::from(of(style)), f64::from(plain));
        (0..=u8::MAX)
            .rev()
            .find(|known| f64::from(*known) <= own)
            .unwrap_or(0)
    }

    fn on(&self, code: i16, of: fn(&DimStyle) -> bool) -> bool {
        self.number(code, |style| if of(style) { 1.0 } else { 0.0 }, 0.0) > 0.5
    }

    fn turning(&self) -> Option<Form> {
        if self.small(275, |own| own.dimaunit, 0) != 0 {
            return None;
        }
        let digits = self.number(179, |own| f64::from(own.dimadec), 0.0);
        let form = self.form();
        Some(Form {
            factor: 1.0,
            digits: if digits < 0.0 {
                form.digits
            } else {
                self.small(179, |own| own.dimadec, 0)
            },
            zeros: self.small(79, |own| own.dimazin, 0) * 4,
            step: 0.0,
            plain: true,
            ..form
        })
    }

    fn form(&self) -> Form {
        let post = match self.held(3) {
            Some(XDataValue::String(own)) => own.clone(),
            _ => self
                .style
                .map(|own| own.dimpost.clone())
                .unwrap_or_default(),
        };
        let unit = self.number(277, |own| f64::from(own.dimlunit), DECIMAL);
        let decimal = (unit - DECIMAL).abs() < 0.5 || (unit - WINDOWS).abs() < 0.5;
        Form {
            factor: self.number(144, |own| own.dimlfac, 1.0),
            digits: self.small(271, |own| own.dimdec, 2),
            zeros: self.small(78, |own| own.dimzin, 0),
            comma: self.small(278, |own| own.dimdsep, 46) == b',',
            step: self.number(45, |own| own.dimrnd, 0.0).max(0.0),
            plain: decimal
                && !post.contains("[]")
                && !self.on(71, |own| own.dimtol)
                && !self.on(72, |own| own.dimlim)
                && !self.on(170, |own| own.dimalt),
            post,
        }
    }
}

fn straight(at: &[Vector3]) -> Vec<f64> {
    at.iter().flat_map(|own| [own.x, own.y]).collect()
}

impl Reader<'_> {
    pub(super) fn dimension(&mut self, dim: &Dimension) -> Option<Mark> {
        let base = dim.base();
        if base.block_name.is_empty() {
            return None;
        }
        self.use_block(&base.block_name);
        let kind = dimension_kind(base.dimension_type);
        let measured = base.actual_measurement;
        let text = base
            .user_text
            .clone()
            .filter(|own| !own.is_empty())
            .unwrap_or_else(|| base.text.clone());
        Some(Mark::Dimension {
            block: base.block_name.clone(),
            measurement: (measured.is_finite() && !matches!(kind, 2 | 5)).then_some(measured),
            kind,
            text: (!text.is_empty() && text != "<>").then(|| decode(&text)),
            gauge: self.gauge(dim, kind, text).map(Box::new),
        })
    }

    fn gauge(&self, dim: &Dimension, kind: u8, text: String) -> Option<Gauge> {
        let base = dim.base();
        let normal = base.normal;
        if normal.x.abs() > 1e-9 || normal.y.abs() > 1e-9 || normal.z <= 0.0 {
            return None;
        }
        let (points, line, turn) = match dim {
            Dimension::Linear(own) if kind == LINEAR && own.ext_line_rotation.abs() < 1e-9 => (
                straight(&[own.first_point, own.second_point]),
                Some(own.definition_point),
                own.rotation.to_degrees(),
            ),
            Dimension::Aligned(own) if kind == ALIGNED && own.ext_line_rotation.abs() < 1e-9 => (
                straight(&[own.first_point, own.second_point]),
                Some(own.definition_point),
                0.0,
            ),
            Dimension::Angular3Pt(own) if kind == CORNER => (
                straight(&[own.first_point, own.second_point, own.angle_vertex]),
                Some(own.definition_point),
                0.0,
            ),
            Dimension::Angular2Ln(own) if kind == ANGULAR => (
                straight(&[
                    own.first_point,
                    own.second_point,
                    own.angle_vertex,
                    own.definition_point,
                ]),
                Some(own.dimension_arc),
                0.0,
            ),
            Dimension::Radius(own) if kind == RADIUS => (
                straight(&[own.angle_vertex, own.definition_point]),
                None,
                0.0,
            ),
            Dimension::Diameter(own) if kind == DIAMETER => (
                straight(&[own.definition_point, own.angle_vertex]),
                None,
                0.0,
            ),
            _ => return None,
        };
        let label = self.label(&base.block_name)?;
        let style = Style::of(self.doc, base);
        let mut form = if matches!(kind, ANGULAR | CORNER) {
            style.turning()?
        } else {
            style.form()
        };
        form.post = signed(kind, &form.post);
        let gauge = Gauge {
            points,
            line: line.map(|own| [own.x, own.y]),
            turn,
            text,
            label,
            form,
            tied: None,
            row: style.row(),
            moves: style.small(279, |own| own.dimtmove, 0),
        };
        let numbers = [turn, gauge.form.factor, gauge.form.step];
        let mut all = gauge
            .points
            .iter()
            .chain(gauge.line.iter().flatten())
            .chain(&numbers);
        all.all(|own| own.is_finite()).then_some(gauge)
    }

    fn label(&self, block: &str) -> Option<Option<String>> {
        let mut label = None;
        let mut count = 0_u8;
        for handle in pieces(self.doc, block)? {
            let entity = self.doc.get_entity(handle)?;
            if entity.common().invisible {
                return None;
            }
            let (text, style) = match entity {
                EntityType::MText(own) => (&own.value, &own.style),
                EntityType::Text(own) => (&own.value, &own.style),
                EntityType::Line(_)
                | EntityType::LwPolyline(_)
                | EntityType::Circle(_)
                | EntityType::Arc(_)
                | EntityType::Insert(_)
                | EntityType::Hatch(_)
                | EntityType::Solid(_)
                | EntityType::Point(_) => continue,
                _ => return None,
            };
            if text.trim().is_empty() {
                continue;
            }
            count = count.saturating_add(1);
            let (face, _, _) = self.styled(style);
            label = (face == Face::Plain || text.is_ascii()).then(|| text.clone());
        }
        Some(if count == 3 {
            stacked(self.doc, block).map(|own| own.words.value)
        } else {
            label.filter(|_| count == 1)
        })
    }
}
