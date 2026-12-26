use arc_design::{Node, Value};

use super::board::{Board, Pen, Side, Spot, TEXT, boxed, spot};
use super::tongue::Tongue;
use super::{held, number};

const TURN: f64 = std::f64::consts::TAU / 60.0;
const METRE: f64 = 1e6;
const WATT: f64 = 1e9;
const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

struct Motor {
    name: String,
    power: f64,
    speed: f64,
}

pub(super) struct Drive {
    motor: Option<Motor>,
    axes: Vec<(f64, f64)>,
}

impl Motor {
    fn of(node: &Node) -> Option<Self> {
        let power = number(node, "rated")?;
        let speed = number(node, "speed").filter(|speed| *speed > 0.0)?;
        let name = node.fact("frame")?.text()?.to_owned();
        Some(Self { name, power, speed })
    }
}

impl Drive {
    pub(super) fn of(root: &Node) -> Option<Self> {
        let hinted = match root.hint("cad", "shafts") {
            Some(Value::List(rows)) => rows
                .iter()
                .map(|row| (held(row, "speed"), held(row, "torque")))
                .collect(),
            _ => Vec::new(),
        };
        let mut axes: Vec<(f64, f64)> = if hinted.is_empty() {
            let solid = |node: &&Node| node.walk().any(|inner| inner.solid);
            let own = root.nodes.iter().filter(solid);
            own.filter_map(|node| Some((number(node, "speed")?, number(node, "torque")?)))
                .collect()
        } else {
            hinted
        };
        axes.retain(|(speed, torque)| *speed > 0.0 && *torque > 0.0);
        axes.sort_by(|a, b| b.0.total_cmp(&a.0));
        axes.truncate(ROMAN.len());
        let motor = root.walk().find_map(Motor::of);
        (axes.len() > 1).then_some(Self { motor, axes })
    }

    pub(super) fn drawn(&self, tongue: Tongue) -> Board {
        let heads = usize::from(self.motor.is_some()) + 1;
        let count = u32::try_from(self.axes.len() + heads).unwrap_or(u32::MAX);
        let pitch = 163.0 / f64::from(count);
        let wide = (pitch - 13.0).clamp(10.0, 26.0);
        let mut board = Board::new(165.0, 46.0);
        let middle = 14.0;
        let mut x = f64::midpoint(pitch, 1.0);
        let mut last: Option<(f64, Option<f64>)> = None;
        let mut put = |board: &mut Board, name: String, rows: Vec<String>, speed: Option<f64>| {
            let (low, high) = (
                spot(x - wide / 2.0, middle - 7.0),
                spot(x + wide / 2.0, middle + 7.0),
            );
            board.trail(Pen::Bold, &boxed(low, high));
            board.word(name, TEXT, vec![(spot(x, middle + 1.3), Side::Middle)]);
            for (text, y) in rows.into_iter().zip([27.0, 32.0, 37.0, 42.0]) {
                board.word(text, TEXT, vec![(spot(x, y), Side::Middle)]);
            }
            if let Some((from, before)) = last {
                let (a, b): (Spot, Spot) = (spot(from, middle), spot(low.x, middle));
                board.arrow(a, b);
                if let Some((fast, slow)) = before.zip(speed)
                    && (fast / slow - 1.0).abs() > 0.001
                {
                    let text = format!("i = {}", tongue.digits(fast / slow));
                    let at = f64::midpoint(a.x, b.x);
                    board.word(text, TEXT, vec![(spot(at, middle - 8.6), Side::Middle)]);
                }
            }
            last = Some((high.x, speed));
            x += pitch;
        };
        let speed = |value: f64| format!("{} min\u{207b}\u{b9}", tongue.digits(value / TURN));
        let power = |value: f64| format!("{} kW", tongue.digits(value / WATT));
        if let Some(motor) = &self.motor {
            let rows = vec![motor.name.clone(), power(motor.power), speed(motor.speed)];
            put(&mut board, tongue.say("Motor"), rows, Some(motor.speed));
        }
        for ((turn, torque), name) in self.axes.iter().zip(ROMAN) {
            let twist = format!("{} N\u{b7}m", tongue.digits(torque / METRE));
            let rows = vec![power(torque * turn), speed(*turn), twist];
            put(&mut board, tongue.fill("Axis {}", name), rows, Some(*turn));
        }
        put(&mut board, tongue.say("Load"), Vec::new(), None);
        board
    }
}
