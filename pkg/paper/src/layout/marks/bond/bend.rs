pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::bond::{Model, Row, seek, station, sum};
use crate::layout::marks::form::Form;

impl Model {
    pub(crate) fn centres(&mut self, form: &Form) {
        for round in &form.rounds {
            let (xs, ys) = if round.bend {
                (&mut self.turns.0, &mut self.turns.1)
            } else {
                (&mut self.xs, &mut self.ys)
            };
            station(xs, round.at.x);
            station(ys, round.at.y);
        }
    }

    pub(crate) const fn turned(&self) -> usize {
        self.turns.0.len() + self.turns.1.len()
    }

    pub(crate) fn centre(&self, form: &Form, index: usize, way: P2) -> Row {
        let Some(round) = form.rounds.get(index) else {
            return self.zero();
        };
        if !round.bend {
            return self.along(round.at, way);
        }
        let (xs, ys) = &self.turns;
        let first = self.width() - self.turned();
        let row = |found: Option<usize>, from: usize| {
            found.map_or_else(|| self.zero(), |at| self.unit(from + at))
        };
        sum(&[
            (way.x, &row(seek(xs, round.at.x), first)),
            (way.y, &row(seek(ys, round.at.y), first + xs.len())),
        ])
    }
}
