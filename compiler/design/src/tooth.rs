use std::f64::consts::{PI, TAU};

use crate::value::{Quantity, Value, Wrong};

const FILLET: i32 = 6;
const FLANK: i32 = 9;
const MOST: f64 = 1000.0;
const DEPTH: f64 = 1.25;

fn polar(radius: f64, angle: f64) -> Value {
    let (sin, cos) = angle.sin_cos();
    Value::List(
        [radius * cos, radius * sin]
            .map(|size| Value::Number(Quantity::length(size)))
            .to_vec(),
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lean {
    pub(crate) shift: f64,
    pub(crate) helix: f64,
    pub(crate) cone: f64,
}

struct Rack {
    pitch: f64,
    base: f64,
    tip: f64,
    root: f64,
    press: f64,
    sunk: f64,
    corner: f64,
    space: f64,
}

impl Rack {
    fn new(module: f64, teeth: f64, lean: Lean) -> Self {
        let wide = module / lean.helix.cos();
        let slope = (20.0_f64).to_radians().tan();
        let press = (slope / lean.helix.cos()).atan();
        let pitch = wide * teeth / 2.0;
        let sunk = module * (DEPTH - lean.shift);
        let roll = press.tan() - press;
        Self {
            pitch,
            base: pitch * press.cos(),
            tip: module.mul_add(1.0 + lean.shift, pitch),
            root: pitch - sunk,
            press,
            sunk,
            corner: wide.mul_add(PI / 4.0, -(DEPTH * module * press.tan())),
            space: lean.shift.mul_add(-2.0 * slope, PI / 2.0) / teeth - roll,
        }
    }

    fn flank(&self, radius: f64) -> f64 {
        let angle = (self.base / radius).min(1.0).acos();
        self.space + angle.tan() - angle
    }

    fn fillet(&self, radius: f64) -> f64 {
        let aside = radius
            .mul_add(radius, -(self.root * self.root))
            .max(0.0)
            .sqrt();
        let turn = aside.atan2(self.root);
        let near = turn - (aside - self.corner) / self.pitch;
        near.max((aside + self.corner) / self.pitch - turn)
    }

    fn start(&self) -> f64 {
        let along = self.sunk / self.press.tan();
        let undercut = self.sunk / self.press.sin() > self.pitch * self.press.sin();
        if undercut {
            self.base.max(self.root)
        } else {
            self.root.hypot(along)
        }
    }

    fn gaps(&self) -> Vec<(f64, f64)> {
        let start = self.start().min(self.tip);
        let reach = start
            .mul_add(start, -(self.root * self.root))
            .max(0.0)
            .sqrt();
        let mut out = Vec::new();
        for step in 0..FILLET {
            let radius = self.root.hypot(reach * f64::from(step) / f64::from(FILLET));
            out.push((radius, self.fillet(radius)));
        }
        for step in 0..=FLANK {
            let part = f64::from(step) / f64::from(FLANK);
            let radius = (self.tip - start).mul_add(part.powf(1.5), start);
            out.push((radius, self.flank(radius).max(self.fillet(radius))));
        }
        out
    }
}

pub(crate) fn involute(module: &Quantity, teeth: f64, lean: Lean) -> Result<Value, Wrong> {
    let length = Quantity::length(1.0).dims;
    if module.dims != length || !module.base.is_finite() || module.base <= 0.0 {
        return Err(Wrong::new(
            "`involute` needs a module such as 2 mm",
            "write involute(module, teeth, shift)",
        ));
    }
    if !teeth.is_finite() || teeth.fract().abs() > 1e-9 || !(5.0..=MOST).contains(&teeth) {
        return Err(Wrong::new(
            "`involute` needs a whole number of teeth from 5 to 1000",
            "for more teeth draw the circles only",
        ));
    }
    if !lean.helix.is_finite()
        || !lean.cone.is_finite()
        || !lean.shift.is_finite()
        || lean.helix.abs() > PI / 3.0 + 1e-9
        || !(0.0..PI / 2.0).contains(&lean.cone)
    {
        return Err(Wrong::new(
            "`involute` takes a helix up to 60 deg and a cone from 0 deg to 90 deg",
            "check both angles",
        ));
    }
    if lean.helix.abs() > 0.0 && lean.cone > 0.0 {
        return Err(Wrong::new(
            "`involute` has no teeth that both lean and taper",
            "give a helix or a cone, and leave the other 0 deg",
        ));
    }
    let size = module.base;
    let flat = lean.cone.cos();
    let around = teeth / flat;
    let rack = Rack::new(size, around, lean);
    if !rack.root.is_finite() || rack.root <= 0.0 {
        return Err(Wrong::new(
            "this tooth shift pushes the root circle to zero or below",
            "use a smaller negative shift or more teeth",
        ));
    }
    let half = |space: f64| (PI / around - space) / flat;
    let gaps = rack.gaps();
    if rack.corner <= 0.0 || gaps.last().is_none_or(|(_, space)| half(*space) <= 0.0) {
        return Err(Wrong::new(
            "these teeth end in a point below the tip circle",
            "use a smaller shift",
        ));
    }
    let large = size * teeth / 2.0 / lean.cone.tan();
    let drop = |radius: f64| (radius - rack.pitch) * lean.cone.sin();
    if lean.cone > 0.0 && drop(rack.tip) > 0.9 * large {
        return Err(Wrong::new(
            "this cone is too flat for its module",
            "use more teeth on the other wheel",
        ));
    }
    let onto = |radius: f64| {
        if lean.cone > 0.0 {
            radius * flat * large / (large - drop(radius))
        } else {
            radius
        }
    };
    let flank: Vec<(f64, f64)> = gaps
        .iter()
        .map(|(radius, space)| (onto(*radius), half(*space)))
        .collect();
    let (tip, root) = (onto(rack.tip), onto(rack.root));
    let mut points = Vec::new();
    let mut tooth = 0.0;
    while tooth < teeth {
        let at = TAU * tooth / teeth;
        points.extend(flank.iter().map(|(radius, half)| polar(*radius, at - half)));
        points.push(polar(tip, at));
        let back = flank.iter().rev();
        points.extend(back.map(|(radius, half)| polar(*radius, at + half)));
        points.push(polar(root, at + PI / teeth));
        tooth += 1.0;
    }
    Ok(Value::List(points))
}
