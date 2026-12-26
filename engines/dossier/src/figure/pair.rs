use arc_design::Node;

use super::board::{Board, Pen, Side, TEXT, boxed, spot};
use super::number;
use super::tongue::Tongue;
use crate::speech::Speech;

const TALL: f64 = 78.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pair {
    centre: f64,
    small: f64,
    large: f64,
    wide: f64,
    crossed: bool,
}

impl Pair {
    pub(super) fn of(node: &Node) -> Option<Self> {
        let wide = number(node, "width")?;
        let mesh = std::iter::once(node).chain(&node.nodes).find_map(|inner| {
            let centre = number(inner, "centre")?;
            Some((centre, number(inner, "worm_d")?, number(inner, "wheel_d")?))
        });
        if let Some((centre, small, large)) = mesh {
            return Some(Self {
                centre,
                small,
                large,
                wide,
                crossed: true,
            });
        }
        let (teeth, mate) = (number(node, "teeth")?, number(node, "mate_teeth")?);
        let small = number(node, "pitch_d")?;
        let large = small * mate / teeth;
        let centre = f64::midpoint(small, large);
        Some(Self {
            centre,
            small,
            large,
            wide,
            crossed: false,
        })
    }

    pub(super) fn names(&self, root: &Node) -> [Option<String>; 2] {
        let speech = Speech::of(root);
        let held = |node: &Node, d: f64| {
            let mut near = std::iter::once(node).chain(&node.nodes);
            near.any(|near| number(near, "pitch_d").is_some_and(|own| (own - d).abs() < 1e-6))
        };
        let part = |node: &&Node| node.path != root.path && node.walk().any(|inner| inner.solid);
        let named: Vec<(&Node, &str)> = root
            .walk()
            .filter(part)
            .filter_map(|node| Some((node, node.fact("name")?.text()?)))
            .collect();
        let small = named.iter().find(|(node, _)| held(node, self.small));
        let used = small.map(|(node, _)| node.path.as_str());
        let mut others = named
            .iter()
            .filter(|(node, _)| Some(node.path.as_str()) != used);
        let large = others.find(|(node, _)| held(node, self.large));
        [small, large].map(|found| found.map(|(_, name)| speech.part(name)))
    }

    pub(super) fn drawn(&self, tongue: Tongue, names: &[Option<String>; 2]) -> Board {
        let whole = self.centre + f64::midpoint(self.small, self.large);
        let scale = (TALL / whole).min(90.0 / self.small.max(self.large));
        let high = whole.mul_add(scale, 24.0);
        let mut board = Board::new(165.0, high);
        let top = 9.0;
        let (one, two) = (self.small * scale / 2.0, self.large * scale / 2.0);
        let small = top + one;
        let large = self.centre.mul_add(scale, small);
        let left = 26.0 + one.max(two);
        let wheel = spot(left, large);
        board.round(Pen::Axis, wheel, two);
        let sized = |name: &str, value: f64| format!("{name} = {}", tongue.digits(value));
        let half = self.wide * scale / 2.0;
        let right = 26.0f64.mul_add(1.0, left + two.max(one)) + half.max(one);
        if self.crossed {
            let long = two * 0.55;
            board.trail(
                Pen::Bold,
                &boxed(
                    spot(left - long, small - one),
                    spot(left + long, small + one),
                ),
            );
            board.line(
                Pen::Axis,
                spot(left - long - 5.0, small),
                spot(left + long + 5.0, small),
            );
            board.round(Pen::Bold, spot(right, small), one);
        } else {
            board.round(Pen::Axis, spot(left, small), one);
            let ring = boxed(
                spot(right - half, small - one),
                spot(right + half, small + one),
            );
            board.trail(Pen::Bold, &ring);
        }
        board.trail(
            Pen::Bold,
            &boxed(
                spot(right - half, large - two),
                spot(right + half, large + two),
            ),
        );
        for (x, y) in [(left, small), (left, large), (right, small), (right, large)] {
            board.line(Pen::Axis, spot(x - 4.0, y), spot(x + 4.0, y));
            board.line(Pen::Axis, spot(x, y - 4.0), spot(x, y + 4.0));
        }
        let [upper, lower] = names.clone();
        let rows = [(upper, small - one - 2.5), (lower, large + two + 5.0)];
        for (name, y) in rows {
            let place = vec![(spot(left, y), Side::Middle)];
            if let Some(name) = name {
                board.word(name, TEXT, place);
            }
        }
        let out = left - one.max(two) - 8.0;
        board.upright((small, large), (left, out), sized("a", self.centre));
        let edge = right + half.max(one) + 8.0;
        board.upright(
            (small - one, small + one),
            (right, edge),
            sized("d1", self.small),
        );
        board.upright(
            (large - two, large + two),
            (right + half, edge),
            sized("d2", self.large),
        );
        board.across(
            (right - half, right + half),
            (large + two, large + two + 8.0),
            sized("b", self.wide),
        );
        board
    }
}
