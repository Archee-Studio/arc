use arc_geom::sheet::{Item, Mark, written};
use arc_syntax::Lines as _;

use super::joined::ringed;
use super::plain;

const SLACK: f64 = 0.05;
const COARSEST: u8 = 18;
const LEAST: f64 = 0.5;
const LETTERS: &str = "abcdefghjkmnprstuvzABCDEFGHJKMNPRSTUVZ";

pub(super) type Edge = [[f64; 2]; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lie {
    Upright,
    Level,
}

impl Lie {
    pub(super) const fn turned(self) -> Self {
        match self {
            Self::Upright => Self::Level,
            Self::Level => Self::Upright,
        }
    }

    const fn seen(self, [x, y]: [f64; 2]) -> (f64, f64) {
        match self {
            Self::Upright => (x, y),
            Self::Level => (y, x),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Axis {
    pub(super) lies: Lie,
    pub(super) at: f64,
}

pub(super) struct Body {
    pub(super) name: String,
    pub(super) numbered: bool,
    pub(super) edges: Vec<Edge>,
    pub(super) axis: Option<Axis>,
    pub(super) home: Option<usize>,
}

struct Wall {
    level: f64,
    low: f64,
    high: f64,
}

struct Fit {
    text: String,
    across: f64,
    seat: Option<(Axis, f64)>,
}

struct Round {
    outer: usize,
    inner: usize,
    axis: Axis,
    across: f64,
    low: f64,
    high: f64,
}

fn walls(edges: &[Edge], lies: Lie) -> Vec<Wall> {
    let level = edges.iter().filter_map(|own| {
        let [(a, from), (b, to)] = own.map(|end| lies.seen(end));
        ((a - b).abs() <= SLACK / 5.0 && (from - to).abs() > SLACK).then(|| Wall {
            level: f64::midpoint(a, b),
            low: from.min(to),
            high: from.max(to),
        })
    });
    level.collect()
}

fn shared(a: &[Wall], b: &[Wall]) -> Vec<Wall> {
    let pairs = a
        .iter()
        .flat_map(|own| b.iter().map(move |other| (own, other)));
    pairs
        .filter(|(a, b)| (a.level - b.level).abs() <= SLACK)
        .map(|(a, b)| Wall {
            level: f64::midpoint(a.level, b.level),
            low: a.low.max(b.low),
            high: a.high.min(b.high),
        })
        .filter(|own| own.high - own.low >= LEAST)
        .collect()
}

pub(super) fn meet(a: &[Edge], b: &[Edge], drawn: &Drawn) -> bool {
    drawn.0.iter().any(|(lies, drawn)| {
        let held = shared(&walls(a, *lies), &walls(b, *lies));
        held.iter().any(|own| !bare(own, drawn).is_empty())
    })
}

pub(super) struct Drawn([(Lie, Vec<Wall>); 2]);

impl Drawn {
    pub(super) fn of(edges: &[Edge]) -> Self {
        Self([Lie::Upright, Lie::Level].map(|lies| (lies, walls(edges, lies))))
    }
}

fn bare(gap: &Wall, drawn: &[Wall]) -> Vec<[f64; 2]> {
    let mut over: Vec<[f64; 2]> = drawn
        .iter()
        .filter(|own| (own.level - gap.level).abs() <= SLACK)
        .filter(|own| own.low <= gap.high && own.high >= gap.low)
        .map(|own| [own.low, own.high])
        .collect();
    over.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out = Vec::new();
    let mut at = gap.low;
    for [low, high] in over {
        if low > at + SLACK {
            out.push([at, low]);
        }
        at = at.max(high);
    }
    if gap.high > at + SLACK {
        out.push([at, gap.high]);
    }
    out
}

fn pierced(gap: &Wall, drawn: &[Wall], beside: &[Wall]) -> bool {
    let left = bare(gap, drawn);
    let [[low, high]] = left.as_slice() else {
        return false;
    };
    let side = |at: f64| {
        beside.iter().any(|own| {
            (own.level - at).abs() <= SLACK
                && own.low <= gap.level + SLACK
                && own.high >= gap.level - SLACK
        })
    };
    *low > gap.low + SLACK && *high < gap.high - SLACK && side(*low) && side(*high)
}

pub(super) fn bridged(a: &[Edge], b: &[Edge], drawn: &Drawn) -> bool {
    let [first, last] = &drawn.0;
    let ways = [(first, &last.1), (last, &first.1)];
    ways.into_iter().any(|((lies, drawn), beside)| {
        let (near, far) = (walls(a, *lies), walls(b, *lies));
        let pairs = near
            .iter()
            .flat_map(|own| far.iter().map(move |other| (own, other)));
        let gaps: Vec<Wall> = pairs
            .filter(|(own, other)| (own.level - other.level).abs() <= SLACK)
            .map(|(own, other)| Wall {
                level: own.level,
                low: own.high.min(other.high),
                high: own.low.max(other.low),
            })
            .filter(|gap| gap.high - gap.low >= LEAST)
            .collect();
        if gaps.len() < 2 {
            return false;
        }
        let crossed: Vec<bool> = gaps.iter().map(|gap| bare(gap, drawn).is_empty()).collect();
        let sides = || gaps.iter().zip(&crossed);
        sides().filter(|(_, whole)| **whole).any(|(gap, _)| {
            sides().any(|(other, whole)| {
                (other.level - gap.level).abs() > LEAST
                    && (other.low - gap.low).abs() <= SLACK
                    && (other.high - gap.high).abs() <= SLACK
                    && (*whole || pierced(other, drawn, beside))
            })
        })
    })
}

impl Axis {
    pub(super) fn along([x0, y0, x1, y1]: [f64; 4]) -> Self {
        if x1 - x0 <= y1 - y0 {
            Self {
                lies: Lie::Upright,
                at: f64::midpoint(x0, x1),
            }
        } else {
            Self {
                lies: Lie::Level,
                at: f64::midpoint(y0, y1),
            }
        }
    }

    pub(super) fn breadth(own: Option<Self>, edges: &[Edge]) -> f64 {
        let Some(axis) = own else {
            return 0.0;
        };
        let spots = edges.iter().flatten();
        let far = spots.map(|end| (axis.lies.seen(*end).0 - axis.at).abs());
        far.fold(0.0, f64::max)
    }
}

impl Body {
    fn reach(&self, axis: Axis, low: f64, high: f64) -> f64 {
        let trim = (high - low) / 4.0;
        let (low, high) = (low + trim, high - trim);
        let far = self.edges.iter().filter_map(|own| {
            let [(a, from), (b, to)] = own.map(|end| axis.lies.seen(end));
            let size = to - from;
            if from.max(to) < low || from.min(to) > high {
                return None;
            }
            if size.abs() <= SLACK {
                return Some((a - axis.at).abs().max((b - axis.at).abs()));
            }
            let at = |spot: f64| {
                let part = ((spot - from) / size).clamp(0.0, 1.0);
                ((b - a).mul_add(part, a) - axis.at).abs()
            };
            Some(at(low).max(at(high)))
        });
        far.fold(0.0, f64::max)
    }

    pub(super) fn area(&self) -> [f64; 4] {
        let start = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let ends = self.edges.iter().flatten();
        ends.fold(start, |[x0, y0, x1, y1], [x, y]| {
            [x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y)]
        })
    }

    pub(super) fn same(&self, other: &Self) -> bool {
        let sides = self.area().into_iter().zip(other.area());
        sides.fold(true, |held, (a, b)| held && (a - b).abs() <= SLACK)
    }

    fn inside(&self, other: &Self) -> bool {
        let ([a0, b0, a1, b1], [c0, d0, c1, d1]) = (self.area(), other.area());
        let within = a0 >= c0 - SLACK && b0 >= d0 - SLACK && a1 <= c1 + SLACK && b1 <= d1 + SLACK;
        let middle = [f64::midpoint(a0, a1), f64::midpoint(b0, b1)];
        self.home.is_some() && self.home == other.home && within && ringed(&other.edges, middle)
    }

    fn covers(&self, axis: Axis, radius: f64, level: f64) -> bool {
        let walls = walls(&self.edges, axis.lies);
        [-radius, radius].iter().all(|side| {
            walls.iter().any(|own| {
                (own.level - axis.at - side).abs() <= SLACK
                    && (own.low - SLACK..=own.high + SLACK).contains(&level)
            })
        })
    }
}

fn agreed(a: &Body, b: &Body) -> Option<Axis> {
    match (a.axis, b.axis) {
        (Some(a), Some(b)) => (a.lies == b.lies && (a.at - b.at).abs() <= SLACK).then_some(a),
        (a, b) => a.or(b),
    }
}

fn rounds(bodies: &[Body]) -> (Vec<Round>, Vec<(usize, usize)>) {
    let (mut around, mut rests) = (Vec::new(), Vec::new());
    for (at, own) in bodies.iter().enumerate() {
        for (to, other) in bodies.iter().enumerate().skip(at + 1) {
            if !(own.numbered || other.numbered) || own.same(other) {
                continue;
            }
            let held = own.inside(other) || other.inside(own);
            let Some(axis) = agreed(own, other) else {
                continue;
            };
            let reach = |body: &Body, wall: &Wall| body.reach(axis, wall.low, wall.high);
            let along = |body: &Body| walls(&body.edges, axis.lies);
            let across = |body: &Body| walls(&body.edges, axis.lies.turned());
            let sides = shared(&along(own), &along(other));
            let meets = sides.iter().filter(|wall| {
                let mirrored = 2.0f64.mul_add(axis.at, -wall.level);
                let radius = (wall.level - axis.at).abs();
                wall.level > axis.at + SLACK
                    && sides
                        .iter()
                        .any(|own| (own.level - mirrored).abs() <= SLACK)
                    && (reach(own, wall) > radius + SLACK) != (reach(other, wall) > radius + SLACK)
            });
            around.extend(meets.map(|wall| {
                let radius = wall.level - axis.at;
                let (outer, inner) = if reach(own, wall) > radius + SLACK {
                    (at, to)
                } else {
                    (to, at)
                };
                Round {
                    outer,
                    inner,
                    axis,
                    across: radius * 2.0,
                    low: wall.low,
                    high: wall.high,
                }
            }));
            if !held && !shared(&across(own), &across(other)).is_empty() {
                rests.push((at, to));
            }
        }
    }
    (around, rests)
}

fn grade(text: &str) -> Option<(&str, &str)> {
    let size = text
        .char_indices()
        .take_while(|(_, own)| LETTERS.contains(*own))
        .count();
    let rest = text.get(size..)?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let after = rest.get(digits..)?;
    let after = after.trim_start_matches(['.', ',']);
    let ends = after
        .chars()
        .next()
        .is_none_or(|own| !own.is_alphanumeric());
    let known = rest
        .get(..digits)
        .and_then(|own| own.parse::<u8>().ok())
        .is_some_and(|own| (1..=COARSEST).contains(&own));
    ((1..=2).contains(&size) && known && ends).then(|| text.split_at(size + digits))
}

fn fitted(text: &str) -> Option<(f64, String)> {
    let text = text.replace("%%c", "\u{2300}").replace("%%C", "\u{2300}");
    let start = text.find(|own: char| own.is_ascii_digit())?;
    let glued = text.get(..start)?.chars().next_back();
    if glued.is_some_and(|own| own.is_ascii_alphabetic()) {
        return None;
    }
    let own = text.get(start..)?;
    let end = own
        .find(|own: char| !own.is_ascii_digit() && own != '.' && own != ',')
        .unwrap_or(own.len());
    let (size, rest) = own.split_at(end);
    let across = size.replace(',', ".").parse().ok()?;
    let (first, rest) = grade(rest.trim_start())?;
    let next = rest.trim_start().strip_prefix('/').map(str::trim_start);
    let second = next.and_then(grade).map(|own| own.0);
    let said = second.map_or_else(|| first.to_owned(), |own| format!("{first}/{own}"));
    Some((across, said))
}

fn seat(points: &[f64], line: Option<[f64; 2]>, turn: f64) -> Option<(Axis, f64)> {
    let [ax, ay, bx, by] = *points.first_chunk::<4>()?;
    let [x, y] = line?;
    let turn = turn.rem_euclid(180.0);
    if turn.min(180.0 - turn) <= SLACK {
        let at = f64::midpoint(ax, bx);
        Some((
            Axis {
                lies: Lie::Upright,
                at,
            },
            y,
        ))
    } else if (turn - 90.0).abs() <= SLACK {
        let at = f64::midpoint(ay, by);
        Some((
            Axis {
                lies: Lie::Level,
                at,
            },
            x,
        ))
    } else {
        None
    }
}

fn fits(items: &[Item]) -> Vec<Fit> {
    let own = items.iter().filter_map(|item| match &item.mark {
        Mark::Dimension {
            text: Some(text),
            measurement,
            gauge,
            ..
        } => {
            let (across, text) = fitted(&written(text, *measurement))?;
            let gauge = gauge.as_ref()?;
            Some(Fit {
                text,
                across,
                seat: seat(&gauge.points, gauge.line, gauge.turn),
            })
        }
        Mark::Text(own) => {
            let (across, text) = fitted(&written(&own.text, None))?;
            Some(Fit {
                text,
                across,
                seat: None,
            })
        }
        _ => None,
    });
    own.collect()
}

fn fit_of<'a>(own: &Round, fits: &'a [Fit], all: &[Round]) -> Option<&'a Fit> {
    let alike = |fit: &&Fit| (fit.across - own.across).abs() <= SLACK;
    let seated = fits.iter().filter(alike).find(|fit| {
        fit.seat.is_some_and(|(axis, level)| {
            axis.lies == own.axis.lies
                && (axis.at - own.axis.at).abs() <= SLACK
                && (own.low..=own.high).contains(&level)
        })
    });
    seated.or_else(|| {
        let rivals = all
            .iter()
            .filter(|other| (other.across - own.across).abs() <= SLACK);
        let only = rivals.count() == 1;
        let mut loose = fits.iter().filter(alike).filter(|fit| fit.seat.is_none());
        let first = loose.next().filter(|_| only)?;
        loose.all(|fit| fit.text == first.text).then_some(first)
    })
}

pub(super) fn told(out: &mut String, bodies: &[Body], items: &[Item]) {
    let (around, rests) = rounds(bodies);
    let fits = fits(items);
    let name = |at: usize| bodies.get(at).map_or("", |own| own.name.as_str());
    let mut said: Vec<String> = Vec::new();
    let mut put = |line: String| {
        if !said.contains(&line) {
            said.push(line);
        }
    };
    for own in &around {
        let fit = fit_of(own, &fits, &around);
        let fit = fit.map_or_else(String::new, |fit| format!(", fit {}", fit.text));
        put(format!(
            "{} is around {}, diameter {}{fit}",
            name(own.outer),
            name(own.inner),
            plain(own.across)
        ));
    }
    for (at, own) in bodies.iter().enumerate() {
        let held = bodies.iter().enumerate();
        for (to, other) in
            held.filter(|(to, other)| at != *to && own.inside(other) && !own.same(other))
        {
            if around.iter().any(|round| {
                let pair = [round.outer, round.inner];
                pair.contains(&at) && pair.contains(&to)
            }) {
                continue;
            }
            put(format!(
                "{} lies inside the outline of {}",
                own.name, other.name
            ));
        }
    }
    for (a, b) in rests {
        put(format!("{} rests against {}", name(a), name(b)));
    }
    for fit in &fits {
        let Some((axis, level)) = fit.seat else {
            continue;
        };
        let radius = fit.across / 2.0;
        let met = around
            .iter()
            .any(|own| fit_of(own, std::slice::from_ref(fit), &around).is_some());
        let held = bodies.iter().filter(|own| own.covers(axis, radius, level));
        for own in held.filter(|_| !met) {
            let side = if own.reach(axis, level - SLACK, level + SLACK) <= radius + SLACK {
                "outside"
            } else {
                "inside"
            };
            put(format!(
                "{} has the {side} diameter {} marked {}",
                own.name,
                plain(fit.across),
                fit.text
            ));
        }
    }
    if said.is_empty() {
        return;
    }
    out.line(format_args!(
        "how the numbered parts meet, from the edges they share, {}:",
        said.len()
    ));
    for line in said {
        out.line(format_args!(" {line}"));
    }
}

#[cfg(test)]
#[path = "mate.test.rs"]
mod tests;
