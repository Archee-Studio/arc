use crate::drawing::{Drawing, Label};
pub(super) use crate::drawing::{Pen, Side, Spot, spot};

const CAP: f64 = 0.72;
const ASIDE: f64 = 0.6;
pub(super) const LEFT: (f64, f64) = (1.0, 2.0);
pub(super) const RIGHT: (f64, f64) = (-1.0, 2.0);
pub(super) const CLOSE: (f64, f64) = (-1.0, 1.0);
pub(super) const TEXT: f64 = 2.6;

#[derive(Clone, Copy, Debug)]
struct Frame {
    low: Spot,
    high: Spot,
}

#[derive(Clone, Debug)]
struct Word {
    text: String,
    height: f64,
    places: Vec<(Spot, Side)>,
}

struct Seat<'w> {
    word: &'w Word,
    place: (Spot, Side),
    clear: bool,
}

#[derive(Debug)]
pub(super) struct Board {
    wide: f64,
    high: f64,
    lines: Vec<(Spot, Spot, Pen)>,
    tips: Vec<[Spot; 3]>,
    words: Vec<Word>,
}

pub(super) fn ring(at: Spot, r: f64) -> Vec<Spot> {
    let step = std::f64::consts::TAU / 72.0;
    let place = |index: u32| {
        let (sin, cos) = (step * f64::from(index)).sin_cos();
        spot(r.mul_add(cos, at.x), r.mul_add(sin, at.y))
    };
    (0..=72).map(place).collect()
}

pub(super) fn boxed(low: Spot, high: Spot) -> Vec<Spot> {
    vec![low, spot(high.x, low.y), high, spot(low.x, high.y), low]
}

pub(super) fn long(text: &str, height: f64) -> f64 {
    let letter = |letter: char| match letter {
        'i' | 'j' | 'l' | ',' | '.' | ' ' | '\u{b7}' | '(' | ')' | 'I' => 0.33,
        'm' | 'M' | 'W' | '\u{2300}' => 0.89,
        'A'..='Z' => 0.72,
        _ => 0.56,
    };
    text.chars().map(letter).sum::<f64>() * height / CAP
}

fn framed(text: &str, height: f64, (at, side): (Spot, Side)) -> Frame {
    let long = long(text, height);
    if side == Side::Up {
        return Frame {
            low: spot(at.x - height - ASIDE, at.y - long - ASIDE),
            high: spot(at.x + ASIDE, at.y + ASIDE),
        };
    }
    let from = match side {
        Side::Left | Side::Up => at.x,
        Side::Middle => at.x - long / 2.0,
        Side::Right => at.x - long,
    };
    Frame {
        low: spot(from - ASIDE, at.y - height - ASIDE),
        high: spot(from + long + ASIDE, at.y + ASIDE),
    }
}

impl Frame {
    fn meets(&self, other: &Self) -> bool {
        self.low.x < other.high.x
            && other.low.x < self.high.x
            && self.low.y < other.high.y
            && other.low.y < self.high.y
    }

    fn crossed(&self, a: Spot, b: Spot) -> bool {
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        let sides = [
            (a.x, b.x - a.x, self.low.x, self.high.x),
            (a.y, b.y - a.y, self.low.y, self.high.y),
        ];
        for (start, way, low, high) in sides {
            if way.abs() < 1e-9 {
                if start <= low || start >= high {
                    return false;
                }
                continue;
            }
            let (one, two) = ((low - start) / way, (high - start) / way);
            from = from.max(one.min(two));
            to = to.min(one.max(two));
        }
        from < to
    }
}

impl Board {
    pub(super) const fn new(wide: f64, high: f64) -> Self {
        Self {
            wide,
            high,
            lines: Vec::new(),
            tips: Vec::new(),
            words: Vec::new(),
        }
    }

    pub(super) fn line(&mut self, pen: Pen, a: Spot, b: Spot) {
        self.lines.push((a, b, pen));
    }

    pub(super) fn trail(&mut self, pen: Pen, points: &[Spot]) {
        for pair in points.windows(2) {
            if let [a, b] = *pair {
                self.line(pen, a, b);
            }
        }
    }

    pub(super) fn tip(&mut self, at: Spot, from: Spot, size: f64) {
        let long = (from.x - at.x).hypot(from.y - at.y).max(1e-9);
        let way = spot((from.x - at.x) / long, (from.y - at.y) / long);
        let base = spot(size.mul_add(way.x, at.x), size.mul_add(way.y, at.y));
        let half = size / 6.0;
        self.tips.push([
            at,
            spot(half.mul_add(-way.y, base.x), half.mul_add(way.x, base.y)),
            spot(half.mul_add(way.y, base.x), half.mul_add(-way.x, base.y)),
        ]);
    }

    pub(super) fn arrow(&mut self, from: Spot, to: Spot) {
        self.line(Pen::Thin, from, to);
        self.tip(to, from, 2.5);
    }

    pub(super) fn round(&mut self, pen: Pen, at: Spot, r: f64) {
        self.trail(pen, &ring(at, r));
    }

    pub(super) fn grow(&mut self, more: f64) {
        self.high += more;
    }

