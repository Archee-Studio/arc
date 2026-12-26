use acadrust::CadDocument;
use acadrust::entities::multileader::TextAttachmentPointType as Place;
use acadrust::entities::{
    AttachmentPoint, EntityType, Leader, LeaderPathType, MText, MultiLeader, MultiLeaderPathType,
};
use acadrust::tables::{BlockRecord, DimStyle};
use acadrust::types::{Handle, Transform, Vector3};
use acadrust::xdata::XDataValue;
use arc_cad::{Mark, P2};

use super::way::{Ends, TINY, Way, lying, smooth, straight};
use super::{Look, Painter};

const BARE: &str = "_NONE";

struct Head {
    size: f64,
    block: Handle,
}

fn spot(go: &Transform, p: Vector3) -> P2 {
    let p = go.apply(p);
    P2::new(p.x, p.y)
}

impl Painter<'_> {
    fn dim_style(&self, name: &str) -> Option<&DimStyle> {
        let doc = self.doc;
        doc.dim_styles
            .iter()
            .find(|style| style.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn written(&self, name: &str, own: f64) -> f64 {
        self.dim_style(name).map_or(own, |style| {
            let scale = if style.dimscale > 0.0 {
                style.dimscale
            } else {
                1.0
            };
            style.dimtxt * scale
        })
    }

    fn head(&self, own: &Leader) -> Head {
        let style = self.dim_style(&own.dimension_style);
        let (mut size, mut scale, mut block) = style.map_or((2.5, 1.0, Handle::NULL), |style| {
            (style.dimasz, style.dimscale, style.dimldrblk)
        });
        let values = own
            .common
            .extended_data
            .get_record("ACAD")
            .map_or(&[][..], |record| record.values.as_slice());
        for pair in values.windows(2) {
            match *pair {
                [XDataValue::Integer16(40), XDataValue::Real(value)] => scale = value,
                [XDataValue::Integer16(41), XDataValue::Real(value)] => size = value,
                [XDataValue::Integer16(341), XDataValue::Handle(value)] => block = value,
                _ => {}
            }
        }
        if scale <= 0.0 {
            scale = 1.0;
        }
        Head {
            size: size * scale,
            block,
        }
    }

    fn tip(&mut self, (tip, from): (Vector3, Vector3), head: &Head, look: &Look, go: &Transform) {
        let way = tip - from;
        if way.length() < TINY || head.size < TINY {
            return;
        }
        let doc = self.doc;
        let block = doc
            .block_records
            .iter()
            .find(|block| block.handle == head.block);
        if block.is_some_and(|block| block.name.eq_ignore_ascii_case(BARE)) {
            return;
        }
        let block = block.filter(|block| !block.entity_handles.is_empty());
        let turn = way.y.atan2(way.x);
        if let Some(block) = block {
            let place = Transform::from_scale(head.size)
                .then(&Transform::from_rotation(Vector3::new(0.0, 0.0, 1.0), turn))
                .then(&Transform::from_translation(tip))
                .then(go);
            self.inside(&block.entity_handles, look, &place);
            return;
        }
        let way = Way::plane(go, Vector3::new(0.0, 0.0, 1.0), tip.z).turned(tip.x, tip.y, turn);
        let (long, half) = (-head.size, head.size / 6.0);
        let points = [way.at(0.0, 0.0), way.at(long, half), way.at(long, -half)];
        self.push(Mark::Area(straight(&points, Ends::Shut)));
    }

    pub(super) fn leader(&mut self, own: &Leader, look: &Look, go: &Transform) {
        let points: Vec<P2> = own.vertices.iter().map(|p| spot(go, *p)).collect();
        let steps = if own.path_type == LeaderPathType::Spline {
            smooth(&points)
        } else {
            straight(&points, Ends::Open)
        };
        self.stroke(steps, look);
        if own.arrow_enabled
            && let [tip, from, ..] = *own.vertices.as_slice()
        {
            let head = self.head(own);
            self.tip((tip, from), &head, look, go);
        }
    }

    pub(super) fn callout_lines(&mut self, own: &MultiLeader, look: &Look, go: &Transform) {
        let context = &own.context;
        let size = if context.arrowhead_size > 0.0 {
            context.arrowhead_size
        } else {
            own.arrowhead_size * context.scale_factor.max(TINY)
        };
        let head = Head {
            size,
            block: own.arrowhead_handle.unwrap_or(Handle::NULL),
        };
        let shown = own.path_type != MultiLeaderPathType::Invisible;
        for root in context.leader_roots.iter().filter(|_| shown) {
            let foot = root.connection_point;
            let landing = if own.enable_dogleg && own.enable_landing {
                root.direction * root.landing_distance
            } else {
                Vector3::new(0.0, 0.0, 0.0)
            };
            for line in &root.lines {
                let mut all = line.points.clone();
                all.push(foot);
                let points: Vec<P2> = all.iter().map(|p| spot(go, *p)).collect();
                let steps = if own.path_type == MultiLeaderPathType::Spline {
                    smooth(&points)
                } else {
                    straight(&points, Ends::Open)
                };
                self.stroke(steps, look);
                if let [tip, from, ..] = *all.as_slice() {
                    self.tip((tip, from), &head, look, go);
                }
            }
            if landing.length() > TINY {
                let ends = [spot(go, foot), spot(go, foot + landing)];
                self.stroke(straight(&ends, Ends::Open), look);
            }
        }
        self.callout_box(own, look, go);
    }

    fn callout_box(&mut self, own: &MultiLeader, look: &Look, go: &Transform) {
        if own.text_frame && own.context.has_text_contents {
            let kept = self.marks.len();
            let lines = self.block(&words(self.doc, own), go);
            self.marks.truncate(kept);
            let gap = own.context.landing_gap.max(0.0);
            self.stroke(straight(&lines.around(gap), Ends::Shut), look);
        }
    }

    pub(super) fn callout(&mut self, own: &MultiLeader, look: &Look, go: &Transform) {
        self.callout_lines(own, look, go);
        if own.context.has_text_contents {
            self.block(&words(self.doc, own), go);
        }
        if own.context.has_block_contents {
            let Some(block) = content(self.doc, own) else {
                self.miss("MULTILEADER block", 1);
                return;
            };
            self.inside(
                &block.entity_handles,
                look,
                &seat(self.doc, block, own).then(go),
            );
            self.callout_tags(own, go);
        }
    }

    pub(super) fn callout_tags(&mut self, own: &MultiLeader, go: &Transform) {
        let doc = self.doc;
        let Some(block) = content(doc, own) else {
            return;
        };
        let place = seat(doc, block, own).then(go);
        for handle in &block.entity_handles {
            let Some(EntityType::AttributeDefinition(tag)) = doc.get_entity(*handle) else {
                continue;
            };
            let own = own
                .block_attributes
                .iter()
                .find(|one| one.attribute_definition_handle == Some(*handle));
            if let Some(own) = own.filter(|_| !tag.flags.invisible) {
                let mut line = super::text::Line::tag(tag);
                line.value = &own.text;
                self.line(&line, &place);
            }
        }
    }
}

pub(super) fn content<'d>(doc: &'d CadDocument, own: &MultiLeader) -> Option<&'d BlockRecord> {
    let wanted = own
        .context
        .block_content_handle
        .or(own.block_content_handle)?;
    doc.block_records
        .iter()
        .find(|block| block.handle == wanted)
}

