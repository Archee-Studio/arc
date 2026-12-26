use super::super::super::{Item, Lettering, Mark};
use super::super::flat::{At, centre, half_turn, near, spots, wide};
use super::super::{DIAMETER, Gauge, Refusal, apart};

const SLACK: f64 = 2e-3;
const FAR: f64 = 3.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Axis {
    pub(super) a: At,
    pub(super) b: At,
    pub(super) way: At,
    pub(super) long: f64,
    pub(super) centre: At,
}

impl Axis {
    pub(super) fn of(gauge: &Gauge, kind: u8) -> Result<Self, Refusal> {
        let (a, b) = gauge.pair().ok_or(Refusal::Kind)?;
        let way = apart(a, b)?;
        let centre = if kind == DIAMETER { (a + b) * 0.5 } else { a };
        Ok(Self {
            a,
            b,
            way,
            long: (b - a).long(),
            centre,
        })
    }

    pub(super) const fn tip(&self, side: usize) -> At {
        if side == 0 { self.a } else { self.b }
    }

    pub(super) fn split(&self, at: At) -> (f64, f64) {
        let by = at - self.a;
        (by.dot(self.way), by.dot(self.way.left()))
    }

    pub(super) fn at(&self, along: f64, off: f64) -> At {
        self.a + self.way * along + self.way.left() * off
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Hold {
    Tip { side: usize, along: f64, off: f64 },
    Centre(At),
    Words { along: f64, up: f64, grow: f64 },
    Gap { by: f64, grow: f64 },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Part {
    Line([Hold; 2]),
    Head(usize),
    Spot(At, Hold),
    Words,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Words {
    pub(super) mid: At,
    pub(super) turn: f64,
    pub(super) wide: f64,
    pub(super) tall: f64,
    pub(super) aligned: bool,
}

impl Words {
    fn of(text: &Lettering, axis: &Axis) -> Self {
        Self {
            mid: centre(text),
            turn: text.rotation,
            wide: wide(text),
            tall: text.height,
            aligned: half_turn(text.rotation - axis.way.degrees()).abs() < 0.5,
        }
    }

    pub(super) fn split(&self, at: At) -> (f64, f64) {
        let way = At::turned(self.turn);
        let by = at - self.mid;
        (by.dot(way), by.dot(way.left()))
    }

    fn near(&self, at: At, reach: f64) -> bool {
        let (along, up) = self.split(at);
        along.abs() <= reach.mul_add(self.tall, self.wide / 2.0) && up.abs() <= 2.0 * self.tall
    }
}

pub(super) enum Pin {
    Knee(At),
    Own,
    Free,
}

pub(super) struct Read {
    pub(super) axis: Axis,
    pub(super) slack: f64,
    pub(super) words: Option<Words>,
    pub(super) knee: Option<At>,
    pub(super) pin: Pin,
    pub(super) parts: Vec<Part>,
    tips: Vec<usize>,
    tails: Vec<(usize, At)>,
    landing: Option<(At, At)>,
}

type Ends = (At, At);

fn ends(mark: &Mark) -> Option<Ends> {
    match mark {
        Mark::Line([ax, ay, bx, by]) => Some((At::new(*ax, *ay), At::new(*bx, *by))),
        _ => None,
    }
}

fn signed(value: f64, slack: f64) -> f64 {
    if value.abs() <= slack {
        0.0
    } else {
        value.signum()
    }
}

impl Read {
    pub(super) fn of(kind: u8, gauge: &Gauge, items: &[Item]) -> Result<Self, Refusal> {
        let axis = Axis::of(gauge, kind)?;
        let mut spoken = items.iter().filter_map(|item| match &item.mark {
            Mark::Text(own) if !own.text.trim().is_empty() => Some(own),
            _ => None,
        });
        let text = spoken.next();
        if spoken.next().is_some() {
            return Err(Refusal::Parts);
        }
        let words = text.map(|own| Words::of(own, &axis));
        let mut out = Self {
            axis,
            slack: SLACK * words.map_or(1.0, |own| own.tall).max(1e-3),
            words,
            knee: None,
            pin: Pin::Free,
            parts: Vec::with_capacity(items.len()),
            tips: if kind == DIAMETER {
                vec![0, 1]
            } else {
                vec![1]
            },
            tails: Vec::new(),
            landing: None,
        };
        for item in items {
            out.tail(&item.mark);
        }
        let lines: Vec<Ends> = items.iter().filter_map(|item| ends(&item.mark)).collect();
        out.landing = lines.iter().copied().find(|own| out.lands(*own));
        out.settle(&lines);
        for item in items {
            let part = out.part(&item.mark, &lines)?;
            out.parts.push(part);
        }
        Ok(out)
    }

    fn meets(&self, a: At, b: At) -> bool {
        (a - b).long() <= self.slack
    }

    fn tipped(&self, at: At) -> Option<usize> {
        let own = |side: &usize| self.meets(at, self.axis.tip(*side));
        self.tips.iter().copied().find(own)
    }

    fn tail(&mut self, mark: &Mark) {
        if ends(mark).is_some() {
            return;
        }
        if let Mark::Insert(placed) = mark {
            let tip = At::of(placed.at);
            if let Some(side) = self.tipped(tip) {
                let way = At::turned(placed.rotation);
                self.tails.push((side, tip - way * placed.scale[0]));
            }
            return;
        }
        let points = spots(mark);
        let Some(side) = points.iter().find_map(|own| self.tipped(*own)) else {
            return;
        };
        let tip = self.axis.tip(side);
        let mut far: Vec<At> = Vec::new();
        for own in points {
            if !self.meets(own, tip) && !far.iter().any(|held| self.meets(own, *held)) {
                far.push(own);
            }
        }
        if let [one, two] = *far.as_slice() {
            self.tails.push((side, (one + two) * 0.5));
        }
    }

    fn on(&self, at: At) -> bool {
        self.axis.split(at).1.abs() <= self.slack
    }

    fn lands(&self, (p, q): Ends) -> bool {
        let Some(words) = &self.words else {
            return false;
        };
        let level = near(words.split(p).1, words.split(q).1, self.slack);
        let close = words.near(p, 1.0) || words.near(q, 1.0);
        let along = self.on(p) && self.on(q);
        let tipped = self.tipped(p).or_else(|| self.tipped(q)).is_some();
        level && close && words.near(p, FAR) && words.near(q, FAR) && !along && !tipped
    }

    fn settle(&mut self, lines: &[Ends]) {
        let Some(words) = self.words else {
            return;
        };
        if let Some((p, q)) = self.landing {
            let led = |at: At| {
                lines.iter().any(|(a, b)| {
                    let own = self.meets(*a, p) && self.meets(*b, q);
                    !own && (self.meets(*a, at) || self.meets(*b, at))
                })
            };
            let knee = if led(q) && !led(p) { q } else { p };
            self.knee = Some(knee);
            if self.on(knee) {
                self.pin = Pin::Knee(knee);
            }
            return;
        }
        let off = self.axis.split(words.mid).1.abs();
        let reach = if words.aligned { 2.0 } else { 0.5 };
        if off <= reach * words.tall {
            self.pin = Pin::Own;
        }
    }

    fn crossed(&self, (p, q): Ends, lines: &[Ends]) -> bool {
        let centred = |own: &Ends| self.meets((own.0 + own.1) * 0.5, self.axis.centre);
        let level = |own: &Ends| near(own.0.y, own.1.y, self.slack);
        let steep = |own: &Ends| near(own.0.x, own.1.x, self.slack);
        let long = |own: &Ends| (own.1 - own.0).long();
        let line = (p, q);
        centred(&line)
            && (level(&line) || steep(&line))
            && lines.iter().any(|own| {
                centred(own)
                    && near(long(own), long(&line), self.slack)
                    && (level(own) && steep(&line) || steep(own) && level(&line))
            })
    }

    fn twin(&self, (p, q): Ends, lines: &[Ends]) -> bool {
        let Some((tip, far)) = self
            .tipped(p)
            .map(|_| (p, q))
            .or_else(|| self.tipped(q).map(|_| (q, p)))
        else {
            return false;
        };
        let (along, off) = self.axis.split(far);
        let other = self.axis.at(along, -off);
        off.abs() > self.slack
            && lines.iter().any(|(a, b)| {
                self.meets(*a, tip) && self.meets(*b, other)
                    || self.meets(*b, tip) && self.meets(*a, other)
            })
    }

    fn held(&self, side: usize, at: At) -> Hold {
        let by = at - self.axis.tip(side);
        Hold::Tip {
            side,
            along: by.dot(self.axis.way),
            off: by.dot(self.axis.way.left()),
        }
    }

    fn nearest(&self, at: At) -> Hold {
        let far = |side: usize| (at - self.axis.tip(side)).long();
        self.held(usize::from(far(1) <= far(0)), at)
    }

    fn known(&self, at: At) -> Option<Hold> {
        let ends = [1, 0].into_iter();
        ends.map(|side| (side, self.axis.tip(side)))
            .chain(self.tails.iter().copied())
            .find(|(_, own)| self.meets(at, *own))
            .map(|(side, _)| self.held(side, at))
            .or_else(|| {
                self.meets(at, self.axis.centre)
                    .then_some(Hold::Centre(At::new(0.0, 0.0)))
            })
    }

    fn worded(&self, at: At, (p, q): Ends) -> Option<Hold> {
        let words = self.words.as_ref()?;
        let (by, up) = words.split(at);
        if let Some((from, to)) = self.landing {
            return (self.meets(at, from) || self.meets(at, to)).then(|| Hold::Words {
                along: by,
                up,
                grow: signed(by, self.slack),
            });
        }
        if !words.near(at, 1.0) {
            return None;
        }
        if self.on(p) && self.on(q) {
            let by = (at - words.mid).dot(self.axis.way);
            let grow = signed(by, self.slack);
            return Some(Hold::Gap { by, grow });
        }
        Some(Hold::Words {
            along: by,
            up,
            grow: signed(by, words.wide / 4.0),
        })
    }

    fn line(&self, (p, q): Ends, lines: &[Ends]) -> Result<Part, Refusal> {
        let centred = |at: At| Hold::Centre(at - self.axis.centre);
        if self.crossed((p, q), lines) {
            return Ok(Part::Line([centred(p), centred(q)]));
        }
        if self.twin((p, q), lines) {
            let side = self.tipped(p).or_else(|| self.tipped(q)).unwrap_or(1);
            return Ok(Part::Line([self.held(side, p), self.held(side, q)]));
        }
        let along = self.on(p) && self.on(q);
        let sure = |at: At| self.known(at).or_else(|| self.worded(at, (p, q)));
        match (sure(p), sure(q)) {
            (Some(a), Some(b)) => Ok(Part::Line([a, b])),
            (a, b) if along => Ok(Part::Line([
                a.unwrap_or_else(|| self.nearest(p)),
                b.unwrap_or_else(|| self.nearest(q)),
            ])),
            _ => Err(Refusal::Parts),
        }
    }

    fn part(&self, mark: &Mark, lines: &[Ends]) -> Result<Part, Refusal> {
        if let Some(line) = ends(mark) {
            return self.line(line, lines);
        }
        match mark {
            Mark::Text(_) => Ok(Part::Words),
            Mark::Point(at) => {
                let at = At::of(*at);
                self.known(at)
                    .map(|own| Part::Spot(at, own))
                    .ok_or(Refusal::Parts)
            }
            _ => spots(mark)
                .iter()
                .find_map(|own| self.tipped(*own))
                .map(Part::Head)
                .ok_or(Refusal::Parts),
        }
    }
}
