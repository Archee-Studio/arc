use std::collections::BTreeMap;

use acadrust::entities::{Dimension, EntityType};
use acadrust::{CadDocument, Handle, Vector3};
use arc_design::{Quantity, Value};
use arc_syntax::Lines as _;

use crate::change::doc::raw::Drift;
use crate::change::doc::verdict::SheetCheck;
use crate::change::facts::{ends, kind};
use crate::change::find::Found;
use crate::change::line::curve::{Curve, crossings};
use crate::change::line::shape::{flat, outline};
use crate::change::short;
use crate::change::sizes::resize::stale;
use crate::change::sizes::size::{agrees, measured, shown};

pub(in crate::change) const NEAR: f64 = 1e-3;
const QUIET: [&str; 10] = [
    "x", "y", "r", "left", "right", "top", "bottom", "length", "handle", "shown",
];

pub(in crate::change) fn times(count: usize) -> Value {
    Value::Number(Quantity::plain((0..count).fold(0.0, |sum, _| sum + 1.0)))
}

pub(in crate::change) fn many(count: usize, word: &str) -> String {
    let end = match word {
        _ if count == 1 => "",
        "entity" => return format!("{count} entities"),
        _ if word.ends_with(['s', 'h']) => "es",
        _ => "s",
    };
    format!("{count} {word}{end}")
}

pub(in crate::change) fn told(one: &Found) -> String {
    let facts = one.facts.iter().filter(|(name, value)| {
        let dull = match value {
            Value::Text(text) => text.is_empty() || text == "ByLayer" || text == "by layer",
            _ => false,
        };
        !dull && !QUIET.contains(name) && !matches!(*name, "of" | "name" | "space")
    });
    let facts: Vec<String> = facts
        .map(|(name, value)| format!("{name} {value}"))
        .collect();
    format!("{}: {}", one.label(), facts.join(", "))
}

pub(in crate::change) fn differ(old: &Found, new: &Found) -> Vec<String> {
    let mut out = Vec::new();
    for (name, value) in &new.facts {
        let was = old.fact(name);
        let quiet = QUIET.contains(name) && !(*name == "shown" && new.kind == "size");
        if quiet || was == Some(value) {
            continue;
        }
        let near = was.is_some_and(|was| was.to_string() == value.to_string());
        if !near {
            let was = was.map_or_else(|| "nothing".to_owned(), ToString::to_string);
            out.push(format!("{name} {was} -> {value}"));
        }
    }
    out
}

fn marks(entity: &EntityType) -> Vec<Vector3> {
    match entity {
        EntityType::Line(own) => vec![own.start, own.end],
        EntityType::Circle(own) => vec![own.center],
        EntityType::Arc(own) => vec![own.center, own.start_point(), own.end_point()],
        EntityType::LwPolyline(own) => {
            let spots = own.vertices.iter();
            let spots = spots.map(|one| Vector3::new(one.location.x, one.location.y, 0.0));
            spots.collect()
        }
        _ => Vec::new(),
    }
}

pub(in crate::change) fn follow(
    old: &EntityType,
    new: &EntityType,
    at: Vector3,
) -> Option<Vector3> {
    let (was, now) = (marks(old), marks(new));
    let mut pairs = was.iter().zip(&now).filter(|_| was.len() == now.len());
    pairs
        .find(|(own, _)| own.distance(&at) < NEAR)
        .map(|(_, now)| *now)
}

fn pointed(new: &CadDocument, owner: Handle, own: &EntityType, at: Vector3) -> bool {
    let Some(path) = outline(own) else {
        return false;
    };
    let ends: Vec<_> = path.parts.iter().map(|part| part.curve).collect();
    let spot = flat(at);
    let through = |curve: &Curve| curve.gap(spot) < NEAR;
    let mine: Vec<_> = ends.iter().filter(|curve| through(curve)).collect();
    let crossed = |curve: &Curve| mine.iter().any(|own| !crossings(own, curve).is_empty());
    !mine.is_empty()
        && new.entities().any(|held| {
            held.common().owner_handle == owner
                && outline(held).is_some_and(|path| {
                    let mut parts = path.parts.iter().map(|part| part.curve);
                    parts.any(|curve| through(&curve) && crossed(&curve))
                })
        })
}

