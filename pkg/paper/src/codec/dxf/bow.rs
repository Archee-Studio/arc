use crate::codec::dxf::doc::{DimBase, DimKind, EntityKind};
use crate::codec::dxf::{STYLE, Writer, block, coded, measured, tidy};
pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{Ink, P2};

impl Writer {
    pub(crate) fn bow(&mut self, angle: &Angle, long: f64) {
        let prev = std::mem::replace(&mut self.steer.layer, angle.layer.clone());
        self.bow_inner(angle, long);
        self.steer.layer = prev;
    }

    fn bow_inner(&mut self, angle: &Angle, long: f64) {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name));
        for part in angle.parts() {
            let _ok = self.item(&part, owner);
        }
        let end = angle.from + angle.sweep;
        let spot = |r: f64, turn: f64| self.v3(angle.center.polar(r, turn));
        let words = angle.words();
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        let real = angle.starts.0 * angle.sweep * self.size;
        let user_text = if (real - long).abs() < 0.02 {
            measured(&angle.label, long)
        } else {
            coded(&angle.label)
        };
        let base = DimBase {
            block_name: name,
            def_pt: spot(angle.r, angle.from + angle.sweep / 2.0),
            text_mid: self.v3(words.at.along(up, words.height / 2.0)),
            user_text,
            style_name: STYLE.to_owned(),
            actual: tidy(real),
        };
        let kind = DimKind::Arc {
            center: self.v3(angle.center),
            ext1: spot(angle.starts.0, angle.from),
            ext2: spot(angle.starts.1, end),
            start_param: angle.from,
            end_param: end,
        };
        let _h = self.put(EntityKind::Dimension { base, kind }, Ink::Dim, None);
    }
}
