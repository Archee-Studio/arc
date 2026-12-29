use std::f64::consts::TAU;

use crate::lower::Value;

use crate::layout::marks::ask::{Reader, Told};
use crate::layout::marks::feature::Feature;
use crate::layout::marks::pick::{ARC, Pick, Shape};

const CLOSE: f64 = 0.05;

impl Reader<'_> {
    pub(crate) fn bow(&self, value: &Value) -> Told<Vec<Pick>> {
        let found = self.each(value)?;
        let Some((name, Feature::Ring { at, r })) = found.first() else {
            return Err("`arc` names one round edge; give it a name in the outline, such as { at = [100 mm, 60 mm], r = 30 mm, name = \"nose\" }".to_owned());
        };
        let rounds = self.seen.form.rounds.iter();
        let own = rounds
            .filter(|round| round.at.to(*at) < CLOSE && (round.r - r).abs() < CLOSE)
            .flat_map(|round| round.arcs.iter().copied())
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((from, sweep)) = own else {
            return Err(format!("no arc of `{name}` is seen in this view"));
        };
        if sweep > TAU - 1e-3 {
            return Err(format!("`{name}` is a whole circle; give its diameter"));
        }
        let shape = Shape::Angle {
            at: *at,
            arms: (at.polar(*r, from), at.polar(*r, from + sweep)),
            starts: (*r, *r),
            ray: true,
        };
        let mut pick = Pick::new(shape, r * sweep, self.hold.clone());
        pick.sign = ARC;
        Ok(vec![pick])
    }
}
