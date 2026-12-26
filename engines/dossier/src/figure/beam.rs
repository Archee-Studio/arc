use super::board::{Board, Pen, Side, Spot, TEXT, boxed, long, spot};
use super::load::{Beam, Cut, Point, Role};
use super::tongue::Tongue;

const WIDE: f64 = 165.0;
const FROM: f64 = 20.0;
const TO: f64 = 135.0;
const ASIDE: f64 = 1.4;
const HEAD: f64 = 2.8;
const NEWTON: f64 = 1e3;
const METRE: f64 = 1e6;
const TALL: f64 = 20.0;
const SHEAR: f64 = 12.0;
const ROD: f64 = 11.0;
const STEP: f64 = 2.5;

struct Plan<'b> {
    beam: &'b Beam,
    tongue: Tongue,
    board: Board,
    low: f64,
    long: f64,
    from: f64,
}

fn letter(index: usize) -> char {
    ('A'..='Z').nth(index).unwrap_or('Z')
}

fn around(x: f64, (up, down): (f64, f64), aside: f64) -> Vec<(Spot, Side)> {
    let rows = [0.0, 3.6, -3.6, 7.2, -7.2];
    let near = rows.iter().flat_map(|row| {
        [
            (spot(x + aside, up + row), Side::Left),
            (spot(x - aside, up + row), Side::Right),
            (spot(x + aside, down + row), Side::Left),
            (spot(x - aside, down + row), Side::Right),
        ]
    });
    near.collect()
}