    pub(super) fn hatch(&mut self, rings: &[Vec<Spot>], (lean, gap): (f64, f64)) {
        let slope = |p: Spot| lean.mul_add(p.x, p.y);
        let points = || rings.iter().flatten().copied();
        let low = points().map(slope).fold(f64::MAX, f64::min);
        let high = points().map(slope).fold(f64::MIN, f64::max);
        let mut at = low + gap / 2.0;
        while at < high {
            let mut cuts: Vec<f64> = Vec::new();
            for ring in rings {
                for (a, b) in ring.iter().zip(ring.iter().skip(1)) {
                    let (from, to) = (slope(*a) - at, slope(*b) - at);
                    if (from > 0.0) != (to > 0.0) {
                        cuts.push((b.x - a.x).mul_add(from / (from - to), a.x));
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for [a, b] in cuts.as_chunks::<2>().0 {
                self.line(
                    Pen::Hatch,
                    spot(*a, lean.mul_add(-a, at)),
                    spot(*b, lean.mul_add(-b, at)),
                );
            }
            at += gap;
        }
    }

    pub(super) fn across(&mut self, (a, b): (f64, f64), (from, y): (f64, f64), text: String) {
        let past = 1.5f64.copysign(y - from);
        for x in [a, b] {
            self.line(Pen::Thin, spot(x, from), spot(x, y + past));
        }
        let narrow = b - a < 6.0;
        let (one, two) = (spot(a, y), spot(b, y));
        if narrow {
            self.line(Pen::Thin, spot(a - 4.0, y), spot(b + 4.0, y));
            self.tip(one, spot(a - 4.0, y), 2.0);
            self.tip(two, spot(b + 4.0, y), 2.0);
        } else {
            self.line(Pen::Thin, one, two);
            self.tip(one, two, 2.0);
            self.tip(two, one, 2.0);
        }
        let middle = f64::midpoint(a, b);
        let places = vec![
            (spot(middle, y - 0.9), Side::Middle),
            (spot(middle, y + 5.0), Side::Middle),
            (spot(b + 4.8, y + 1.2), Side::Left),
            (spot(a - 4.8, y + 1.2), Side::Right),
        ];
        self.word(text, TEXT, places);
    }

    pub(super) fn upright(&mut self, (a, b): (f64, f64), (from, x): (f64, f64), text: String) {
        let past = 1.5f64.copysign(x - from);
        for y in [a, b] {
            self.line(Pen::Thin, spot(from, y), spot(x + past, y));
        }
        let (one, two) = (spot(x, a), spot(x, b));
        if b - a < 6.0 {
            self.line(Pen::Thin, spot(x, a - 4.0), spot(x, b + 4.0));
            self.tip(one, spot(x, a - 4.0), 2.0);
            self.tip(two, spot(x, b + 4.0), 2.0);
        } else {
            self.line(Pen::Thin, one, two);
            self.tip(one, two, 2.0);
            self.tip(two, one, 2.0);
        }
        let middle = f64::midpoint(a, b) + 1.3;
        let places = [middle, a - 1.5, b + 3.9].into_iter().flat_map(|y| {
            [
                (spot(x + 1.4, y), Side::Left),
                (spot(x - 1.4, y), Side::Right),
            ]
        });
        self.word(text, TEXT, places.collect());
    }

    pub(super) fn word(&mut self, text: String, height: f64, places: Vec<(Spot, Side)>) {
        self.words.push(Word {
            text,
            height,
            places,
        });
    }

    fn cost(&self, frame: &Frame, taken: &[Frame]) -> usize {
        let over = taken.iter().filter(|other| frame.meets(other)).count();
        let crossed = self.lines.iter().filter(|(a, b, _)| frame.crossed(*a, *b));
        let tips = self.tips.iter().flat_map(|[a, b, c]| [(a, b), (b, c)]);
        let tips = tips.filter(|(a, b)| frame.crossed(**a, **b)).count();
        let inside = frame.low.x >= 0.0
            && frame.low.y >= 0.0
            && frame.high.x <= self.wide
            && frame.high.y <= self.high;
        4 * over + crossed.count() + tips + if inside { 0 } else { 8 }
    }

    fn seated(&self) -> Vec<Seat<'_>> {
        let mut taken: Vec<Frame> = Vec::new();
        let mut out = Vec::new();
        for word in &self.words {
            let framed = |place: &(Spot, Side)| framed(&word.text, word.height, *place);
            let priced = word.places.iter().map(|place| {
                let frame = framed(place);
                (self.cost(&frame, &taken), *place, frame)
            });
            if let Some((cost, place, frame)) = priced.min_by_key(|(cost, ..)| *cost) {
                taken.push(frame);
                out.push(Seat {
                    word,
                    place,
                    clear: cost == 0,
                });
            }
        }
        out
    }

    #[cfg(test)]
    pub(super) fn crowded(&self) -> Vec<String> {
        let seats = self.seated().into_iter().filter(|seat| !seat.clear);
        seats
            .map(|seat| format!("{} {:?}", seat.word.text, seat.place))
            .collect()
    }

    pub(super) fn drawing(self) -> Drawing {
        let labels = self.seated().into_iter().map(|seat| Label {
            text: seat.word.text.clone(),
            at: seat.place.0,
            side: seat.place.1,
            size: seat.word.height / CAP,
            clear: seat.clear,
        });
        let labels = labels.collect();
        Drawing {
            wide: self.wide,
            high: self.high,
            lines: self.lines,
            tips: self.tips,
            labels,
        }
    }
}
