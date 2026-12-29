use super::contact::{Solve, Thing};
use super::matter::SAME;
use super::way::{Way, at};
use crate::eval::Found;
use crate::value::{Quantity, Value};

type Pitch = (f64, Quantity, i32);

pub(super) struct Row {
    pub(super) spots: Vec<f64>,
    pub(super) told: Vec<(&'static str, Quantity, f64, f64)>,
    pub(super) even: Option<f64>,
    pub(super) middle: bool,
}

fn shown(size: f64) -> Value {
    Value::Number(Quantity::length((size * 1000.0).round() / 1000.0))
}

impl Solve<'_, '_, '_> {
    pub(super) fn pitches(&self, free: &[usize]) -> Found<[Option<Pitch>; 3]> {
        let mut out = [None, None, None];
        let pitch = &self.stand.pitch;
        let counts = &self.stand.counts;
        let Some(first) = pitch.first() else {
            return if counts.is_empty() {
                Ok(out)
            } else {
                self.fail(
                    self.stand.span,
                    "`count` says how many, but not how far apart",
                    "add `pitch = 30 mm`, or leave `count` out: a list of distances makes one copy each",
                )
            };
        };
        let open: Vec<usize> = free
            .iter()
            .copied()
            .filter(|axis| {
                !self
                    .stand
                    .asks
                    .iter()
                    .any(|ask| self.on(ask.0) == Some(*axis))
            })
            .collect();
        let axes: Vec<usize> = match (pitch.len(), open.as_slice(), free) {
            (1, [axis], _) | (1, _, [axis]) => vec![*axis],
            (count, _, _) if count > 1 && count == free.len() => free.to_vec(),
            _ => {
                let names = free.iter().map(|axis| {
                    let (low, high) = self.frame.words(*axis);
                    format!("{low} to {high}")
                });
                let names: Vec<String> = names.collect();
                return self.fail(
                    self.stand.span,
                    "`pitch` could run in more than one direction",
                    format!(
                        "give one length for each, {}, such as pitch = [{}, 0 mm]",
                        names.join(" then "),
                        Value::Number(first.clone())
                    ),
                );
            }
        };
        if counts.len() > 1 && counts.len() != axes.len() {
            return self.fail(
                self.stand.span,
                "`count` and `pitch` have lists of different lengths",
                "give one number for each pitch, such as count = [4, 2]",
            );
        }
        for (index, axis) in axes.iter().enumerate() {
            let Some(size) = pitch.get(index).filter(|size| size.base.abs() > SAME) else {
                continue;
            };
            let count = counts.get(index).or_else(|| counts.first()).copied();
            if let Some(slot) = out.get_mut(*axis) {
                *slot = Some((size.base, size.clone(), count.unwrap_or(2)));
            }
        }
        Ok(out)
    }

    pub(super) fn on(&self, way: Way) -> Option<usize> {
        self.frame.find(way).map(|(axis, _)| axis)
    }

    pub(super) fn row(
        &self,
        axis: usize,
        thing: &Thing,
        (low, high): (f64, f64),
        pitch: Option<Pitch>,
    ) -> Found<Row> {
        let stand = self.stand;
        let centre = thing.centres.get(axis) == Some(&true);
        let (a, b) = (at(thing.span.low, axis), at(thing.span.high, axis));
        let mid = if centre {
            at(thing.mid, axis)
        } else {
            f64::midpoint(a, b)
        };
        let (words, long) = (self.frame.words(axis), b - a);
        let mut row = Row {
            spots: Vec::new(),
            told: Vec::new(),
            even: None,
            middle: false,
        };
        let mut sides = [false, false];
        let mut last = (stand.span, true);
        for (way, size, span) in &stand.asks {
            let Some((own, up)) = self.frame.find(*way) else {
                continue;
            };
            if own != axis {
                continue;
            }
            let own = match (centre, up) {
                (true, _) => mid,
                (false, true) => b,
                (false, false) => a,
            };
            let (wall, to) = if up {
                (high, high - size.base)
            } else {
                (low, low + size.base)
            };
            row.told.push((way.name(), size.clone(), wall, to));
            let spot = to - own;
            if !row.spots.iter().any(|known| (known - spot).abs() < SAME) {
                row.spots.push(spot);
            }
            if let Some(side) = sides.get_mut(usize::from(up)) {
                *side = true;
            }
            last = (*span, up);
        }
        let half = f64::midpoint(low, high) - mid;
        let own = if centre { mid } else { a };
        if let Some((step, size, count)) = pitch {
            let inward = if last.1 && sides[1] { -1.0 } else { 1.0 };
            let start = match row.spots.as_slice() {
                [] => half - step * f64::from(count - 1) / 2.0,
                [only] => *only,
                _ => {
                    return self.fail(
                        stand.span,
                        format!(
                            "from {} to {} both a pitch and two places are given",
                            words.0, words.1
                        ),
                        "keep the pitch, or keep the distances",
                    );
                }
            };
            if row.spots.is_empty() {
                row.even = Some(start + own);
            }
            let steps = (0..count).map(|turn| (step * inward).mul_add(f64::from(turn), start));
            row.spots = steps.collect();
            if let (2, [from, to]) = (count, row.spots.as_slice()) {
                row.told.push(("pitch", size, from + own, to + own));
            }
        } else if let ([spot], [(_, size, ..)]) = (row.spots.as_slice(), row.told.as_slice()) {
            let flush = (long - (high - low)).abs() < 1e-6;
            row.middle = (spot - half).abs() < SAME && !flush && (!centre || size.worked);
        } else if row.spots.is_empty() {
            let flush = !centre && (long - (high - low)).abs() < 1e-6;
            if !flush && stand.centred.is_none() {
                return self.unplaced(words);
            }
            row.even = (!flush).then_some(half + own);
            row.spots.push(half);
        }
        let mut sorted = row.spots.clone();
        sorted.sort_by(f64::total_cmp);
        let tight = sorted.windows(2).any(|pair| match pair {
            [one, two] => two - one < long - SAME,
            _ => false,
        });
        if tight {
            let pinned = sides == [true, true] && !centre;
            return self.crowded(words, long, pinned.then_some(high - low));
        }
        Ok(row)
    }

    fn unplaced<T>(&self, (low, high): (&str, &str)) -> Found<T> {
        let name = &self.stand.name;
        let host = self
            .stand
            .hosts
            .first()
            .map_or("", |host| host.name.as_str());
        self.fail(
            self.stand.span,
            format!("nothing says where `{name}` is from {low} to {high} on `{host}`"),
            format!("add `{low} = 20 mm`, `{high} = 20 mm` or `centred = true`"),
        )
    }

    fn crowded<T>(&self, words: (&str, &str), long: f64, room: Option<f64>) -> Found<T> {
        let name = &self.stand.name;
        let (low, high) = words;
        if let Some(room) = room {
            let gaps = self.stand.asks.iter().filter_map(|(way, size, _)| {
                (way.name() == low || way.name() == high).then_some(size.base)
            });
            let want = room - gaps.sum::<f64>();
            return self.fail(
                self.stand.span,
                format!(
                    "`{low}` and `{high}` together need `{name}` to be {} long there, but it is {}",
                    shown(want),
                    shown(long)
                ),
                format!("keep one of the two, or make it {} long", shown(want)),
            );
        }
        self.fail(
            self.stand.span,
            format!(
                "two copies of `{name}` share space from {low} to {high}; it is {} wide",
                shown(long)
            ),
            "put them further apart, or leave one place out",
        )
    }
}
