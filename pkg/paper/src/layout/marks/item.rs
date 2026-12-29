use std::f64::consts::PI;

pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{P2, Path2};
pub(crate) use crate::ink::paper::{Dim, Item, Spot};
pub(crate) use crate::ink::radius::Radius;
use crate::layout::marks::ask::Look;
use crate::layout::marks::place::Frame;

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Length {
        ends: (P2, P2),
        starts: (P2, P2),
        way: P2,
        line: P2,
    },
    Round {
        at: P2,
        tip: P2,
        whole: bool,
        path: Vec<P2>,
        look: Look,
    },
    Angle {
        at: P2,
        from: f64,
        sweep: f64,
        r: f64,
        starts: (P2, P2),
        long: Option<f64>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Given {
    pub(crate) shape: Shape,
    pub(crate) label: String,
    pub(crate) value: f64,
    pub(crate) text: Option<P2>,
    pub(crate) turn: Option<f64>,
    pub(crate) out: Option<bool>,
    pub(crate) ends: Option<(P2, P2)>,
    pub(crate) past: f64,
    pub(crate) height: f64,
    pub(crate) arrow: f64,
    pub(crate) layer: Option<String>,
}

impl Given {
    pub(crate) fn item(&self, frame: &Frame) -> Item {
        let go = |p: P2| frame.path(&Path2::Line(p, p)).at(0.0);
        let spot = |starts: (P2, P2)| {
            Some(Box::new(Spot {
                starts: (go(starts.0), go(starts.1)),
                ends: self.ends.map(|(a, b)| (go(a), go(b))),
                text: self.text.map(go),
                turn: self.turn,
                out: self.out,
                past: self.past,
                height: self.height,
                arrow: self.arrow,
            }))
        };
        match &self.shape {
            Shape::Length {
                ends,
                starts,
                way,
                line,
            } => Item::Dim(Dim {
                a: go(ends.0),
                b: go(ends.1),
                line: go(*line),
                turn: way.y.atan2(way.x) + frame.turn,
                label: self.label.clone(),
                value: self.value,
                bare: false,
                slide: 0.0,
                spot: spot(*starts),
                layer: self.layer.clone(),
            }),
            Shape::Angle {
                at,
                from,
                sweep,
                r,
                starts,
                long,
            } => Item::Angle(Angle {
                center: go(*at),
                from: from + frame.turn,
                sweep: *sweep,
                r: r * frame.scale,
                starts: (at.to(starts.0) * frame.scale, at.to(starts.1) * frame.scale),
                label: self.label.clone(),
                long: *long,
                spot: spot(*starts),
                layer: self.layer.clone(),
            }),
            Shape::Round {
                at,
                tip,
                whole,
                path,
                look,
            } => self.round(&go, (*at, *tip), path, (*whole, *look)),
        }
    }

    fn round(
        &self,
        go: &dyn Fn(P2) -> P2,
        (at, tip): (P2, P2),
        path: &[P2],
        (whole, look): (bool, Look),
    ) -> Item {
        let far = at.along(tip.way(at), at.to(tip));
        let (at, tip, far) = (go(at), go(tip), go(far));
        let points: Vec<P2> = path.iter().map(|p| go(*p)).collect();
        let next = points.first().copied().unwrap_or(at);
        let out = self.out.unwrap_or(match look {
            Look::Leader | Look::Jogged => tip.to(at) < next.to(at),
            Look::Centre => tip.to(at) < 2.0 * self.arrow,
            Look::Across => tip.to(far) < 3.0 * self.arrow,
        });
        let away = at.way(tip);
        let body = if out { 1.0 } else { -1.0 };
        let mut heads = vec![(tip, tip.along(away, body))];
        let mut line = match look {
            Look::Leader | Look::Jogged => vec![tip],
            Look::Centre => vec![at, tip],
            Look::Across => {
                heads.push((far, far.along(away, -body)));
                let tail = if out { 2.0 * self.arrow } else { 0.0 };
                vec![far.along(away, -tail), tip]
            }
        };
        line.extend(&points);
        let shelf = match line.as_slice() {
            [.., a, b] => (*a, *b),
            _ => (at, tip),
        };
        let mut turn = (shelf.1.y - shelf.0.y).atan2(shelf.1.x - shelf.0.x);
        if turn.cos() < -1e-6 {
            turn += PI;
        }
        let turn = self.turn.unwrap_or(turn);
        let up = P2::new(turn.cos(), turn.sin()).left();
        let usual = shelf.0.mix(shelf.1, 0.5).along(up, self.height / 2.0 + 1.0);
        Item::Radius(Box::new(Radius {
            center: at,
            tip,
            whole,
            path: line,
            heads,
            text: self.text.map_or(usual, go),
            turn,
            label: self.label.clone(),
            value: self.value,
            height: self.height,
            arrow: self.arrow,
            layer: self.layer.clone(),
        }))
    }
}
