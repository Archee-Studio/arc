pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::bond::{Basis, Model};
use crate::layout::marks::form::Form;
use crate::layout::marks::pick::{Pick, Shape};

#[derive(Debug)]
pub(crate) enum Fact {
    Circle {
        at: P2,
        r: f64,
        hole: bool,
        sized: bool,
    },
    Slope {
        at: P2,
        angle: f64,
        sized: bool,
    },
    Size {
        angular: bool,
        sign: &'static str,
        value: f64,
        twice: bool,
    },
    Input {
        name: String,
        sized: bool,
    },
    Shape {
        loose: Vec<(P2, Option<f64>)>,
    },
}

pub(crate) fn facts(
    form: &Form,
    model: &Model,
    basis: &Basis,
    picks: &[Pick],
    twice: &[usize],
) -> Vec<Fact> {
    let mut out = Vec::new();
    let mut loose = Vec::new();
    for (index, round) in form.rounds.iter().enumerate() {
        let told =
            |pick: &Pick| matches!(pick.shape, Shape::Ring { .. }) && pick.rounds.contains(&index);
        let sized = basis.left(&model.radius(index)).is_none();
        if round.full() {
            out.push(Fact::Circle {
                at: round.at,
                r: round.r,
                hole: round.hollow,
                sized: sized || picks.iter().any(told),
            });
        }
        let free = [P2::new(1.0, 0.0), P2::new(0.0, 1.0)]
            .iter()
            .any(|way| basis.left(&model.centre(form, index, *way)).is_some());
        if free || !sized {
            loose.push((round.at, Some(round.r)));
        }
    }
    for (index, edge) in form.edges.iter().enumerate() {
        let held = basis.left(&model.tilt(index)).is_none();
        if edge.slanted() && !edge.soft {
            let way = edge.normal.left();
            let turn = way.y.atan2(way.x).to_degrees().rem_euclid(180.0);
            out.push(Fact::Slope {
                at: edge.middle(),
                angle: turn.min(180.0 - turn),
                sized: held,
            });
        }
        if !held || basis.left(&model.slide(form, index)).is_some() {
            loose.push((edge.middle(), None));
        }
    }
    out.extend(picks.iter().enumerate().map(|(index, pick)| Fact::Size {
        angular: matches!(pick.shape, Shape::Angle { .. }),
        sign: pick.sign,
        value: pick.value,
        twice: twice.contains(&index),
    }));
    out.push(Fact::Shape { loose });
    out
}
