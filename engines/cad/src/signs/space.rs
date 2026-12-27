use super::dots::Dots;
use crate::check::crossing;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::paper::{Item, Sign};
use crate::sheet::{extent, span};

const DIM_CROSS: f64 = 40.0;
const FRAME_CROSS: f64 = 200.0;

#[derive(Debug, Default)]
pub(crate) struct Space {
    firm: Dots,
    soft: Dots,
    dims: Vec<(P2, P2)>,
    leads: Vec<(P2, P2)>,
    frames: Vec<Box2>,
    words: Vec<Box2>,
    tables: Vec<Box2>,
}

fn beads(path: &Path2) -> Vec<P2> {
    let length = path.length();
    let mut out = Vec::new();
    let mut s = 0.0;
    while s <= length {
        out.push(path.at(s / length.max(1e-9)));
        s += 0.5;
    }
    out
}

impl Space {
    pub(crate) fn new(items: &[Item]) -> Self {
        let mut space = Self::default();
        for item in items {
            space.add(item);
        }
        space
    }

    pub(crate) fn add(&mut self, item: &Item) {
        match item {
            Item::Stroke(stroke) => {
                let firm = matches!(stroke.ink, Ink::Outline | Ink::Frame);
                let dots = if firm { &mut self.firm } else { &mut self.soft };
                dots.extend(beads(&stroke.path));
                if stroke.ink == Ink::Dim
                    && let Path2::Line(a, b) = stroke.path
                {
                    self.dims.push((a, b));
                }
            }
            Item::Words(words) => self.words.push(span(words)),
            Item::Dim(dim) => {
                for (index, (a, b)) in dim.lines().into_iter().enumerate() {
                    self.soft.extend(beads(&Path2::Line(a, b)));
                    if index == 0 {
                        self.dims.push((a, b));
                    }
                }
                self.words.push(span(&dim.words()));
            }
            Item::Lead(lead) => {
                for pair in lead.points.windows(2) {
                    if let [a, b] = *pair {
                        self.soft.extend(beads(&Path2::Line(a, b)));
                        self.leads.push((a, b));
                    }
                }
            }
            Item::Arrow { tip, from } => self.soft.extend(beads(&Path2::Line(*tip, *from))),
            Item::Fill(points) => self.firm.extend(points.iter().copied()),
            Item::Sign(sign) => {
                let placed = sign.placed();
                let body = Sign {
                    leads: Vec::new(),
                    ..(**sign).clone()
                };
                if !body.tags.is_empty() {
                    self.frames.extend(extent(&body.placed()));
                }
                if sign.grid.is_some()
                    && let Some(area) = extent(&placed)
                {
                    self.tables.push(area);
                }
                for item in placed {
                    match item {
                        Item::Stroke(stroke) => self.firm.extend(beads(&stroke.path)),
                        other => self.add(&other),
                    }
                }
            }
            Item::Angle(angle) => {
                for part in angle.parts() {
                    self.add(&part);
                }
            }
            Item::Radius(radius) => {
                for part in radius.parts() {
                    self.add(&part);
                }
            }
            Item::Hatch(_) | Item::Shade { .. } => {}
        }
    }

    pub(super) fn room(&self, area: Box2, gap: f64) -> Option<f64> {
        let wide = Box2 {
            low: area.low.shift(-gap, -gap),
            high: area.high.shift(gap, gap),
        };
        if self.firm.all.iter().any(|p| wide.holds(*p))
            || self.words.iter().any(|words| wide.meets(*words))
            || self.tables.iter().any(|table| wide.meets(*table))
        {
            return None;
        }
        let mut leads = self.leads.iter().map(|(a, b)| Path2::Line(*a, *b));
        let struck = leads.any(|lead| beads(&lead).iter().any(|p| area.holds(*p)));
        let soft = count(self.soft.all.iter().filter(|p| wide.holds(**p)));
        Some(if struck { soft + FRAME_CROSS } else { soft })
    }

    pub(super) fn crossed(&self, points: &[P2], skip: f64) -> Option<f64> {
        let mut own = Vec::new();
        for pair in points.windows(2) {
            if let [a, b] = *pair {
                own.extend(beads(&Path2::Line(a, b)));
            }
        }
        let start = *points.first()?;
        own.retain(|p| p.to(start) > skip);
        if own.iter().any(|p| {
            self.words.iter().any(|words| words.holds(*p))
                || self.tables.iter().any(|table| table.holds(*p))
        }) {
            return None;
        }
        let near = |dots: &Dots| count(own.iter().filter(|p| dots.near(**p)));
        let dim_hits = points
            .windows(2)
            .filter_map(|pair| match *pair {
                [a, b] => Some((a, b)),
                _ => None,
            })
            .fold(0.0, |sum, seg| {
                sum + count(
                    self.dims
                        .iter()
                        .chain(&self.leads)
                        .filter(|dim| crossing(&seg, dim).is_some_and(|at| at.to(start) > skip)),
                )
            });
        let struck = |frame: &&Box2| own.iter().any(|p| frame.holds(*p));
        let frames = FRAME_CROSS * count(self.frames.iter().filter(struck));
        Some(
            frames
                + DIM_CROSS.mul_add(dim_hits, 4.0f64.mul_add(near(&self.firm), near(&self.soft))),
        )
    }
}

fn count<T>(items: impl Iterator<Item = T>) -> f64 {
    items.fold(0.0, |sum, _| sum + 1.0)
}

#[cfg(test)]
#[path = "space.test.rs"]
mod tests;
