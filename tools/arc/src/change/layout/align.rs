use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_cad::{Around, P2};
use arc_drawing::{Balloon, Frame, Hold, areas, labels};

use crate::change::act::{only, taken};
use crate::change::give::Given;
use crate::change::text::balloon::{closed, place, stack};
use crate::change::want::{self, Done};

const REACH: f64 = 60.0;

pub(in crate::change) struct Group {
    pub(in crate::change) area: Frame,
    pub(in crate::change) own: Vec<Balloon>,
}

fn joined(a: Frame, b: Frame) -> Frame {
    (
        P2::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y)),
        P2::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y)),
    )
}

fn off(area: Frame, p: P2) -> f64 {
    let held = P2::new(p.x.clamp(area.0.x, area.1.x), p.y.clamp(area.0.y, area.1.y));
    held.to(p)
}

fn large(area: Frame) -> f64 {
    (area.1.x - area.0.x) * (area.1.y - area.0.y)
}

pub(in crate::change) fn groups(doc: &CadDocument, chosen: &[Handle]) -> (Vec<Group>, Vec<Frame>) {
    let model = doc.header.model_space_block_handle;
    let mut areas = areas(doc);
    let all: Vec<Balloon> = labels(doc)
        .balloons
        .into_iter()
        .filter(|own| chosen.contains(&own.key()))
        .collect();
    let spread = |own: &[&Balloon]| {
        let spots = own.iter().flat_map(|own| own.tips.iter().copied());
        spots.map(|p| (p, p)).reduce(joined)
    };
    areas.sort_by(|a, b| large(*a).total_cmp(&large(*b)));
    let mut groups: Vec<(Handle, Option<usize>, Vec<Balloon>)> = Vec::new();
    for own in all {
        let Some(tip) = own.tips.first().copied() else {
            continue;
        };
        let near = areas
            .iter()
            .enumerate()
            .filter(|(_, area)| own.owner == model && off(**area, tip) < own.height)
            .max_by(|a, b| large(*a.1).total_cmp(&large(*b.1)));
        let key = (own.owner, near.map(|near| near.0));
        match groups.iter_mut().find(|group| (group.0, group.1) == key) {
            Some(group) => group.2.push(own),
            None => groups.push((key.0, key.1, vec![own])),
        }
    }
    let mut out: Vec<Group> = groups
        .into_iter()
        .filter_map(|(_, at, own)| {
            let refs: Vec<&Balloon> = own.iter().collect();
            let tips = spread(&refs)?;
            let area = at.and_then(|at| areas.get(at).copied());
            let area = area.map_or(tips, |area| joined(area, tips));
            Some(Group { area, own })
        })
        .collect();
    out.sort_by_key(|own| own.own.iter().map(|own| own.number).min());
    (out, areas)
}

fn texts(doc: &CadDocument, owner: Handle, taken: &[Hold]) -> Vec<(P2, f64, String)> {
    doc.entities()
        .filter(|own| own.common().owner_handle == owner && !own.common().invisible)
        .filter(|own| !taken.contains(&Hold::Text(own.common().handle)))
        .filter_map(|own| {
            let (height, value) = match own {
                EntityType::Text(own) => (own.height, &own.value),
                EntityType::MText(own) => (own.height, &own.value),
                EntityType::Dimension(own) => {
                    let base = own.base();
                    let at = base.text_middle_point;
                    let text = crate::change::sizes::size::shown(own, doc);
                    let picture =
                        doc.entities_in_block(&base.block_name)
                            .find_map(|own| match own {
                                EntityType::MText(own) => Some(own.height),
                                EntityType::Text(own) => Some(own.height),
                                _ => None,
                            })?;
                    return Some((P2::new(at.x, at.y - picture / 2.0), picture, text));
                }
                _ => return None,
            };
            let area = own.as_entity().bounding_box();
            let middle = f64::midpoint(area.min.x, area.max.x);
            Some((
                P2::new(middle, area.min.y),
                height,
                crate::change::facts::bare(value),
            ))
        })
        .collect()
}

