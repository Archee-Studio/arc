use acadrust::EntityType;
use acadrust::entities::{Dimension, DimensionArc};

pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{Ink, P2};
use crate::write::outfile::{Made, STYLE, Writer, block, measured};

impl Writer {
    pub(crate) fn bow(&mut self, angle: &Angle, long: f64) -> Made<()> {
        let prev = std::mem::replace(&mut self.steer.layer, angle.layer.clone());
        let res = self.bow_inner(angle, long);
        self.steer.layer = prev;
        res
    }

    fn bow_inner(&mut self, angle: &Angle, long: f64) -> Made<()> {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name)?);
        for part in angle.parts() {
            self.item(&part, owner)?;
        }
        let end = angle.from + angle.sweep;
        let spot = |r: f64, turn: f64| self.v3(angle.center.polar(r, turn));
        let mut made = DimensionArc {
            center_point: self.v3(angle.center),
            first_extension_point: spot(angle.starts.0, angle.from),
            second_extension_point: spot(angle.starts.1, end),
            definition_point: spot(angle.r, angle.from + angle.sweep / 2.0),
            arc_start_parameter: angle.from,
            arc_end_parameter: end,
            ..DimensionArc::default()
        };
        let words = angle.words();
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        let real = angle.starts.0 * angle.sweep * self.size;
        made.base.definition_point = made.definition_point;
        made.base.text_middle_point = self.v3(words.at.along(up, words.height / 2.0));
        made.base.text_user_positioned = true;
        made.base.text = if (real - long).abs() < 0.02 {
            measured(&angle.label, long)
        } else {
            crate::write::outfile::coded(&angle.label)
        };
        made.base.user_text = Some(made.base.text.clone());
        STYLE.clone_into(&mut made.base.style_name);
        made.base.block_name = name;
        made.base.actual_measurement = crate::write::outfile::tidy(real);
        let made = EntityType::Dimension(Box::new(Dimension::Arc(made)));
        self.put(made, Ink::Dim, None).map(|_| ())
    }
}
