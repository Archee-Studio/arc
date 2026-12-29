use acadrust::EntityType;
use acadrust::entities::{
    Dimension, DimensionAngular3Pt, DimensionDiameter, DimensionLinear, DimensionRadius,
};

use crate::codec::dxf::{
    Angle, Dim, Ink, Made, P2, Path2, Radius, STYLE, TEXT, Writer, bind, block, coded, measured,
    tidy,
};

impl Writer {
    pub(super) fn dim(&mut self, dim: &Dim) -> Made<()> {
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

    pub(super) fn angle(&mut self, angle: &Angle) -> Made<()> {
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

    pub(super) fn radius(&mut self, radius: &Radius) -> Made<()> {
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
}
