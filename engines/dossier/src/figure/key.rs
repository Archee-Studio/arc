use arc_design::{Node, Value};

use super::board::{Board, CLOSE, LEFT, Pen, RIGHT, Side, Spot, TEXT, boxed, ring, spot};
use super::tongue::Tongue;
use super::{library, number};

const FIELDS: &str = include_str!("key.txt");
const R: f64 = 21.0;
const TALL: f64 = 24.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Slot {
    d: f64,
    wide: f64,
    high: f64,
    deep: f64,
    over: f64,
    count: f64,
}

pub(super) fn field(role: &str) -> &'static str {
    let mut pairs = FIELDS.lines().filter_map(|line| line.split_once(" = "));
    pairs
        .find(|(known, _)| *known == role)
        .map_or("", |(_, name)| name)
}

impl Slot {
    fn sized(node: &Node, count: f64) -> Option<Self> {
        let size = node.nodes.iter().find(|inner| {
            number(inner, field("deep")).is_some() && number(inner, field("over")).is_some()
        })?;
        Some(Self {
            d: number(node, "d")?,
            wide: number(size, "width")?,
            high: number(size, "height")?,
            deep: number(size, field("deep"))?,
            over: number(size, field("over"))?,
            count,
        })
    }

    fn chosen(node: &Node) -> Option<(f64, Self)> {
        let count = number(node, "count").filter(|count| *count >= 1.0)?;
        let proof = node.nodes.iter().find(|inner| inner.name == "proof")?;
        Some((number(node, "torque")?, Self::sized(proof, count)?))
    }

    pub(super) fn all(node: &Node) -> Vec<Self> {
        let keyless = matches!(node.fact("name"), Some(Value::Text(_))) && node.solid;
        if let Some(own) =
            Self::sized(node, number(node, "keys").unwrap_or(1.0)).filter(|_| !keyless)
        {
            return vec![own];
        }
        let deep = library(node);
        let near = node.nodes.iter().filter(|_| deep);
        let near = near.flat_map(|inner| std::iter::once(inner).chain(&inner.nodes));
        let found: Vec<(f64, Self)> = std::iter::once(node)
            .chain(near)
            .filter_map(Self::chosen)
            .collect();
        let most = found.iter().map(|(torque, _)| *torque).fold(0.0, f64::max);
        let mut out: Vec<Self> = Vec::new();
        for (torque, slot) in found {
            if torque > 0.5 * most && !out.contains(&slot) {
                out.push(slot);
            }
        }
        out
    }

    pub(super) fn drawn(&self, tongue: Tongue) -> Board {
        let scale = R / (self.d / 2.0);
        let hub = R + (2.5 * self.over * scale).clamp(7.0, 10.0);
        let at = spot(hub + 4.0, hub + 4.0);
        let mut board = Board::new(162.0, (2.0 * at.y).max(64.0));
        board.round(Pen::Bold, at, hub);
        self.section(&mut board, (at, scale), hub);
        let reach = hub + 2.0;
        let (left, right) = (spot(at.x - reach, at.y), spot(at.x + reach, at.y));
        board.line(Pen::Axis, left, right);
        let (top, foot) = (spot(at.x, at.y - reach), spot(at.x, at.y + reach));
        board.line(Pen::Axis, top, foot);
        let slant = R * std::f64::consts::FRAC_1_SQRT_2;
        let from = spot(at.x - slant, at.y + slant);
        let to = spot(at.x + slant, at.y - slant);
        board.line(Pen::Thin, from, to);
        board.tip(from, to, 2.0);
        board.tip(to, from, 2.0);
        let end = spot(at.x + hub + 2.0, at.y - hub + 3.0);
        board.trail(Pen::Thin, &[to, end, spot(end.x + 10.0, end.y)]);
        let label = format!("\u{2300}{}", tongue.digits(self.d));
        let place = vec![(spot(end.x + 0.5, end.y - 0.9), Side::Left)];
        board.word(label, TEXT, place);
        if self.count > 1.5 {
            let text = tongue.fill("{} keys", &tongue.digits(self.count));
            let place = vec![(spot(at.x + hub, at.y + hub), Side::Left)];
            board.word(text, TEXT, place);
        }
        self.detail(&mut board, tongue);
        board
    }

    fn section(&self, board: &mut Board, (at, scale): (Spot, f64), hub: f64) {
        let half = self.wide * scale / 2.0;
        let r = self.d * scale / 2.0;
        let (a, b) = (at.x - half, at.x + half);
        let depth = r - self.deep * scale;
        let rows = [
            depth,
            depth + self.high * scale,
            r + self.over * scale,
            r.mul_add(r, -(half * half)).max(0.0).sqrt(),
        ];
        board.round(Pen::Bold, at, r);
        let mut lower = vec![ring(at, r)];
        let mut upper = vec![ring(at, r), ring(at, hub)];
        let ways: &[f64] = if self.count > 1.5 {
            &[1.0, -1.0]
        } else {
            &[1.0]
        };
        for way in ways {
            let [floor, key, roof, edge] = rows.map(|up| way.mul_add(-up, at.y));
            let cut = |from: f64, to: f64| boxed(spot(a, from), spot(b, to));
            board.trail(Pen::Bold, &cut(roof, floor));
            board.line(Pen::Thin, spot(a, key), spot(b, key));
            lower.push(cut(edge, floor));
            upper.push(cut(edge, roof));
            board.hatch(&[cut(key, floor)], CLOSE);
        }
        board.hatch(&lower, LEFT);
        board.hatch(&upper, RIGHT);
    }

    fn detail(&self, board: &mut Board, tongue: Tongue) {
        let scale = (TALL / self.high).min(34.0 / self.wide);
        let (middle, level) = (110.0, 34.0);
        let half = self.wide * scale / 2.0;
        let floor = scale.mul_add(self.deep, level);
        let key = scale.mul_add(-self.high, floor);
        let roof = scale.mul_add(-self.over, level);
        let (a, b) = (middle - half, middle + half);
        let (left, right) = (a - 8.0, b + 8.0);
        let (top, foot) = (roof - 6.0, floor + 6.0);
        for (deep, end, lean) in [(floor, foot, LEFT), (roof, top, RIGHT)] {
            let slot = [(a, level), (a, deep), (b, deep), (b, level)].map(|(x, y)| spot(x, y));
            board.trail(Pen::Bold, &slot);
            let mut whole = vec![spot(right, level), spot(right, end)];
            whole.extend([spot(left, end), spot(left, level)]);
            whole.extend(slot);
            whole.push(spot(right, level));
            board.hatch(&[whole], lean);
        }
        for (from, to) in [(left, a), (b, right)] {
            board.line(Pen::Bold, spot(from, level), spot(to, level));
        }
        board.line(Pen::Bold, spot(a, key), spot(b, key));
        board.hatch(&[boxed(spot(a, key), spot(b, floor))], CLOSE);
        let sized = |name: &str, value: f64| format!("{name} = {}", tongue.digits(value));
        board.across((a, b), (roof, top - 5.0), sized("b", self.wide));
        board.upright((key, floor), (a, left - 5.0), sized("h", self.high));
        let side = (right, right + 5.0);
        board.upright((level, floor), side, sized("t1", self.deep));
        board.upright((roof, level), side, sized("t2", self.over));
    }
}
