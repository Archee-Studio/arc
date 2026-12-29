use std::ops::Range;

use crate::lower::{Node, Shift};
use arc_kernel::solid::{Box3, Pose, V3};

use crate::layout::marks::edge::gathered;
use crate::layout::marks::measure::{Base, Size, Tape};
use crate::layout::marks::trace::{round, tidy};

const NEAR: f64 = 2e-3;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];

#[derive(Debug)]
pub(crate) struct Loose {
    from: V3,
    by: V3,
    around: Box3,
    held: Range<usize>,
    pub(crate) open: bool,
}

pub(crate) fn read(child: &Node, shift: &Shift, around: Box3) -> Option<Loose> {
    if shift.name != "across" || child.poses.len() != 1 {
        return None;
    }
    let by = shift.to - shift.from;
    let parts: Vec<f64> = WAYS.iter().map(|way| way.dot(by).abs()).collect();
    let moved = parts.iter().filter(|part| **part > 1e-6).count();
    let written = parts.iter().all(|part| (round(*part) - part).abs() < NEAR);
    (moved == 2 && written && !tidy(by.size())).then_some(Loose {
        from: shift.from,
        by,
        around,
        held: 0..0,
        open: true,
    })
}

impl Loose {
    pub(crate) fn moved(self, pose: &Pose, start: usize) -> Self {
        Self {
            from: pose.apply(self.from),
            by: pose.turn(self.by),
            around: self.around,
            held: start..start,
            open: true,
        }
    }

    pub(crate) const fn close(&mut self, end: usize) {
        self.held.end = end;
        self.open = false;
    }
}

fn edge(way: V3, p: V3) -> f64 {
    let rest = WAYS.iter().filter(|other| other.dot(way).abs() < 0.5);
    let sum: f64 = rest.map(|other| other.dot(p)).sum();
    if way == V3::Z { -sum } else { sum }
}

impl Tape<'_> {
    pub(crate) fn scatter(&mut self) {
        let loose = std::mem::take(&mut self.loose);
        let mut told: Vec<(V3, V3, f64)> = Vec::new();
        for one in &loose {
            for way in WAYS {
                let by = round(way.dot(one.by).abs());
                let same = |(from, along, known): &(V3, V3, f64)| {
                    (*from - one.from).size() < 1e-6 && *along == way && (known - by).abs() < 1e-6
                };
                if by < 1e-6 || told.iter().any(same) {
                    continue;
                }
                told.push((one.from, way, by));
                let side = |sign: f64| {
                    let near = |other: &&Loose| {
                        (other.from - one.from).size() < 1e-6
                            && (way.dot(other.by) - sign * by).abs() < 2.0 * NEAR
                    };
                    let spots = loose.iter().filter(near);
                    spots.min_by(|a, b| edge(way, a.by).total_cmp(&edge(way, b.by)))
                };
                let (first, last) = (side(-1.0), side(1.0));
                let Some(around) = [first, last]
                    .into_iter()
                    .flatten()
                    .map(|one| one.around)
                    .reduce(|a, b| a.joined(&b))
                else {
                    continue;
                };
                let end = |side: Option<&Loose>, sign: f64| {
                    side.map_or(one.from, |_| one.from + way * (sign * by))
                };
                let (a, b) = (end(first, -1.0), end(last, 1.0));
                let value = round((b - a).size());
                self.sizes.push(Size::Span {
                    a,
                    b,
                    around,
                    label: self.written.length(value),
                    value,
                    cut: true,
                    base: Base::default(),
                });
            }
        }
        let held = |index: usize| loose.iter().any(|one| one.held.contains(&index));
        if loose.is_empty() {
            return;
        }
        let sizes = std::mem::take(&mut self.sizes).into_iter().enumerate();
        let (own, rest): (Vec<_>, Vec<_>) = sizes.partition(|(index, _)| held(*index));
        self.sizes = rest.into_iter().map(|(_, size)| size).collect();
        let own = own.into_iter().map(|(_, size)| size).collect();
        self.sizes.extend(gathered(own));
    }
}