impl Plan<'_> {
    fn x(&self, at: f64) -> f64 {
        self.from + (at - self.low) / self.long * (TO - self.from)
    }

    fn head(&mut self, text: String, y: f64) {
        let place = vec![(spot(1.0, y), Side::Left)];
        self.board.word(text, HEAD, place);
    }

    fn guides(&mut self, from: f64, to: f64) {
        for point in &self.beam.points {
            let x = self.x(point.at);
            self.board.line(Pen::Axis, spot(x, from), spot(x, to));
        }
    }

    fn sketch(&mut self, top: f64) {
        self.head(
            self.tongue.say("Places of supports and loads, mm"),
            top + 3.6,
        );
        let scale = (TO - self.from) / self.long;
        let rod: Vec<[f64; 3]> = self.beam.rod.clone();
        let thick = |at: f64| {
            let over = rod.iter().filter(|[from, to, _]| *from <= at && at <= *to);
            over.map(|[_, _, d]| d * scale / 2.0).fold(0.0, f64::max)
        };
        let (row, y) = (top + 11.0, top + self.middle());
        let points = &self.beam.points;
        let spots: Vec<f64> = points.iter().map(|point| self.x(point.at)).collect();
        for (pair, points) in spots.windows(2).zip(points.windows(2)) {
            let ([a, b], [one, two]) = (pair, points) else {
                continue;
            };
            let (from, to) = (spot(*a, row), spot(*b, row));
            let text = self.tongue.digits(two.at - one.at);
            self.board.line(Pen::Thin, from, to);
            self.board.tip(from, to, 2.0);
            self.board.tip(to, from, 2.0);
            let middle = f64::midpoint(*a, *b);
            let places = [-1.0, -4.5, 3.8].map(|up| (spot(middle, row + up), Side::Middle));
            self.board.word(text, TEXT, places.to_vec());
        }
        let wide = |point: &Point| point.wide * scale / 2.0;
        let edge = |point: Option<&Point>, way: f64| {
            let point = point?;
            let out = if point.role == Role::End {
                -wide(point)
            } else {
                3.0
            };
            Some(way.mul_add(out, self.x(point.at)))
        };
        if rod.is_empty()
            && let (Some(a), Some(b)) = (edge(points.first(), -1.0), edge(points.last(), 1.0))
        {
            self.board.line(Pen::Bold, spot(a, y), spot(b, y));
        }
        for [from, to, d] in &rod {
            let half = d * scale / 2.0;
            let (low, high) = (self.x(*from), self.x(*to));
            let ring = boxed(spot(low, y - half), spot(high, y + half));
            self.board.trail(Pen::Bold, &ring);
        }
        if !rod.is_empty() {
            let (a, b) = (self.x(self.low), self.x(self.low + self.long));
            self.board
                .line(Pen::Axis, spot(a - 3.0, y), spot(b + 3.0, y));
        }
        let mut second = false;
        for (index, (x, point)) in spots.iter().zip(points).enumerate() {
            let body = thick(point.at);
            let foot = if rod.is_empty() { y - 9.0 } else { y };
            let pen = if rod.is_empty() { Pen::Thin } else { Pen::Axis };
            self.board.line(pen, spot(*x, row - 1.0), spot(*x, foot));
            let (mut tall, mut out) = (body, wide(point).max(3.5));
            if point.role == Role::Support {
                let from = y + body;
                let foot = from + 4.0;
                let ring = [
                    spot(*x, from),
                    spot(x - 2.3, foot),
                    spot(x + 2.3, foot),
                    spot(*x, from),
                ];
                self.board.trail(Pen::Thin, &ring);
                let ground = if second { foot + 1.2 } else { foot };
                self.board
                    .line(Pen::Bold, spot(x - 3.5, ground), spot(x + 3.5, ground));
                second = true;
                out = 3.5;
            } else if point.role == Role::Load || rod.is_empty() {
                let half = wide(point).max(2.0);
                tall = if point.role == Role::End {
                    2.5
                } else {
                    body + if rod.is_empty() { 7.0 } else { 3.5 }
                };
                let (low, high) = (spot(x - half, y - tall), spot(x + half, y + tall));
                let parts = if rod.is_empty() {
                    vec![(low, high)]
                } else {
                    vec![(low, spot(high.x, y - body)), (spot(low.x, y + body), high)]
                };
                for (low, high) in parts {
                    self.board.trail(Pen::Bold, &boxed(low, high));
                    if point.role == Role::Load {
                        self.board.line(Pen::Thin, low, high);
                        self.board
                            .line(Pen::Thin, spot(high.x, low.y), spot(low.x, high.y));
                    }
                }
            }
            let mut places = around(*x, (y - 2.0, y + 4.6), out + 1.2);
            if !rod.is_empty() {
                let up = y - tall - 1.4;
                places = vec![
                    (spot(x + 1.2, up), Side::Left),
                    (spot(x - 1.2, up), Side::Right),
                ];
            }
            self.board.word(letter(index).to_string(), HEAD, places);
        }
    }

    fn middle(&self) -> f64 {
        let most = self.beam.rod.iter().map(|[_, _, d]| *d).fold(0.0, f64::max);
        if most > 0.0 {
            (most * (TO - self.from) / self.long).mul_add(0.5, 21.5)
        } else {
            26.0
        }
    }

    fn foot(&self) -> f64 {
        self.middle().mul_add(2.0, -15.0).max(37.0)
    }

    fn forces(&mut self, (top, plane, text): (f64, usize, &str)) {
        self.head(self.tongue.say(text), top + 3.6);
        let y = top + 7.0 + ROD;
        self.guides(top + 5.5, y + ROD + 1.0);
        let most = |points: &[Point]| {
            let sizes = points.iter().flat_map(|point| point.force);
            sizes.map(f64::abs).fold(1.0, f64::max)
        };
        let most = most(&self.beam.points);
        let spots: Vec<f64> = self
            .beam
            .points
            .iter()
            .map(|point| self.x(point.at))
            .collect();
        if let (Some(a), Some(b)) = (spots.first(), spots.last()) {
            self.board.line(Pen::Bold, spot(*a, y), spot(*b, y));
        }
        for (index, (x, point)) in spots.iter().zip(&self.beam.points).enumerate() {
            let force = point.force.get(plane).copied().unwrap_or_default();
            if force.abs() >= NEWTON {
                let size = (force.abs() / most).mul_add(ROD - 5.0, 5.0);
                let tip = y - size.copysign(force);
                self.board.arrow(spot(*x, y), spot(*x, tip));
                let text = self.named(index, point, force);
                let near = if force > 0.0 { tip + 2.6 } else { tip };
                let places = around(*x, (near, 2.0f64.mul_add(y, 2.6) - near), ASIDE);
                self.board.word(text, TEXT, places);
            }
            let cut = point.bend.get(plane).copied().unwrap_or_default();
            let turn = cut.before - cut.after;
            if turn.abs() >= METRE / 10.0 {
                self.turned((*x, y), turn);
                let text = format!(
                    "M{} = {} N\u{b7}m",
                    letter(index),
                    self.tongue.digits(turn.abs() / METRE)
                );
                let places = around(*x, (y - 4.6, y + 7.2), 4.4);
                self.board.word(text, TEXT, places);
            }
        }
    }

    fn named(&self, index: usize, point: &Point, force: f64) -> String {
        let name = if point.role == Role::Support {
            'R'
        } else {
            'F'
        };
        let size = self.tongue.digits(force.abs() / NEWTON);
        format!("{name}{} = {size}", letter(index))
    }

    fn margin(&self) -> f64 {
        let Some(first) = self.beam.points.first() else {
            return FROM;
        };
        let forces = first.force.iter().filter(|force| force.abs() >= NEWTON);
        let texts = forces.map(|force| long(&self.named(0, first, *force), TEXT));
        let room = texts.fold(0.0, f64::max) + ASIDE + 1.0;
        room.clamp(FROM, TO / 4.0)
    }

    fn turned(&mut self, (x, y): (f64, f64), turn: f64) {
        let (from, to) = (-0.9_f64, 2.2_f64);
        let at = |t: f64| {
            let angle = (to - from).mul_add(t, from);
            spot(
                3.6f64.mul_add(angle.cos(), x),
                (-3.6f64).mul_add(angle.sin(), y),
            )
        };
        let arc: Vec<Spot> = (0..=16).map(|step| at(f64::from(step) / 16.0)).collect();
        self.board.trail(Pen::Thin, &arc);
        if turn > 0.0 {
            self.board.tip(at(1.0), at(0.8), 2.0);
        } else {
            self.board.tip(at(0.0), at(0.2), 2.0);
        }
    }

    fn filled(&mut self, (y, scale): (f64, f64), (a, b): ((f64, f64), (f64, f64))) {
        let end = |(x, value): (f64, f64)| spot(x, scale.mul_add(value, y));
        self.board.line(Pen::Bold, end(a), end(b));
        for (x, value) in [a, b] {
            if (value * scale).abs() > 0.05 {
                self.board.line(Pen::Bold, spot(x, y), end((x, value)));
            }
        }
        let mut x = STEP * ((a.0 / STEP).floor() + 1.0);
        while x < b.0 - 0.6 {
            let value = (b.1 - a.1).mul_add((x - a.0) / (b.0 - a.0), a.1);
            if x > a.0 + 0.6 && (value * scale).abs() > 0.3 {
                self.board.line(Pen::Thin, spot(x, y), end((x, value)));
            }
            x += STEP;
        }
    }

    fn shear(&mut self, top: f64, plane: usize, name: &str, scale: f64) -> f64 {
        let text = self.tongue.fill("Shear force {}, N", name);
        self.head(text, top + 3.6);
        let segs = shears(&self.beam.points, plane);
        let (low, high) = shear_reach(&segs);
        let y = scale.mul_add(high, top + 12.0);
        let bottom = scale.mul_add(-low, y) + 8.0;
        self.guides(top + 5.5, bottom - 7.0);
        self.board
            .line(Pen::Thin, spot(self.from - 4.0, y), spot(TO + 4.0, y));
        for &(at_a, at_b, q) in &segs {
            let (a, b) = (self.x(at_a), self.x(at_b));
            self.filled((y, -scale), ((a, q), (b, q)));
            if q.abs() < NEWTON {
                continue;
            }
            let end = scale.mul_add(-q, y);
            let out = if q > 0.0 { end - 1.0 } else { end + 3.6 };
            let mid = f64::midpoint(a, b);
            let mut places = vec![
                (spot(mid, out), Side::Middle),
                (spot(a + 1.2, out), Side::Left),
                (spot(b - 1.2, out), Side::Right),
            ];
            let alt = if q > 0.0 { y + 3.6 } else { y - 1.0 };
            places.push((spot(mid, alt), Side::Middle));
            places.extend(around(mid, (out, alt), 1.4));
            self.board
                .word(self.tongue.digits(q.abs() / NEWTON), TEXT, places);
        }
        bottom
    }

    fn bend(&mut self, top: f64, plane: usize, name: &str, scale: f64) -> f64 {
        let text = self.tongue.fill("Bending moment {}, N\u{b7}m", name);
        self.head(text, top + 3.6);
        let cuts: Vec<(f64, Cut)> = self
            .beam
            .points
            .iter()
            .map(|point| {
                let cut = point.bend.get(plane).copied().unwrap_or_default();
                (self.x(point.at), cut)
            })
            .collect();
        let (low, high) = reach(&self.beam.points, plane);
        let y = scale.mul_add(-low, top + 10.0);
        let bottom = scale.mul_add(high, y) + 8.0;
        self.guides(top + 5.5, bottom - 7.0);
        self.board
            .line(Pen::Thin, spot(self.from - 4.0, y), spot(TO + 4.0, y));
        for pair in cuts.windows(2) {
            if let [(a, from), (b, to)] = pair {
                self.filled((y, scale), ((*a, from.after), (*b, to.before)));
            }
        }
        for (x, cut) in cuts {
            let jump = (cut.before - cut.after).abs() > METRE / 10.0;
            let values = if jump {
                vec![(cut.before, Side::Right), (cut.after, Side::Left)]
            } else {
                vec![(cut.before, Side::Middle)]
            };
            for (value, side) in values {
                if value.abs() < METRE / 10.0 {
                    continue;
                }
                let end = scale.mul_add(value, y);
                let out = if value > 0.0 { end + 3.6 } else { end - 1.0 };
                let mut places = vec![
                    (spot(x + 1.2, out), Side::Left),
                    (spot(x - 1.2, out), Side::Right),
                ];
                if side == Side::Right {
                    places.reverse();
                }
                places.extend(around(x, (end + 1.3, out), 1.4));
                self.board
                    .word(self.tongue.digits(value.abs() / METRE), TEXT, places);
            }
        }
        bottom
    }

    fn twist(&mut self, top: f64, (from, to, torque): (f64, f64, f64)) {
        self.head(self.tongue.say("Torque T, N\u{b7}m"), top + 3.6);
        let y = top + 7.0;
        self.guides(top + 5.5, y + 11.0);
        self.board
            .line(Pen::Thin, spot(self.from - 4.0, y), spot(TO + 4.0, y));
        let (a, b) = (self.x(from), self.x(to));
        self.filled((y, 1.0), ((a, 10.0), (b, 10.0)));
        let text = self.tongue.digits(torque / METRE);
        let mut places = vec![
            (spot(a - 1.4, y + 10.0), Side::Right),
            (spot(b + 1.4, y + 10.0), Side::Left),
        ];
        places.push((spot(f64::midpoint(a, b), y + 14.0), Side::Middle));
        self.board.word(text, TEXT, places);
    }
}