fn lines(doc: &CadDocument, owner: Handle, area: Frame) -> Vec<(P2, P2)> {
    let blocks = doc.entities().filter_map(|own| match own {
        EntityType::Dimension(held) if own.common().owner_handle == owner => {
            Some(held.base().block_name.clone())
        }
        _ => None,
    });
    blocks
        .flat_map(|name| {
            let lines = doc.entities_in_block(&name).filter_map(|own| match own {
                EntityType::Line(own) => Some((
                    P2::new(own.start.x, own.start.y),
                    P2::new(own.end.x, own.end.y),
                )),
                _ => None,
            });
            lines.collect::<Vec<_>>()
        })
        .filter(|(a, b)| off(area, a.mix(*b, 0.5)) < REACH)
        .collect()
}

fn named(own: &[Balloon]) -> String {
    let mut all: Vec<usize> = own.iter().map(|own| own.number).collect();
    all.sort_unstable();
    all.dedup();
    let all: Vec<String> = all.iter().map(ToString::to_string).collect();
    all.join(", ")
}

pub(in crate::change) fn align(
    doc: &mut CadDocument,
    chosen: &[Handle],
    given: &Given,
) -> Done<Vec<String>> {
    only(given, &["into"], "align")?;
    let shape = taken(given, "into").map(|own| want::points("into", own));
    let into = shape.transpose()?.and_then(|spots| {
        let spots = spots.iter().map(|p| P2::new(p.x, p.y));
        spots.map(|p| (p, p)).reduce(joined)
    });
    let labels = labels(doc);
    let holds: Vec<Hold> = labels.balloons.iter().map(|own| own.hold).collect();
    let (chosen, tied): (Vec<Handle>, Vec<Handle>) = chosen
        .iter()
        .partition(|key| stack(&labels.balloons, **key).is_empty());
    let (groups, areas) = groups(doc, &chosen);
    let others = labels
        .balloons
        .iter()
        .filter(|own| !chosen.contains(&own.key()));
    let box_of = |own: &Balloon, at: P2| {
        (
            at.shift(-own.half, -own.half.min(own.height)),
            at.shift(own.half, 1.5 * own.height),
        )
    };
    let mut held: Vec<Frame> = others.map(|own| box_of(own, own.at)).collect();
    let mut said: Vec<String> = closed(&labels).into_iter().collect();
    said.extend(tied.iter().map(|key| {
        let own: Vec<String> = stack(&labels.balloons, *key)
            .iter()
            .map(|own| own.number.to_string())
            .collect();
        format!("numbers {} stay: they share one leader", own.join(", "))
    }));
    for group in groups {
        let Some(first) = group.own.first() else {
            continue;
        };
        let area = into.unwrap_or(group.area);
        let size = Around::shrunk(first.height, first.round.then_some(first.half));
        let written = texts(doc, first.owner, &holds);
        let outside = |p: P2| off(area, p) > 0.0;
        let mut busy = held.clone();
        if first.owner == doc.header.model_space_block_handle {
            let apart = |own: &&Frame| {
                let middle = own.0.mix(own.1, 0.5);
                outside(middle) && !(own.0.x <= area.0.x && own.1.x >= area.1.x)
                    || outside(middle) && large(**own) < large(area)
            };
            busy.extend(areas.iter().filter(apart).copied());
        }
        busy.extend(written.iter().filter(|own| outside(own.0)).map(|own| {
            let wide = own.2.lines().map(str::len).max().unwrap_or(0).min(60);
            let wide = 0.3 * own.1 * f64::from(u32::try_from(wide).unwrap_or(60));
            (own.0.shift(-wide, 0.0), own.0.shift(wide, own.1))
        }));
        let words: Vec<(P2, f64, &str)> = written
            .iter()
            .filter(|own| off(area, own.0) < REACH / size)
            .map(|own| (own.0, own.1, own.2.as_str()))
            .collect();
        let rules = lines(doc, first.owner, area);
        let around = Around {
            area,
            busy: &busy,
            texts: &words,
            lines: &rules,
            round: first.round,
            size,
        };
        let tips: Vec<P2> = group
            .own
            .iter()
            .filter_map(|own| own.tips.first().copied())
            .collect();
        let Some(places) = around.align(&tips) else {
            said.push(format!(
                "numbers {} stay: there is no free side round their view; give the box to stand round, as in into = [[0 mm, 0 mm], [200 mm, 100 mm]]",
                named(&group.own)
            ));
            held.extend(group.own.iter().map(|own| box_of(own, own.at)));
            continue;
        };
        for (own, at) in group.own.iter().zip(places) {
            place(doc, own, at)?;
            held.push(box_of(own, at));
        }
    }
    Ok(said)
}
