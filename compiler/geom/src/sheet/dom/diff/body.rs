use super::super::super::{Attrib, Curve, Fill, Lettering, Mark, Placed, Run};
use super::super::say::turn;
use super::super::shape::{Blocks, Kind};
use super::SAME;

#[derive(Default)]
pub(super) struct Body {
    pub(super) spots: Vec<f64>,
    pub(super) sizes: Vec<f64>,
    pub(super) words: Vec<String>,
}

impl Body {
    pub(super) fn curve(&mut self, own: &Curve) {
        let Curve {
            control,
            fit,
            degree,
            knots,
            weights,
            closed,
        } = own;
        self.spots.extend(control.iter().chain(fit));
        self.sizes.extend(knots.iter().chain(weights));
        self.words.push(format!(
            "{} {} {degree} {closed}",
            control.len(),
            knots.len()
        ));
    }

    pub(super) fn letters(&mut self, own: &Lettering) {
        let Lettering {
            multi,
            at,
            height,
            rotation,
            text,
            anchor,
            width,
            factor,
            oblique,
            runs,
        } = own;
        self.spots.extend(at);
        self.sizes.extend([
            *height,
            turn(*rotation),
            *factor,
            *oblique,
            width.unwrap_or(0.0),
        ]);
        self.words.push(text.clone());
        self.words.push(format!("{multi} {anchor:?}"));
        for run in runs.iter().flatten().flatten() {
            match run {
                Run::Text { text, height } => {
                    self.words.push(text.clone());
                    self.sizes.push(*height);
                }
                Run::Stack {
                    upper,
                    lower,
                    kind,
                    height,
                } => {
                    self.words.push(format!("{upper}{kind}{lower}"));
                    self.sizes.push(*height);
                }
            }
        }
    }

    pub(super) fn fill(&mut self, own: &Fill) {
        let Fill {
            loops,
            solid,
            pattern,
            angle,
            scale,
            lines: _,
        } = own;
        for ring in loops {
            self.spots.extend(ring);
            self.words.push(ring.len().to_string());
        }
        self.sizes.extend([*angle, *scale]);
        self.words.push(format!("{solid} {pattern:?}"));
    }

    pub(super) fn placed(&mut self, own: &Placed) {
        let Placed {
            block,
            at,
            scale,
            rotation,
            attribs,
            array,
        } = own;
        self.spots.extend(at);
        self.sizes.extend(scale);
        self.sizes.push(turn(*rotation));
        self.sizes.extend(array.iter().flatten());
        self.words.push(block.clone());
        for Attrib {
            tag,
            text,
            at,
            height,
            rotation,
        } in attribs
        {
            self.spots.extend(at);
            self.sizes.extend([*height, turn(*rotation)]);
            self.words.extend([tag.clone(), text.clone()]);
        }
    }

    pub(super) fn take(&mut self, mark: &Mark, blocks: &Blocks<'_>) {
        self.words.push(Kind::of(mark).word().to_owned());
        match mark {
            Mark::Line(ends) => self.spots.extend(ends),
            Mark::Poly {
                points,
                bulges,
                closed,
            } => {
                self.spots.extend(points);
                if bulges.iter().any(|bulge| *bulge != 0.0) {
                    self.sizes.extend(bulges);
                }
                self.words.push(closed.to_string());
            }
            Mark::Circle { centre, radius } => {
                self.spots.extend(centre);
                self.sizes.push(*radius);
            }
            Mark::Arc {
                centre,
                radius,
                angles,
            } => {
                self.spots.extend(centre);
                self.sizes.push(*radius);
                self.sizes.extend(angles.map(turn));
            }
            Mark::Ellipse {
                centre,
                major,
                ratio,
                params,
            } => {
                self.spots.extend(centre);
                self.sizes.extend(major);
                self.sizes.push(*ratio);
                self.sizes.extend(params.iter().flatten());
            }
            Mark::Spline(curve) => self.curve(curve),
            Mark::Text(own) => self.letters(own),
            Mark::Dimension {
                block,
                measurement,
                kind,
                text,
                ..
            } => {
                self.sizes.extend(measurement);
                self.words.push(format!("{kind} {text:?}"));
                for item in blocks.items(block) {
                    if !matches!(item.mark, Mark::Dimension { .. }) {
                        self.take(&item.mark, blocks);
                    }
                }
            }
            Mark::Hatch(own) => self.fill(own),
            Mark::Insert(own) => self.placed(own),
            Mark::Point(own) => self.spots.extend(own),
            Mark::Solid(points) => self.spots.extend(points),
        }
    }

    pub(super) fn of(mark: &Mark, blocks: &Blocks<'_>) -> Self {
        let mut out = Self::default();
        out.take(mark, blocks);
        out
    }

    pub(super) fn alike(&self, other: &Self) -> bool {
        self.words == other.words && close(&self.sizes, &other.sizes)
    }

    pub(super) fn slid(&self, other: &Self) -> Option<[f64; 2]> {
        if !self.alike(other) || self.spots.len() != other.spots.len() {
            return None;
        }
        if close(&self.spots, &other.spots) {
            return Some([0.0, 0.0]);
        }
        let steps = self.spots.as_chunks::<2>().0.iter();
        let mut steps = steps
            .zip(other.spots.as_chunks::<2>().0)
            .map(|([ax, ay], [bx, by])| [bx - ax, by - ay]);
        let [dx, dy] = steps.next()?;
        steps
            .all(|[x, y]| (x - dx).abs() <= SAME && (y - dy).abs() <= SAME)
            .then_some([dx, dy])
    }
}

pub(super) fn close(one: &[f64], two: &[f64]) -> bool {
    one.len() == two.len()
        && one
            .iter()
            .zip(two)
            .all(|(a, b)| a.to_bits() == b.to_bits() || (a - b).abs() <= SAME)
}
