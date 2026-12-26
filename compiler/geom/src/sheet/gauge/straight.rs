mod read;

use super::super::{Item, Lettering};
use super::flat::{At, half_turn, near, wide};
use super::{ALIGNED, Ask, Gauge, Move, Redrawn, Refusal, apart};
use read::{Part, Read, Words};

#[derive(Clone, Copy, Debug)]
struct Axis {
    root: At,
    way: At,
    long: f64,
}

impl Axis {
    fn of(gauge: &Gauge, kind: u8) -> Result<Self, Refusal> {
        let (a, b) = gauge.pair().ok_or(Refusal::Kind)?;
        let line = At::of(gauge.line.ok_or(Refusal::Kind)?);
        let way = if kind == ALIGNED {
            apart(a, b)?
        } else {
            At::turned(gauge.turn)
        };
        let on = |p: At| line + way * (p - line).dot(way);
        let (from, to) = (on(a), on(b));
        let way = apart(from, to)?;
        Ok(Self {
            root: from,
            way,
            long: (to - from).long(),
        })
    }

    fn split(&self, at: At) -> (f64, f64) {
        let by = at - self.root;
        (by.dot(self.way), by.dot(self.way.left()))
    }

    fn at(&self, along: f64, off: f64) -> At {
        self.root + self.way * along + self.way.left() * off
    }

    const fn tip(&self, side: usize) -> f64 {
        if side == 0 { 0.0 } else { self.long }
    }
}

pub(super) fn asked(old: &Gauge, kind: u8, ask: &Ask) -> Result<Gauge, Refusal> {
    let was = Axis::of(old, kind)?;
    let (a, b) = old.pair().ok_or(Refusal::Kind)?;
    let (from, to) = (ask.from.map_or(a, At::of), ask.to.map_or(b, At::of));
    let mut new = old.clone();
    new.points = [from.pair(), to.pair()].concat();
    let line = match (ask.line, kind) {
        (Some(line), _) => At::of(line),
        (None, ALIGNED) => {
            let (_, off) = was.split(a);
            from + apart(from, to)?.left() * -off
        }
        (None, _) => was.root,
    };
    new.line = Some(line.pair());
    let axis = Axis::of(&new, kind)?;
    let (along, _) = was.split(At::of(old.line.unwrap_or_default()));
    let held = if near(along, 0.0, was.long / 2.0) {
        0.0
    } else {
        axis.long
    };
    new.line = Some(axis.at(held, 0.0).pair());
    Ok(new)
}

struct Line {
    inner: bool,
    insets: [f64; 2],
    tails: [Option<(f64, f64)>; 2],
    gap: Option<f64>,
    plain_out: bool,
}