pub(in crate::change) fn on(entity: &EntityType, at: Vector3) -> bool {
    let round = match entity {
        EntityType::Circle(own) => Some((own.center, own.radius)),
        EntityType::Arc(own) => Some((own.center, own.radius)),
        _ => None,
    };
    marks(entity).iter().any(|own| own.distance(&at) < NEAR)
        || round.is_some_and(|(centre, r)| (centre.distance(&at) - r).abs() < NEAR)
}

fn axis(size: &Dimension) -> Option<Vector3> {
    match size {
        Dimension::Linear(own) => {
            let (sin, cos) = own.rotation.sin_cos();
            Some(Vector3::new(cos, sin, 0.0))
        }
        Dimension::Aligned(own) => {
            let way = own.second_point - own.first_point;
            (way.length() > NEAR).then(|| way * (1.0 / way.length()))
        }
        _ => None,
    }
}

fn level(entity: &EntityType, at: Vector3, axis: Vector3) -> bool {
    let same = |own: Vector3| (own - at).dot(&axis).abs() < NEAR;
    match entity {
        EntityType::Line(own) => same(own.start) && same(own.end),
        EntityType::Circle(own) => same(own.center),
        EntityType::Arc(own) => same(own.center),
        _ => false,
    }
}

fn value(size: &Dimension, doc: &CadDocument) -> String {
    let own = measured(size, doc);
    let own = if crate::change::facts::angular(size) {
        own.to_degrees()
    } else {
        own
    };
    let text = format!("{own:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::change) enum Fault {
    None,
    Left,
    Failed(SheetCheck),
}

pub(in crate::change) struct Note {
    pub(in crate::change) handle: u64,
    pub(in crate::change) fault: Fault,
    pub(in crate::change) text: String,
}

impl Note {
    pub(in crate::change) const fn of(handle: Handle, fault: Fault, text: String) -> Self {
        Self {
            handle: handle.value(),
            fault,
            text,
        }
    }
}

fn reshaped(was: &EntityType, new: &CadDocument) -> bool {
    let common = was.common();
    new.get_entity(common.handle).is_none_or(|now| {
        let mut now = now.clone();
        let moved = now.common().owner_handle != common.owner_handle;
        now.common_mut().clone_from(common);
        moved || now != *was
    })
}

pub(in crate::change) fn notes(old: &CadDocument, new: &CadDocument) -> Vec<Note> {
    let before: BTreeMap<u64, &EntityType> = old
        .entities()
        .map(|own| (own.common().handle.value(), own))
        .collect();
    let gone = before.values().filter(|own| {
        let held = new.get_entity(own.common().handle);
        held != Some(**own) && !crate::change::facts::marker(own)
    });
    let gone: Vec<&&EntityType> = gone.collect();
    let mut out = Vec::new();
    for layer in new.layers.iter() {
        if old.layers.iter().all(|own| own.handle != layer.handle) {
            let text = format!(
                "layer {} is new, for construction lines; it does not print",
                layer.name
            );
            out.push(Note::of(layer.handle, Fault::None, text));
        }
    }
    for entity in new.entities() {
        let handle = entity.common().handle;
        let was = before.get(&handle.value());
        match entity {
            EntityType::Dimension(size) => {
                let name = format!("size {:X}", handle.value());
                let fresh = was.is_none_or(|was| *was != entity);
                let says = shown(size, new);
                let typed = was.is_none()
                    && before.values().any(|own| match own {
                        EntityType::Dimension(own) => {
                            let same = (measured(own, old) - measured(size, new)).abs() < NEAR;
                            same && shown(own, old) == says
                        }
                        _ => false,
                    });
                let held = |test: fn(&Dimension, &CadDocument) -> bool| {
                    was.is_some_and(|own| match own {
                        EntityType::Dimension(own) => test(own, old),
                        _ => false,
                    })
                };
                if fresh && !typed && !agrees(size, new) {
                    let text = format!("{name} says \"{says}\" but measures {}", value(size, new));
                    let known = held(|own, doc| !agrees(own, doc));
                    let fault = if known {
                        Fault::None
                    } else {
                        Fault::Failed(SheetCheck::SizeText)
                    };
                    out.push(Note::of(handle, fault, text));
                } else if fresh && stale(size, new) {
                    let text = format!(
                        "the picture of {name} still says \"{says}\"; open it in a CAD program to draw it again"
                    );
                    let fault = if held(stale) {
                        Fault::None
                    } else {
                        Fault::Failed(SheetCheck::SizePicture)
                    };
                    out.push(Note::of(handle, fault, text));
                }
                let Some((a, b)) = ends(size) else {
                    continue;
                };
                let drawn = |doc: &CadDocument, at: Vector3| {
                    doc.entities().any(|held| {
                        held.common().owner_handle == entity.common().owner_handle && on(held, at)
                    })
                };
                let was = was.and_then(|own| match own {
                    EntityType::Dimension(own) => ends(own),
                    _ => None,
                });
                let loose = was.filter(|_| fresh).is_some_and(|(c, d)| {
                    [(c, a), (d, b)].iter().any(|(was, now)| {
                        was.distance(now) > NEAR && drawn(old, *was) && !drawn(new, *now)
                    })
                });
                if loose {
                    let text = format!(
                        "{name} (\"{says}\") now ends where nothing is drawn; change what it measures too"
                    );
                    out.push(Note::of(handle, Fault::Failed(SheetCheck::SizeEnds), text));
                }
                let home = entity.common().owner_handle;
                let kept = |at: Vector3| {
                    axis(size).is_some_and(|way| {
                        gone.iter().any(|own| {
                            own.common().owner_handle == home
                                && on(own, at)
                                && level(own, at, way)
                                && new
                                    .get_entity(own.common().handle)
                                    .is_some_and(|now| level(now, at, way))
                        })
                    })
                };
                let left = gone.iter().find(|own| {
                    let now = new.get_entity(own.common().handle);
                    let same = own.common().owner_handle == home;
                    same && [a, b].iter().any(|at| {
                        on(own, *at)
                            && !drawn(new, *at)
                            && !kept(*at)
                            && now.is_none_or(|now| !on(now, *at) && !pointed(new, home, now, *at))
                    })
                });
                if let Some(own) = left {
                    let text = format!(
                        "{name} (\"{says}\") measured {} {:X}, which changed, and did not follow",
                        kind(own),
                        own.common().handle.value()
                    );
                    out.push(Note::of(handle, Fault::Left, text));
                    let now = new.get_entity(own.common().handle);
                    let ends = [("from", a), ("to", b)]
                        .into_iter()
                        .filter_map(|(word, at)| {
                            let to = follow(own, now?, at).filter(|to| to.distance(&at) > NEAR)?;
                            Some(format!("{word} = [{} mm, {} mm]", short(to.x), short(to.y)))
                        });
                    let ends: Vec<String> = ends.collect();
                    if let (false, Some(last)) = (ends.is_empty(), out.last_mut()) {
                        let name = format!("{:X}", handle.value());
                        last.text.add(format_args!(
                            "; add to the change file:\nchange size_{} {{\n  for s in size\n  where s.handle == \"{name}\"\n  set s {{ {} }}\n}}",
                            name.to_lowercase(),
                            ends.join(", ")
                        ));
                    }
                }
            }
            EntityType::Hatch(hatch) if hatch.is_associative => {
                let paths = hatch.paths.iter().flat_map(|path| &path.boundary_handles);
                let edge = paths.copied().find(|edge| {
                    gone.iter()
                        .any(|own| own.common().handle == *edge && reshaped(own, new))
                });
                if let Some(edge) = edge {
                    let text = format!(
                        "hatch {:X} fills the outline {:X}, which changed; it keeps its old edge until a CAD program draws it again",
                        handle.value(),
                        edge.value()
                    );
                    let still = was.is_some_and(|own| match own {
                        EntityType::Hatch(own) => own.paths == hatch.paths,
                        _ => false,
                    });
                    let fault = if still {
                        Fault::Failed(SheetCheck::HatchEdge)
                    } else {
                        Fault::None
                    };
                    out.push(Note::of(handle, fault, text));
                }
            }
            _ => {}
        }
    }
    out
}

pub(in crate::change) fn grouped(drifts: &[Drift]) -> Vec<String> {
    let mut kinds: BTreeMap<&str, Vec<&Drift>> = BTreeMap::new();
    for drift in drifts {
        kinds.entry(&drift.kind).or_default().push(drift);
    }
    kinds
        .iter()
        .filter_map(|(kind, all)| {
            let first = all.first()?;
            let count = all.len();
            Some(format!(
                "{count} {kind}, such as {:X}: {}",
                first.handle, first.word
            ))
        })
        .collect()
}
