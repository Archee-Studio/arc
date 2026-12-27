use arc_design::{Node, columns};

use super::board::{Board, Pen, Side, Spot, TEXT, boxed, spot};
use super::number;
use super::tongue::Tongue;

const TURN: f64 = std::f64::consts::TAU / 60.0;
const METRE: f64 = 1e6;
const WATT: f64 = 1e9;
const MOST: usize = 8;
const NEAR: f64 = 0.99;

struct Motor {
    name: String,
    power: f64,
    speed: f64,
}

pub(super) struct Drive {
    motor: Option<Motor>,
    axes: Vec<(String, f64, f64)>,
}

fn numeral(name: &str) -> bool {
    name.chars().all(|one| "IVXLCDM".contains(one))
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
        let mut axes: Vec<(String, f64, f64)> = columns(root, root.hint("cad", "shafts"))
            .into_iter()
            .map(|(name, spin)| (name, spin.speed, spin.torque))
            .collect();
        axes.truncate(MOST);
        let motor = root.walk().find_map(Motor::of);
        let motor = motor.filter(|motor| {
            let first = axes.first();
            first.is_some_and(|(_, speed, _)| *speed < motor.speed * NEAR)
        });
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
        let ends = self.axes.last().is_some_and(|(name, ..)| !numeral(name));
        for (name, turn, torque) in &self.axes {
            let twist = format!("{} N\u{b7}m", tongue.digits(torque / METRE));
            let rows = vec![power(torque * turn), speed(*turn), twist];
            put(
                &mut board,
                if numeral(name) {
                    tongue.fill("Axis {}", name)
                } else {
                    tongue.say(name)
                },
                rows,
                Some(*turn),
            );
        }
        if !ends {
            put(&mut board, tongue.say("Load"), Vec::new(), None);
        }
        board
    }
}