impl Line {
    fn of(read: &Read<'_>, words: Option<&Words>) -> Self {
        let long = read.axis.long;
        let slack = read.slack;
        let all = read.along();
        let inside = |&&(from, to): &&(f64, f64)| to > slack && from < long - slack;
        let inner: Vec<_> = all.iter().filter(inside).copied().collect();
        let first = inner.iter().map(|own| own.0).fold(f64::INFINITY, f64::min);
        let last = inner
            .iter()
            .map(|own| own.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let inset = |side: usize, seen: f64| {
            let head = read.heads.get(side).copied().flatten().unwrap_or_default();
            if seen >= -slack && seen <= head.long + slack && !head.out && !inner.is_empty() {
                seen.max(0.0)
            } else if head.points && head.filled {
                head.long
            } else {
                0.0
            }
        };
        let tail = |side: usize| {
            let own = all.iter().filter(|own| !inside(own)).map(|own| {
                if side == 0 {
                    (-own.1, -own.0)
                } else {
                    (own.0 - long, own.1 - long)
                }
            });
            own.filter(|own| own.0 >= -slack)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let along = words.map(|own| read.axis.split(own.mid).0);
        let ends = all.iter().flat_map(|own| [own.0, own.1]);
        let hole = along.and_then(|mid| {
            let left = all.iter().map(|own| own.1).filter(|end| *end < mid);
            let right = all.iter().map(|own| own.0).filter(|end| *end > mid);
            let covered = all.iter().any(|own| own.0 <= mid && own.1 >= mid);
            let (left, right) = (left.max_by(f64::total_cmp)?, right.min_by(f64::total_cmp)?);
            (!covered && left > slack && right < long - slack)
                .then(|| (mid - left).min(right - mid))
        });
        let beside = || {
            words
                .zip(along)
                .filter(|(own, _)| own.inline(&read.axis))
                .and_then(|(own, mid)| {
                    let half = if own.crosses {
                        own.tall / 2.0
                    } else {
                        own.wide / 2.0
                    };
                    ends.map(|end| (end - mid).abs())
                        .filter(|far| *far > slack && *far < half.mul_add(2.0, own.tall))
                        .min_by(f64::total_cmp)
                })
        };
        let gap = hole.or_else(beside);
        let out = along.is_some_and(|mid| mid < 0.0 || mid > long);
        let under = out
            && along.is_some_and(|mid| {
                all.iter()
                    .any(|own| own.0 <= mid + slack && own.1 >= mid - slack)
            });
        let near_tail = |side: usize| {
            let head = read.heads.get(side).copied().flatten().unwrap_or_default();
            tail(side).is_some_and(|own| own.1 <= 2.0f64.mul_add(head.long, slack))
        };
        let side = usize::from(along.is_some_and(|mid| mid > long / 2.0));
        Self {
            inner: !inner.is_empty(),
            insets: [inset(0, first), inset(1, long - last)],
            tails: [tail(0), tail(1)],
            gap,
            plain_out: out && gap.is_none() && (!under || near_tail(side)),
        }
    }
}

struct Laid {
    mid: f64,
    out: bool,
    half: f64,
    inline: bool,
    changed: bool,
}

fn drawn(line: &Line, read: &Read<'_>, laid: &Laid, long: f64) -> Vec<(f64, f64)> {
    let slack = read.slack;
    let heads = [0, 1].map(|side: usize| {
        let own = read.heads.get(side).copied().flatten();
        own.filter(|own| own.points).unwrap_or_default()
    });
    let mut out = Vec::new();
    if line.inner || !laid.out {
        let [from, to] = if laid.out { [0.0, 0.0] } else { line.insets };
        out.push((from, long - to));
    }
    let beyond = [-laid.mid, laid.mid - long];
    for side in [0, 1_usize] {
        let head = heads.get(side).copied().unwrap_or_default();
        let start = if head.filled { head.long } else { 0.0 };
        let held = line.tails.get(side).copied().flatten();
        let near_head = |own: &(f64, f64)| own.1 <= 2.0f64.mul_add(head.long, slack);
        let mut tail = held
            .filter(|own| !laid.changed && (line.plain_out || near_head(own)))
            .or_else(|| laid.out.then_some((start, 2.0 * head.long)));
        let far = beyond.get(side).copied().unwrap_or_default();
        if far > 0.0 && !line.plain_out {
            let reach = if laid.inline {
                far - laid.half
            } else {
                far + laid.half
            };
            let from = tail.map_or(0.0, |own| own.0);
            let to = tail.map_or(reach, |own| own.1.max(reach));
            tail = Some((from, to));
        }
        if let Some((from, to)) = tail {
            out.push(if side == 0 {
                (-to, -from)
            } else {
                (long + from, long + to)
            });
        }
    }
    if laid.inline {
        let (from, to) = (laid.mid - laid.half, laid.mid + laid.half);
        out = out
            .into_iter()
            .flat_map(|(a, b)| [(a, b.min(from)), (a.max(to), b)])
            .collect();
    }
    out.retain(|(from, to)| to - from > slack);
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

pub(super) fn redraw(
    kind: u8,
    (old, new): (&Gauge, &Gauge),
    items: &[Item],
    ask: &Ask,
    said: Option<&Lettering>,
) -> Result<Redrawn, Refusal> {
    let read = Read::of(kind, old, items)?;
    let axis = Axis::of(new, kind)?;
    let (a, b) = new.pair().ok_or(Refusal::Kind)?;
    let feet = [axis.split(a).1, axis.split(b).1];
    let same_way = ask
        .sweep
        .map_or_else(|| read.axis.way.dot(axis.way) > 0.0, |own| !own.flips);
    let words = read.words.map(|own| Words::of(own, &read.axis));
    let line = Line::of(&read, words.as_ref());
    let head = read
        .heads
        .iter()
        .flatten()
        .filter(|own| own.points)
        .map(|own| own.long)
        .fold(0.0, f64::max);
    let was_out = read.heads.iter().flatten().any(|own| own.points && own.out);
    let resized = !near(axis.long, read.axis.long, read.slack);
    let (old_wide, new_wide) = (
        words.as_ref().map_or(0.0, |own| own.wide),
        said.or(read.words).map_or(0.0, wide),
    );
    let slim = words.as_ref().is_some_and(|own| own.crosses);
    let half = match (&line.gap, &words) {
        (Some(gap), Some(own)) if !slim && own.wide > 0.0 => gap + (new_wide - old_wide) / 2.0,
        (Some(gap), _) => *gap,
        (None, Some(own)) if slim => own.tall * 0.9,
        (None, Some(own)) => own.tall.mul_add(0.3, new_wide / 2.0),
        (None, None) => 0.0,
    };
    let mut laid = Laid {
        mid: axis.long / 2.0,
        out: was_out,
        half,
        inline: false,
        changed: false,
    };
    if resized {
        let room = 2.0 * head;
        let tight = |long: f64| long < room - read.slack;
        if !was_out && tight(axis.long) && !tight(read.axis.long) {
            laid.out = true;
        } else if was_out && axis.long >= 2.0f64.mul_add(half, room) {
            laid.out = false;
        }
        laid.changed = laid.out != was_out;
    }
    let mut spot = None;
    if let (Some(own), Some(text)) = (&words, read.words) {
        let (mid, _) = read.axis.split(own.mid);
        let aside = 2.0f64.mul_add(head, read.axis.long) + line.gap.unwrap_or(half);
        let inline = own.inline(&read.axis);
        let turned = !near(axis.way.dot(read.axis.way).abs(), 1.0, 1e-9);
        if inline && !own.level && !own.crosses && turned {
            return Err(Refusal::Parts);
        }
        let turn = if own.level {
            let flat = half_turn(axis.way.degrees());
            let over = (own.turn - half_turn(read.axis.way.degrees())).rem_euclid(360.0);
            if near(over, 180.0, 1.0) {
                flat + 180.0
            } else {
                flat
            }
        } else {
            own.turn
        };
        let old_up = At::turned(own.turn).left();
        let new_up = At::turned(turn).left();
        let lift = if own.level {
            own.off(&read.axis) * read.axis.way.left().dot(old_up).signum()
        } else {
            own.off(&read.axis)
        };
        let off = if own.level {
            lift * axis.way.left().dot(new_up).signum()
        } else if read.axis.way.dot(axis.way) > 0.0 {
            lift
        } else {
            -lift
        };
        let to = if let Some(place) = ask.words {
            let by = At::of(place) - At::of(text.at);
            own.mid + by
        } else {
            let cramped = 2.0 * half > axis.long - if laid.out { 0.0 } else { 2.0 * head };
            let home = near(mid, read.axis.long / 2.0, 2.0 * read.slack)
                || near(mid, aside, 2.0 * read.slack);
            let along = if home && inline && cramped && (resized || said.is_some()) {
                2.0f64.mul_add(head, axis.long) + half
            } else if home && (resized || said.is_some()) {
                axis.long / 2.0
            } else if mid < 0.0 {
                mid
            } else if mid > read.axis.long {
                mid - read.axis.long + axis.long
            } else {
                mid / read.axis.long * axis.long
            };
            axis.at(along, off)
        };
        let (along, off) = axis.split(to);
        laid.mid = along;
        let kept = near(off.abs(), own.off(&read.axis).abs(), read.slack);
        laid.inline = if kept {
            line.gap.is_some()
        } else {
            off.abs() <= own.tall / 2.0
        };
        spot = Some((own.mid, to, turn - own.turn));
    }
    let still = !resized
        && !laid.changed
        && near(new_wide, old_wide, 1e-9)
        && spot.is_none_or(|(from, to, _)| {
            let ((a, c), (b, d)) = (read.axis.split(from), axis.split(to));
            near(a, b, read.slack) && near(c.abs(), d.abs(), read.slack)
        });
    let lines = if still || (words.is_none() && !resized) {
        read.along()
    } else {
        drawn(&line, &read, &laid, axis.long)
    };
    Ok(placed(
        &read,
        &axis,
        feet,
        &laid,
        (spot, was_out, same_way),
        &lines,
        At::of(new.line.unwrap_or_default()),
    ))
}

type Spot = Option<(At, At, f64)>;

fn placed(
    read: &Read<'_>,
    axis: &Axis,
    feet: [f64; 2],
    laid: &Laid,
    (spot, was_out, same_way): (Spot, bool, bool),
    lines: &[(f64, f64)],
    held: At,
) -> Redrawn {
    let run = |(from, to): (f64, f64)| {
        let (a, b) = (axis.at(from, 0.0), axis.at(to, 0.0));
        [a.x, a.y, b.x, b.y]
    };
    let turn = axis.way.degrees() - read.axis.way.degrees();
    let mut rest = lines.iter().copied();
    let mut like = None;
    let mut spare = None;
    let mut moves = Vec::with_capacity(read.parts.len());
    for (at, part) in read.parts.iter().enumerate() {
        moves.push(match part {
            Part::Ext(ext) => {
                spare = spare.or(Some(at));
                let foot = feet.get(ext.side).copied().unwrap_or_default();
                let sign = if near(foot, 0.0, read.slack) {
                    if same_way { ext.sign } else { -ext.sign }
                } else {
                    -foot.signum()
                };
                let [p, q] = ext.ends.map(|(rooted, off)| {
                    let from = if rooted { foot } else { 0.0 };
                    axis.at(axis.tip(ext.side), off.mul_add(sign, from))
                });
                Move::Line([p.x, p.y, q.x, q.y])
            }
            Part::Along(..) => {
                like = like.or(Some(at));
                rest.next().map_or(Move::Gone, |own| Move::Line(run(own)))
            }
            Part::Head(side) => {
                let known = read.heads.get(*side).copied().flatten();
                let flips = known.is_some_and(|own| own.points) && laid.out != was_out;
                Move::Body {
                    from: read.axis.at(read.axis.tip(*side), 0.0).pair(),
                    to: axis.at(axis.tip(*side), 0.0).pair(),
                    turn: if flips { turn + 180.0 } else { turn },
                }
            }
            Part::Spot(which) => {
                let (from, to) = match which {
                    2 => (read.held, held),
                    side => {
                        let old = read.ends.get(*side).copied().unwrap_or_default();
                        let foot = feet.get(*side).copied().unwrap_or_default();
                        (
                            read.axis.at(read.axis.tip(*side), old),
                            axis.at(axis.tip(*side), foot),
                        )
                    }
                };
                Move::Body {
                    from: from.pair(),
                    to: to.pair(),
                    turn: 0.0,
                }
            }
            Part::Words => spot.map_or(Move::Still, |(from, to, turn)| Move::Body {
                from: from.pair(),
                to: to.pair(),
                turn,
            }),
        });
    }
    Redrawn {
        moves,
        more: rest.map(run).collect(),
        like: like.or(spare),
    }
}
