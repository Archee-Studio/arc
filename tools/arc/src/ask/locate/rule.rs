use std::collections::BTreeMap;

use arc_solid::Body;

use super::Carry;
use super::Finding;
use super::Mount;
use super::Short;
use super::map::{Dir, Map, PLAY, PROBE, Piece, Ring, TOUCH, axle, pieces, seated, turned};

const REACH: f64 = 5.0;

struct Held {
    mount: usize,
    inner: usize,
    outer: usize,
}

fn carries(map: &Map<'_, '_>, mount: &Mount<'_>, inner: usize, dir: Dir) -> bool {
    let Some((leaf, _, _)) = map.pieces.get(inner).and_then(turned) else {
        return false;
    };
    let forward = (leaf.pose.x.dot(map.axis) > 0.0) == (dir == Dir::Up);
    match mount.carry {
        Carry::Both => true,
        Carry::None => false,
        Carry::End => forward,
        Carry::Start => !forward,
    }
}

fn holds(map: &Map<'_, '_>, mounts: &[Mount<'_>], one: &Held, dir: Dir) -> bool {
    let Some(mount) = mounts.get(one.mount) else {
        return false;
    };
    let pushes = |inner: f64, outer: f64| {
        map.pushed(one.inner, dir, inner) && map.leans(one.outer, dir, outer)
    };
    carries(map, mount, one.inner, dir) && (pushes(TOUCH, PLAY) || pushes(PLAY, TOUCH))
}

fn short<'b>(map: &Map<'_, 'b>, from: usize, dir: Dir) -> Option<Short<'b>> {
    let (last, next, gap) = map.short(from, dir)?;
    Some(Short {
        from: map.pieces.get(last)?.name,
        to: map.pieces.get(next)?.name,
        gap,
    })
}

fn held<'b>(map: &Map<'_, 'b>, mounts: &[Mount<'_>], group: &[Held], out: &mut Vec<Finding<'b>>) {
    let Some(axle) = map.pieces.get(map.axle).map(|piece| piece.name) else {
        return;
    };
    if !group.iter().any(|one| seated(map.pieces, one.outer)) {
        out.push(Finding::Bare { axle });
        return;
    }
    let name = |one: &Held| map.pieces.get(one.inner).map_or("", |piece| piece.name);
    for (dir, toward) in [(Dir::Up, map.axis), (Dir::Down, -map.axis)] {
        let by: Vec<&'b str> = group
            .iter()
            .filter(|one| holds(map, mounts, one, dir))
            .map(name)
            .collect();
        match by.len() {
            0 if group.len() >= 2 => {
                let short = group.iter().find_map(|one| short(map, one.inner, dir));
                out.push(Finding::Never {
                    axle,
                    toward,
                    short,
                });
            }
            0 => out.push(Finding::Unnamed { axle, toward }),
            1 => {}
            _ => out.push(Finding::Twice { axle, toward, by }),
        }
    }
    for one in group {
        let free = !holds(map, mounts, one, Dir::Up) && !holds(map, mounts, one, Dir::Down);
        let mut loose: Vec<_> = [(Dir::Up, -map.axis), (Dir::Down, map.axis)]
            .into_iter()
            .filter(|(dir, _)| free && !map.pushed(one.inner, *dir, TOUCH))
            .map(|(dir, toward)| (toward, short(map, one.inner, dir)))
            .collect();
        if loose.iter().any(|(_, short)| short.is_some()) {
            loose.retain(|(_, short)| short.is_some());
        }
        for (toward, short) in loose {
            out.push(Finding::Creep {
                axle,
                mount: name(one),
                toward,
                short,
            });
        }
    }
}

fn clamped<'b>(map: &Map<'_, 'b>, out: &mut Vec<Finding<'b>>) {
    for (&hub, bore) in &map.bores {
        if hub == map.axle || map.fixed(hub) {
            continue;
        }
        let long = bore.high - bore.low;
        let reach = REACH.max(0.25 * long);
        for dir in [Dir::Up, Dir::Down] {
            let stopped = map
                .side(hub, dir.side(), TOUCH)
                .iter()
                .any(|stop| map.turns(*stop));
            let walled = map.side(hub, dir.flip().side(), TOUCH).contains(&map.axle);
            if !stopped || walled {
                continue;
            }
            let press = map.edges.iter().find(|&(&(low, high), edge)| {
                let (other, near) = match dir {
                    Dir::Up => (
                        high,
                        low == map.axle
                            && edge.at >= bore.high - TOUCH
                            && edge.at <= bore.high + reach,
                    ),
                    Dir::Down => (
                        low,
                        high == map.axle
                            && edge.at <= bore.low + TOUCH
                            && edge.at >= bore.low - reach,
                    ),
                };
                let inside = match dir {
                    Dir::Up => edge.at - PROBE,
                    Dir::Down => edge.at + PROBE,
                };
                let runs = map.solid(map.axle, map.point(inside, bore.u, bore.r - PROBE))
                    && !map.solid(map.axle, map.point(inside, bore.u, bore.r + PROBE));
                near && runs
                    && edge.gap <= TOUCH
                    && other != hub
                    && map.turns(other)
                    && !map.fixed(other)
            });
            let Some((&(low, high), edge)) = press else {
                continue;
            };
            let (by, seat) = match dir {
                Dir::Up => (high, edge.at - bore.low),
                Dir::Down => (low, bore.high - edge.at),
            };
            let name = |index: usize| map.pieces.get(index).map_or("", |piece| piece.name);
            out.push(Finding::Seat {
                hub: name(hub),
                by: name(by),
                seat,
                long,
            });
        }
    }
}

pub(crate) fn findings<'b>(
    bodies: &'b [Body],
    mounts: &[Mount<'_>],
    threads: &[&str],
) -> Vec<Finding<'b>> {
    let all: Vec<Piece<'b>> = pieces(bodies, mounts);
    let mut rings: BTreeMap<usize, (Option<usize>, Option<usize>)> = BTreeMap::new();
    for (index, piece) in all.iter().enumerate() {
        let Some((mount, ring)) = piece.ring else {
            continue;
        };
        let slot = rings.entry(mount).or_default();
        match ring {
            Ring::Inner => slot.0 = Some(index),
            Ring::Outer => slot.1 = Some(index),
        }
    }
    let mut groups: BTreeMap<usize, Vec<Held>> = BTreeMap::new();
    for (mount, pair) in rings {
        let (Some(inner), Some(outer)) = pair else {
            continue;
        };
        let Some(on) = axle(&all, inner) else {
            continue;
        };
        groups.entry(on).or_default().push(Held {
            mount,
            inner,
            outer,
        });
    }
    let mut out = Vec::new();
    for (on, group) in &groups {
        let pairs: Vec<(usize, usize)> = group.iter().map(|one| (one.inner, one.outer)).collect();
        let Some(map) = Map::new(&all, *on, &pairs, threads) else {
            continue;
        };
        held(&map, mounts, group, &mut out);
        clamped(&map, &mut out);
    }
    out
}
