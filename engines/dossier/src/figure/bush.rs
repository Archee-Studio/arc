use arc_design::{Node, Value};

use super::board::{Board, LEFT, Pen, RIGHT, Spot, ring, spot};
use super::number;
use super::tongue::Tongue;

const R: f64 = 27.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bush {
    pub(super) name: String,
    bore: f64,
    outside: f64,
    wide: f64,
    cone: bool,
}

impl Bush {
    fn one(node: &Node) -> Option<Self> {
        node.nodes.iter().find(|inner| inner.name == "rating")?;
        let Some(Value::Flag(cone)) = node.fact("taper") else {
            return None;
        };
        Some(Self {
            name: node.fact("name")?.text()?.to_owned(),
            bore: number(node, "d")?,
            outside: number(node, "outside")?,
            wide: number(node, "width")?,
            cone: *cone,
        })
    }

    pub(super) fn all(node: &Node) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for found in std::iter::once(node)
            .chain(&node.nodes)
            .filter_map(Self::one)
        {
            if !out.contains(&found) {
                out.push(found);
            }
        }
        out
    }

    pub(super) fn drawn(&self, tongue: Tongue) -> Board {
        let scale = R / (self.outside / 2.0);
        let at = spot(48.0, 31.0);
        let mut board = Board::new(100.0, 74.0);
        let half = self.wide * scale / 2.0;
        let (a, b) = (at.x - half, at.x + half);
        let (inner, outer) = (self.bore * scale / 2.0, R);
        let wall = outer - inner;
        for way in [1.0_f64, -1.0] {
            let y = |r: f64| way.mul_add(-r, at.y);
            let quad = |rows: [(f64, f64); 4]| -> Vec<Spot> {
                let mut out: Vec<Spot> = rows.iter().map(|(x, r)| spot(*x, y(*r))).collect();
                out.extend(out.first().copied());
                out
            };
            let (low, high) = (inner + 0.3 * wall, outer - 0.3 * wall);
            let lean = if self.cone { 0.14 * wall } else { 0.0 };
            let race = quad([(a, inner), (b, inner), (b, low - lean), (a, low + lean)]);
            let cup = quad([(a, outer), (b, outer), (b, high - lean), (a, high + lean)]);
            let middle = f64::midpoint(inner, outer);
            let body = if self.cone {
                let reach = 0.3 * self.wide * scale;
                let side = |x: f64| lean * (at.x - x) / half;
                let rows = [
                    (at.x - reach, low),
                    (at.x + reach, low),
                    (at.x + reach, high),
                    (at.x - reach, high),
                ];
                quad(rows.map(|(x, r)| (x, r + side(x))))
            } else {
                ring(spot(at.x, y(middle)), (0.31 * wall).min(0.8 * half))
            };
            for shape in [&race, &cup, &body] {
                board.trail(Pen::Bold, shape);
            }
            board.hatch(&[race], LEFT);
            board.hatch(&[cup], RIGHT);
        }
        for x in [a, b] {
            board.line(Pen::Bold, spot(x, at.y - inner), spot(x, at.y + inner));
        }
        board.line(Pen::Axis, spot(a - 5.0, at.y), spot(b + 5.0, at.y));
        let sized = |name: &str, value: f64| format!("{name} = {}", tongue.digits(value));
        board.upright(
            (at.y - inner, at.y + inner),
            (a, a - 9.0),
            sized("d", self.bore),
        );
        board.upright(
            (at.y - outer, at.y + outer),
            (b, b + 9.0),
            sized("D", self.outside),
        );
        board.across(
            (a, b),
            (at.y + outer, at.y + outer + 8.0),
            sized("B", self.wide),
        );
        board
    }
}
