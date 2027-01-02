use crate::codec::dxf::doc::{DimBase, DimKind, EntityKind};
use crate::codec::dxf::{
    Angle, Dim, Ink, P2, Path2, Radius, STYLE, TEXT, Writer, bind, block, coded, measured, tidy,
};

impl Writer {
    pub(super) fn dim(&mut self, dim: &Dim) {
        let prev = std::mem::replace(&mut self.steer.layer, dim.layer.clone());
        self.dim_inner(dim);
        self.steer.layer = prev;
    }

    fn dim_inner(&mut self, dim: &Dim) {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name));
        for (a, b) in dim.lines() {
            let _h = self.path(&Path2::Line(a, b), Ink::Dim, owner);
        }
        for (tip, from) in dim.arrows() {
            self.arrow(tip, from, dim.head(), owner);
        }
        let words = dim.words();
        self.words(&words, owner);
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        let (from, to) = (self.flat(dim.a), self.flat(dim.b));
        let way = P2::new(dim.turn.cos(), dim.turn.sin());
        let real = tidy(P2::new(to.x - from.x, to.y - from.y).dot(way).abs());
        let user_text = if (real - dim.value).abs() < 0.02 {
            measured(&dim.label, dim.value)
        } else {
            coded(&dim.label)
        };
        let base = DimBase {
            block_name: name,
            def_pt: self.v3(dim.ends().1),
            text_mid: self.v3(words.at.along(up, TEXT / 2.0)),
            user_text,
            style_name: STYLE.to_owned(),
            actual: real,
        };
        let kind = DimKind::Linear {
            ext1: self.v3(dim.a),
            ext2: self.v3(dim.b),
            rotation_rad: dim.turn,
        };
        let handle = self.put(EntityKind::Dimension { base, kind }, Ink::Dim, None);
        bind(&mut self.doc, &self.grid, handle, (from, to));
    }

    pub(super) fn angle(&mut self, angle: &Angle) {
        let prev = std::mem::replace(&mut self.steer.layer, angle.layer.clone());
        self.angle_inner(angle);
        self.steer.layer = prev;
    }

    fn angle_inner(&mut self, angle: &Angle) {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name));
        for part in angle.parts() {
            let _ok = self.item(&part, owner);
        }
        let spot = |r: f64, turn: f64| {
            let r = if r < 0.01 { angle.r } else { r };
            self.v3(angle.center.polar(r, turn))
        };
        let end = angle.from + angle.sweep;
        let words = angle.words();
        let up = P2::new(-words.turn.sin(), words.turn.cos());
        let base = DimBase {
            block_name: name,
            def_pt: spot(angle.r, angle.from + angle.sweep / 2.0),
            text_mid: self.v3(words.at.along(up, TEXT / 2.0)),
            user_text: coded(&angle.label),
            style_name: STYLE.to_owned(),
            actual: tidy(angle.sweep),
        };
        let kind = DimKind::Angular3Pt {
            vertex: self.v3(angle.center),
            ext1: spot(angle.starts.0, angle.from),
            ext2: spot(angle.starts.1, end),
        };
        let _h = self.put(EntityKind::Dimension { base, kind }, Ink::Dim, None);
    }

    pub(super) fn radius(&mut self, radius: &Radius) {
        let prev = std::mem::replace(&mut self.steer.layer, radius.layer.clone());
        self.radius_inner(radius);
        self.steer.layer = prev;
    }

    fn radius_inner(&mut self, radius: &Radius) {
        self.blocks += 1;
        let name = format!("*D{}", self.blocks);
        let owner = Some(block(&mut self.doc, &name));
        for part in radius.parts() {
            let _ok = self.item(&part, owner);
        }
        let (center, tip) = (radius.center, radius.tip);
        let far = center.along(tip.way(center), center.to(tip));
        let spot = if radius.whole { far } else { center };
        let real = if radius.whole { 2.0 } else { 1.0 } * center.to(tip) * self.size;
        let user_text = if (real - radius.value).abs() < 0.02 {
            measured(&radius.label, radius.value)
        } else {
            coded(&radius.label)
        };
        let base = DimBase {
            block_name: name,
            def_pt: self.v3(spot),
            text_mid: self.v3(radius.text),
            user_text,
            style_name: STYLE.to_owned(),
            actual: tidy(real),
        };
        let kind = if radius.whole {
            DimKind::Diameter {
                chord_pt: self.v3(tip),
            }
        } else {
            DimKind::Radius {
                chord_pt: self.v3(tip),
            }
        };
        let _h = self.put(EntityKind::Dimension { base, kind }, Ink::Dim, None);
    }
}
