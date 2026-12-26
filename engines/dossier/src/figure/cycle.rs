use arc_design::{Node, Value};

use super::board::{Board, Pen, Side, TEXT, spot};
use super::tongue::Tongue;
use super::{held, number};

const FROM: f64 = 24.0;
const LONG: f64 = 108.0;
const TALL: f64 = 34.0;
const FOOT: f64 = 46.0;
const TORQUE: i16 = 2;

pub(super) struct Cycle {
    steps: Vec<(f64, f64)>,
    unit: (&'static str, f64),
}

impl Cycle {
    pub(super) fn of(node: &Node) -> Option<Self> {
        let Some(Value::List(rows)) = node.fact("steps") else {
            return None;
        };
        number(node, "highest")?;
        let first = rows.first()?.field("load")?.number()?;
        let force = arc_design::Quantity::length(1.0).dims[0];
        let unit = if first.dims[0] == TORQUE * force {
            ("load, N\u{b7}m", 1e6)
        } else if first.dims[0] == force {
            ("load, N", 1e3)
        } else {
            return None;
        };
        let steps: Vec<(f64, f64)> = rows
            .iter()
            .map(|row| (held(row, "time"), held(row, "load")))
            .collect();
        (steps.len() > 1).then_some(Self { steps, unit })
    }

    pub(super) fn drawn(&self, tongue: Tongue) -> Board {
        let whole: f64 = self.steps.iter().map(|(time, _)| time).sum();
        let most = self
            .steps
            .iter()
            .map(|(_, load)| load.abs())
            .fold(0.0, f64::max);
        let mut board = Board::new(165.0, FOOT + 14.0);
        let (origin, end) = (spot(FROM, FOOT), spot(FROM + LONG + 9.0, FOOT));
        board.arrow(origin, spot(FROM, 4.0));
        board.arrow(origin, end);
        let (name, unit) = self.unit;
        board.word(
            tongue.say(name),
            TEXT,
            vec![(spot(FROM + 2.5, 6.0), Side::Left)],
        );
        board.word(
            tongue.say("time, s"),
            TEXT,
            vec![(spot(end.x + 1.5, FOOT + 1.0), Side::Left)],
        );
        let mut x = FROM;
        let mut last = FOOT;
        for (time, load) in &self.steps {
            let next = LONG.mul_add(time / whole, x);
            let y = TALL.mul_add(-load.abs() / most, FOOT);
            board.trail(Pen::Bold, &[spot(x, last), spot(x, y), spot(next, y)]);
            let text = tongue.digits(load.abs() / unit);
            let middle = f64::midpoint(x, next);
            let places = vec![
                (spot(middle, y - 1.2), Side::Middle),
                (spot(next - 1.0, y - 1.2), Side::Right),
                (spot(middle + 1.0, y - 1.2), Side::Up),
            ];
            board.word(text, TEXT, places);
            board.across((x, next), (FOOT, FOOT + 8.0), tongue.digits(*time));
            (x, last) = (next, y);
        }
        board.line(Pen::Bold, spot(x, last), spot(x, FOOT));
        board
    }
}