fn seat(doc: &CadDocument, block: &BlockRecord, own: &MultiLeader) -> Transform {
    let context = &own.context;
    let base = match doc.get_entity(block.block_entity_handle) {
        Some(EntityType::Block(head)) => head.base_point,
        _ => block.base_point,
    };
    let place = Transform::from_translation(base * -1.0)
        .then(&Transform::from_scaling(context.block_content_scale))
        .then(&Transform::from_rotation(
            Vector3::new(0.0, 0.0, 1.0),
            context.block_rotation,
        ))
        .then(&Transform::from_translation(context.block_content_location));
    lying(&place, context.block_content_normal)
}

pub(super) fn words(doc: &CadDocument, own: &MultiLeader) -> MText {
    let context = &own.context;
    let style = context.text_style_handle.or(own.text_style_handle);
    let style = doc
        .text_styles
        .iter()
        .find(|found| Some(found.handle) == style);
    MText {
        value: context.text_string.clone(),
        insertion_point: context.text_location,
        height: context.text_height,
        rectangle_width: context.text_width,
        rotation: context.text_rotation,
        line_spacing_factor: context.line_spacing_factor,
        style: style.map_or_else(String::new, |style| style.name.clone()),
        attachment_point: match context.text_attachment_point {
            Place::TopLeft => AttachmentPoint::TopLeft,
            Place::TopCenter => AttachmentPoint::TopCenter,
            Place::TopRight => AttachmentPoint::TopRight,
            Place::MiddleLeft => AttachmentPoint::MiddleLeft,
            Place::MiddleCenter => AttachmentPoint::MiddleCenter,
            Place::MiddleRight => AttachmentPoint::MiddleRight,
            Place::BottomLeft => AttachmentPoint::BottomLeft,
            Place::BottomCenter => AttachmentPoint::BottomCenter,
            Place::BottomRight => AttachmentPoint::BottomRight,
        },
        normal: context.text_normal,
        ..MText::new()
    }
}
