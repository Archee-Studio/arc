use arc_design::Node;
use arc_solid::{Box3, Pose, V3};

use super::board::{Board, Pen, Side, TEXT, boxed, long, spot};
use super::number;
use super::tongue::Tongue;

const FROM: f64 = 8.0;
const LONG: f64 = 149.0;
const TALL: f64 = 46.0;
const LEAST: usize = 3;

struct Step {
    from: f64,
    to: f64,
    d: f64,
    label: String,
}

pub(super) struct Outline {
    steps: Vec<Step>,
    slots: Vec<(f64, f64, f64)>,
}

fn reach(bounds: Box3, pose: &Pose, (at, way): (V3, V3)) -> (f64, f64) {
    let places = bounds.corners().map(|p| (pose.apply(p) - at).dot(way));
    places
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), place| {
            (low.min(*place), high.max(*place))
        })
}

impl Outline {
    pub(super) fn of(node: &Node, tongue: Tongue) -> Option<Self> {
        let round = node.nodes.iter().filter(|inner| {
            let sized = number(inner, "d").is_some() && number(inner, "length").is_some();
            inner.solid && !inner.cut && sized && number(inner, "bore").is_none()
        });
        let mut axis: Option<(V3, V3)> = None;
        let mut steps: Vec<Step> = Vec::new();
        for inner in round {
            let (Some(piece), [pose]) = (inner.pieces.first(), inner.poses.as_slice()) else {
                continue;
            };
            let pose = pose.then(&piece.pose);
            let (at, way) = *axis.get_or_insert((pose.at, pose.x));
            let off = pose.at - at;
            let aside = (off - way * off.dot(way)).size();
            if pose.x.dot(way).abs() < 0.999 || aside > 0.01 {
                return None;
            }
            let (from, to) = reach(piece.shape.bounds(), &pose, (at, way));
            let d = inner.fact("d")?.number()?;
            let fit = d.fit.as_deref().unwrap_or_default();
            let label = format!("\u{2300}{} {fit}", tongue.digits(d.base));
            let label = label.trim_end().to_owned();
            steps.push(Step {
                from,
                to,
                d: d.base,
                label,
            });
        }
        steps.sort_by(|a, b| a.from.total_cmp(&b.from));
        if steps.len() < LEAST {
            return None;
        }
        let axis = axis?;
        let slots = node.nodes.iter().filter_map(|inner| {
            let size = inner
                .nodes
                .iter()
                .find(|size| number(size, super::key::field("deep")).is_some())?;
            let pocket = inner.nodes.iter().find(|pocket| pocket.cut)?;
            let (piece, pose) = (pocket.pieces.first()?, inner.poses.first()?);
            let pose = pose.then(pocket.poses.first()?).then(&piece.pose);
            let (from, to) = reach(piece.shape.bounds(), &pose, axis);
            Some((from, to, number(size, "width")?))
        });
        let slots = slots.collect();
        Some(Self { steps, slots })
    }

    pub(super) fn drawn(&self, tongue: Tongue) -> Board {
        let low = self
            .steps
            .iter()
            .map(|step| step.from)
            .fold(f64::MAX, f64::min);
        let high = self
            .steps
            .iter()
            .map(|step| step.to)
            .fold(f64::MIN, f64::max);
        let most = self.steps.iter().map(|step| step.d).fold(1.0, f64::max);
        let scale = (LONG / (high - low)).min(TALL / most);
        let x = |at: f64| scale.mul_add(at - low, FROM);
        let y = most.mul_add(scale / 2.0, 27.0);
        let foot = most.mul_add(scale / 2.0, y);
        let mut board = Board::new(165.0, foot + 24.0);
        board.line(Pen::Axis, spot(x(low) - 4.0, y), spot(x(high) + 4.0, y));
        let mut last = f64::MIN;
        for step in &self.steps {
            let half = step.d * scale / 2.0;
            let (a, b) = (x(step.from), x(step.to));
            board.trail(Pen::Bold, &boxed(spot(a, y - half), spot(b, y + half)));
            let middle = f64::midpoint(a, b).max(last + 4.6);
            last = middle;
            let top = y - most * scale / 2.0 - 2.0;
            let seat = middle.clamp(a, b);
            board.trail(
                Pen::Thin,
                &[
                    spot(seat, y + half),
                    spot(seat, y - half),
                    spot(middle, top),
                    spot(middle, top - long(&step.label, TEXT) - 1.0),
                ],
            );
            board.tip(spot(seat, y + half), spot(seat, y), 2.0);
            board.tip(spot(seat, y - half), spot(seat, y), 2.0);
            board.word(
                step.label.clone(),
                TEXT,
                vec![(spot(middle - 0.9, top), Side::Up)],
            );
            let text = tongue.digits(step.to - step.from);
            board.across((a, b), (y + half, foot + 8.0), text);
        }
        for (from, to, wide) in &self.slots {
            let half = wide * scale / 2.0;
            let ring = boxed(spot(x(*from), y - half), spot(x(*to), y + half));
            board.trail(Pen::Thin, &ring);
        }
        let text = tongue.digits(high - low);
        board.across((x(low), x(high)), (foot + 9.5, foot + 19.5), text);
        board
    }
}
