use super::super::super::{Item, Lettering, Mark};
use super::super::flat::{At, centre, half_turn, near, spots, wide};
use super::super::{CORNER, Gauge, Refusal, apart};

const SLACK: f64 = 2e-3;
const TINY: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub(super) struct Fan {
    pub(super) apex: At,
    pub(super) reach: f64,
    pub(super) from: f64,
    pub(super) sweep: f64,
    pub(super) feet: [Option<f64>; 2],
}

pub(super) fn round(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

fn crossing((a, b): (At, At), (c, d): (At, At)) -> Result<At, Refusal> {
    let (u, v) = (apart(a, b)?, apart(c, d)?);
    let turn = u.dot(At::new(v.y, -v.x));
    if turn.abs() < 1e-7 {
        return Err(Refusal::Short);
    }
    let by = c - a;
    Ok(a + u * (by.dot(At::new(v.y, -v.x)) / turn))
}

impl Fan {
    pub(super) fn of(gauge: &Gauge, kind: u8) -> Result<Self, Refusal> {
        let spots: Vec<At> = gauge
            .points
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(At::of)
            .collect();
        let line = At::of(gauge.line.ok_or(Refusal::Kind)?);
        let (apex, rays) = match *spots.as_slice() {
            [a, b, apex] if kind == CORNER => {
                let ray = |at: At| Ok((apart(apex, at)?, [at, at]));
                (apex, vec![ray(a)?, ray(b)?])
            }
            [a, b, c, d] if kind != CORNER => {
                let apex = crossing((a, b), (c, d))?;
                let (u, v) = (apart(a, b)?, apart(c, d)?);
                let back = |way: At| way * -1.0;
                (
                    apex,
                    vec![
                        (u, [a, b]),
                        (v, [c, d]),
                        (back(u), [a, b]),
                        (back(v), [c, d]),
                    ],
                )
            }
            _ => return Err(Refusal::Kind),
        };
        let reach = (line - apex).long();
        if reach <= TINY {
            return Err(Refusal::Short);
        }
        let at = (line - apex).degrees();
        let after = |way: At| round(way.degrees() - at);
        let end = rays.iter().min_by(|a, b| after(a.0).total_cmp(&after(b.0)));
        let start = rays
            .iter()
            .min_by(|a, b| round(-after(a.0)).total_cmp(&round(-after(b.0))));
        let (start, end) = start.zip(end).ok_or(Refusal::Kind)?;
        let from = start.0.degrees();
        let sweep = round(end.0.degrees() - from);
        if sweep <= 1e-6 {
            return Err(Refusal::Short);
        }
        let foot = |(way, ends): &(At, [At; 2])| {
            let [p, q] = ends.map(|own| (own - apex).dot(*way));
            let (low, high) = (p.min(q), p.max(q));
            if reach > high {
                Some(high)
            } else if reach < low {
                Some(low)
            } else {
                None
            }
        };
        Ok(Self {
            apex,
            reach,
            from,
            sweep,
            feet: [foot(start), foot(end)],
        })
    }

    pub(super) fn tip(&self, side: usize) -> f64 {
        if side == 0 {
            self.from
        } else {
            self.from + self.sweep
        }
    }

    pub(super) fn at(&self, turn: f64, reach: f64) -> At {
        self.apex + At::turned(turn) * reach
    }

    pub(super) fn long(&self, turn: f64) -> f64 {
        turn.to_radians() * self.reach
    }

    pub(super) fn turned(&self, long: f64) -> f64 {
        (long / self.reach).to_degrees()
    }

    pub(super) fn along(&self, at: At) -> f64 {
        let own = round((at - self.apex).degrees() - self.from);
        if own > self.sweep / 2.0 + 180.0 {
            own - 360.0
        } else {
            own
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Hold {
    Tip { side: usize, by: f64 },
    Words { by: f64, grow: f64 },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Part {
    Arc([Hold; 2]),
    Ext {
        side: usize,
        foot: f64,
        over: f64,
        back: bool,
    },
    Head(usize),
    Spot(usize),
    Line,
    Words,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Words {
    pub(super) mid: At,
    pub(super) turn: f64,
    pub(super) wide: f64,
    pub(super) tall: f64,
    pub(super) along: f64,
    pub(super) off: f64,
    pub(super) aligned: bool,
}

pub(super) struct Read {
    pub(super) fan: Fan,
    pub(super) parts: Vec<Part>,
    pub(super) words: Option<Words>,
    pub(super) slack: f64,
}

impl Words {
    fn of(text: &Lettering, fan: &Fan) -> Self {
        let mid = centre(text);
        let by = mid - fan.apex;
        Self {
            mid,
            turn: text.rotation,
            wide: wide(text),
            tall: text.height,
            along: fan.along(mid),
            off: by.long() - fan.reach,
            aligned: half_turn(text.rotation - by.degrees() + 90.0).abs() < 0.5,
        }
    }
}

impl Read {
    pub(super) fn of(kind: u8, gauge: &Gauge, items: &[Item]) -> Result<Self, Refusal> {
        let fan = Fan::of(gauge, kind)?;
        let mut spoken = items.iter().filter_map(|item| match &item.mark {
            Mark::Text(own) if !own.text.trim().is_empty() => Some(own),
            _ => None,
        });
        let words = spoken.next().map(|own| Words::of(own, &fan));
        if spoken.next().is_some() {
            return Err(Refusal::Parts);
        }
        let mut out = Self {
            fan,
            parts: Vec::with_capacity(items.len()),
            words,
            slack: SLACK * words.map_or(1.0, |own| own.tall).max(1e-3),
        };
        for item in items {
            let part = out.part(gauge, &item.mark)?;
            out.parts.push(part);
        }
        Ok(out)
    }

    fn tipped(&self, at: At) -> Option<usize> {
        [0, 1].into_iter().find(|side| {
            let tip = self.fan.at(self.fan.tip(*side), self.fan.reach);
            (tip - at).long() <= self.slack
        })
    }

    fn hold(&self, turn: f64) -> Hold {
        let ends = [turn, turn - self.fan.sweep].map(|own| self.fan.long(own));
        let side = usize::from(ends[1].abs() < ends[0].abs());
        let by = if side == 0 { ends[0] } else { ends[1] };
        if let Some(words) = &self.words {
            let gap = self.fan.long(turn - words.along);
            let inline = words.off.abs() <= words.tall / 2.0;
            let half = words.wide.max(words.tall) / 2.0 + 2.0 * words.tall;
            if inline && gap.abs() <= half && gap.abs() < by.abs() {
                return Hold::Words {
                    by: gap,
                    grow: gap.signum(),
                };
            }
        }
        Hold::Tip { side, by }
    }

    fn ext(&self, p: At, q: At) -> Option<Part> {
        [0, 1].into_iter().find_map(|side| {
            let way = At::turned(self.fan.tip(side));
            let split = |at: At| {
                let by = at - self.fan.apex;
                (by.dot(way), by.dot(way.left()))
            };
            let ((a, x), (b, y)) = (split(p), split(q));
            let foot = (*self.fan.feet.get(side)?)?;
            if !near(x, 0.0, self.slack) || !near(y, 0.0, self.slack) {
                return None;
            }
            let reach = self.fan.reach;
            let sign = (reach - foot).signum();
            let back = (a - foot).abs() + (b - reach).abs() > (b - foot).abs() + (a - reach).abs();
            let (start, end) = if back { (b, a) } else { (a, b) };
            Some(Part::Ext {
                side,
                foot: (start - foot) * sign,
                over: (end - reach) * sign,
                back,
            })
        })
    }

    fn part(&self, gauge: &Gauge, mark: &Mark) -> Result<Part, Refusal> {
        match mark {
            Mark::Text(own) => {
                return Ok(if own.text.trim().is_empty() {
                    Part::Line
                } else {
                    Part::Words
                });
            }
            Mark::Arc {
                centre,
                radius,
                angles: [from, to],
            } if (At::of(*centre) - self.fan.apex).long() <= self.slack
                && near(*radius, self.fan.reach, self.slack) =>
            {
                let start = self.fan.along(self.fan.at(*from, 1.0));
                let end = start + round(to - from);
                return Ok(Part::Arc([self.hold(start), self.hold(end)]));
            }
            Mark::Line([ax, ay, bx, by]) => {
                let (p, q) = (At::new(*ax, *ay), At::new(*bx, *by));
                if let Some(side) = self.tipped(p).or_else(|| self.tipped(q))
                    && self.ext(p, q).is_none()
                {
                    return Ok(Part::Head(side));
                }
                return self.ext(p, q).ok_or(Refusal::Parts);
            }
            Mark::Point(at) => {
                let at = At::of(*at);
                let line = gauge.line.unwrap_or_default();
                let known = gauge.points.as_chunks::<2>().0.iter().chain([&line]);
                let mut known = known.map(|own| (At::of(*own) - at).long() <= self.slack);
                return known
                    .position(|own| own)
                    .map(Part::Spot)
                    .ok_or(Refusal::Parts);
            }
            _ => {}
        }
        spots(mark)
            .iter()
            .find_map(|own| self.tipped(*own))
            .map(Part::Head)
            .ok_or(Refusal::Parts)
    }
}