fn shears(points: &[Point], plane: usize) -> Vec<(f64, f64, f64)> {
    let mut out = Vec::new();
    let mut q = 0.0;
    let mut idx = 0;
    while let Some(first) = points.get(idx) {
        let at = first.at;
        while let Some(point) = points.get(idx).filter(|point| (point.at - at).abs() < 1e-9) {
            q += point.force.get(plane).copied().unwrap_or_default();
            idx += 1;
        }
        if let Some(next) = points.get(idx) {
            out.push((at, next.at, q));
        }
    }
    out
}

fn shear_reach(segs: &[(f64, f64, f64)]) -> (f64, f64) {
    segs.iter().fold((0.0, 0.0), |(low, high), &(_, _, q)| {
        (q.min(low), q.max(high))
    })
}

fn reach(points: &[Point], plane: usize) -> (f64, f64) {
    let cuts = points.iter().filter_map(|point| point.bend.get(plane));
    cuts.flat_map(|cut| [cut.before, cut.after])
        .fold((0.0, 0.0), |(low, high), value| {
            (value.min(low), value.max(high))
        })
}

pub(super) fn drawn(beam: &Beam, tongue: Tongue) -> Board {
    let edges = beam.points.iter().flat_map(|point| {
        let half = point.wide / 2.0;
        [point.at - half, point.at + half]
    });
    let (low, top) = edges.fold((f64::MAX, f64::MIN), |(low, high), edge| {
        (low.min(edge), high.max(edge))
    });
    let long = top - low;
    let shear_spans = [
        shear_reach(&shears(&beam.points, 0)),
        shear_reach(&shears(&beam.points, 1)),
    ];
    let shear_most = shear_spans
        .iter()
        .map(|(low, high)| high - low)
        .fold(1.0, f64::max);
    let shear_scale = SHEAR / shear_most;
    let spans = [reach(&beam.points, 0), reach(&beam.points, 1)];
    let most = spans
        .iter()
        .map(|(low, high)| high - low)
        .fold(1.0, f64::max);
    let scale = TALL / most;
    let forces = 2.0f64.mul_add(ROD, 9.0);
    let shear_high: f64 = shear_spans
        .iter()
        .map(|(low, high)| shear_scale.mul_add(high - low, 20.0))
        .sum();
    let high: f64 = spans
        .iter()
        .map(|(low, high)| scale.mul_add(high - low, 18.0))
        .sum();
    let twist = if beam.torque.is_some() { 25.0 } else { 0.0 };
    let high = 2.0f64.mul_add(forces, shear_high + high) + twist;
    let mut plan = Plan {
        beam,
        tongue,
        board: Board::new(WIDE, high),
        low,
        long: long.max(1e-9),
        from: FROM,
    };
    plan.from = plan.margin();
    let mut top = plan.foot();
    plan.board.grow(top);
    plan.sketch(0.0);
    for (plane, text, q_name, m_name) in [
        (0, "Forces in the vertical plane, N", "Qy", "Mx"),
        (1, "Forces in the horizontal plane, N", "Qx", "My"),
    ] {
        plan.forces((top, plane, text));
        top = plan.shear(top + forces, plane, q_name, shear_scale);
        top = plan.bend(top, plane, m_name, scale);
    }
    if let Some(torque) = beam.torque {
        plan.twist(top, torque);
    }
    plan.board
}

#[cfg(test)]
#[path = "beam.test.rs"]
mod tests;
