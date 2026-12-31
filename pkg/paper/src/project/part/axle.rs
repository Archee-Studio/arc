use arc_kernel::solid::{Body, Box3, Leaf, Shape, V3};

pub(crate) use crate::layout::sheet::{Note, View};
pub(crate) use crate::project::view::open::Spot;
pub(crate) use crate::project::view::sight::Plane;

const SLIM: f64 = 0.04;
const LEANT: f64 = 0.1;
const NEAR: f64 = 0.5;
const ROOM: f64 = 1.35;
const MOST: usize = 4;
const LONG: f64 = 1.5;
const COVERS: f64 = 0.9;

#[derive(Clone, Debug)]
pub(crate) struct Axle {
    pub(crate) at: V3,
    pub(crate) way: V3,
    bulk: f64,
    pub(crate) own: usize,
    pub(crate) owners: Vec<usize>,
    pub(crate) group: Vec<usize>,
}

fn line(leaf: &Leaf) -> Option<(V3, V3)> {
    matches!(leaf.shape, Shape::Turn { .. }).then_some((leaf.pose.at, leaf.pose.x))
}

fn off((at, way): (V3, V3), p: V3) -> f64 {
    let apart = p - at;
    (apart - way * way.dot(apart)).size()
}

fn carried(bodies: &[Body], own: (V3, V3)) -> Vec<usize> {
    let on = |body: &Body| {
        let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
        solid
            .filter_map(line)
            .any(|other| own.1.cross(other.1).size() < 1e-6 && off(own, other.0) < NEAR)
    };
    let all = bodies.iter().enumerate();
    all.filter(|(_, body)| on(body)).map(|own| own.0).collect()
}

fn long(body: &Body) -> Option<(V3, V3)> {
    let full = |leaf: &&Leaf| {
        let inner = leaf.shape.outline().bounds().0.1;
        !leaf.cut && matches!(leaf.shape, Shape::Turn { .. }) && inner.abs() < 1e-6
    };
    let bulk = |leaf: &Leaf| {
        let V3 { x, y, z } = leaf.bounds.size();
        x * y * z
    };
    let most = body.leaves.iter().filter(full);
    let most = most.max_by(|a, b| bulk(a).total_cmp(&bulk(b)))?;
    let own = line(most)?;
    let on = body
        .leaves
        .iter()
        .filter(full)
        .filter(|leaf| own.1.cross(leaf.pose.x).size() < 1e-6 && off(own, leaf.pose.at) < NEAR);
    let (mut round_bulk, mut other_bulk) = (0.0, 0.0);
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let coaxial =
            full(&leaf) && own.1.cross(leaf.pose.x).size() < 1e-6 && off(own, leaf.pose.at) < NEAR;
        if coaxial {
            round_bulk += bulk(leaf);
        } else {
            other_bulk += bulk(leaf);
        }
    }
    if 4.0 * round_bulk < other_bulk {
        return None;
    }
    let round = on.map(|leaf| leaf.bounds).reduce(|a, b| a.joined(&b))?;
    let whole = body.bounds()?.size();
    let way = V3::new(own.1.x.abs(), own.1.y.abs(), own.1.z.abs());
    let along = whole.dot(way);
    let side = whole - way * along;
    let slim = along > LONG * side.x.max(side.y).max(side.z);
    (slim && round.size().dot(way) > COVERS * along).then_some(own)
}

pub(crate) fn axles(bodies: &[Body]) -> Vec<Axle> {
    let mut out: Vec<Axle> = Vec::new();
    for (index, body) in bodies.iter().enumerate() {
        let (Some(own), Some(bounds)) = (long(body), body.bounds()) else {
            continue;
        };
        let V3 { x, y, z } = bounds.size();
        let bulk = x * y * z;
        let known = out
            .iter_mut()
            .find(|axle| axle.way.cross(own.1).size() < 1e-6 && off(own, axle.at) < NEAR);
        if let Some(known) = known {
            known.bulk = known.bulk.max(bulk);
            if !known.owners.contains(&index) {
                known.owners.push(index);
            }
            continue;
        }
        let group = carried(bodies, own);
        if group.len() > 2 {
            out.push(Axle {
                at: own.0,
                way: own.1,
                bulk,
                own: index,
                owners: vec![index],
                group,
            });
        }
    }
    let most = out.iter().map(|axle| axle.bulk).fold(0.0, f64::max);
    out.retain(|axle| {
        axle.bulk > most * if axle.square() { SLIM } else { LEANT }
    });
    out.sort_by(|a, b| b.bulk.total_cmp(&a.bulk));
    out
}

impl Axle {
    pub(crate) fn square(&self) -> bool {
        [self.way.x, self.way.y, self.way.z].iter().any(|own| own.abs() > 1.0 - 1e-6)
    }

    pub(crate) fn owns(&self, index: usize) -> bool {
        self.own == index || self.owners.contains(&index)
    }

    pub(crate) fn owners(&self) -> &[usize] {
        &self.owners
    }

    fn lies(&self, plane: Plane) -> bool {
        let flat = self.way.dot(plane.toward).abs() < 1e-6;
        flat && (self.at - plane.at).dot(plane.toward).abs() < NEAR
    }
}

pub(crate) fn held(axles: &[Axle], plane: Plane) -> usize {
    axles.iter().filter(|axle| axle.lies(plane)).count()
}

pub(crate) fn best(axles: &[Axle], toward: V3) -> (Plane, usize) {
    let flat = axles
        .iter()
        .filter(|axle| axle.way.dot(toward).abs() < 1e-6)
        .map(|axle| Plane {
            at: toward * axle.at.dot(toward),
            toward,
        });
    let middle = Plane {
        at: V3::default(),
        toward,
    };
    let start = (middle, held(axles, middle));
    flat.fold(start, |best, plane| {
        let count = held(axles, plane);
        if count > best.1 { (plane, count) } else { best }
    })
}

pub(crate) fn turned(names: &mut Vec<String>, axles: &[Axle], notes: &mut Vec<Note>) {
    let count = |toward: V3| best(axles, toward).1;
    let (front, top) = (count(V3::Y), count(V3::Z));
    let cut = |name: &str| names.iter().position(|own| own == name);
    let many = |count: usize| {
        let noun = if count == 1 { "axis" } else { "axes" };
        format!("{count} turning {noun}")
    };
    if top > front
        && let Some(at) = cut("section")
    {
        if cut("section_top").is_some() {
            names.remove(at);
        } else if let Some(name) = names.get_mut(at) {
            "section_top".clone_into(name);
        }
        names.retain(|name| name != "top");
        if !names.iter().any(|own| own == "section_front") {
            notes.push(Note(format!(
                "the section is cut seen from above, as `section_top`: that shows {} lengthwise, seen from the front {front}; replace `front` with `section_front` to cut across them",
                many(top)
            )));
        }
    } else if front > top && cut("section_top").is_some() && cut("section").is_none() {
        notes.push(Note(format!(
            "`section_top` shows {} lengthwise; add \"section\" to cad.views, which shows {}",
            many(top),
            many(front)
        )));
    }
}

pub(crate) fn unseen(views: &[View], bodies: &[Body]) -> Vec<usize> {
    let shown = |index: &usize| {
        let tips = views.iter().filter_map(|view| view.tips.get(*index));
        tips.into_iter().any(|tip| !tip.spots.is_empty())
    };
    (0..bodies.len()).filter(|index| !shown(index)).collect()
}

fn around(axle: &Axle, bodies: &[Body], lost: &[usize]) -> Option<Box3> {
    let held = axle.group.iter().filter(|index| lost.contains(index));
    let reach = held
        .filter_map(|index| bodies.get(*index)?.bounds())
        .reduce(|a, b| a.joined(&b))?;
    let (low, high) = (reach.low, reach.high);
    let side = |at: f64, low: f64, high: f64, way: f64| {
        if way.abs() > 0.5 {
            return (low, high);
        }
        let half = (at - low).abs().max((high - at).abs());
        (at - half, at + half)
    };
    let x = side(axle.at.x, low.x, high.x, axle.way.x);
    let y = side(axle.at.y, low.y, high.y, axle.way.y);
    let z = side(axle.at.z, low.z, high.z, axle.way.z);
    Some(Box3 {
        low: V3::new(x.0, y.0, z.0),
        high: V3::new(x.1, y.1, z.1),
    })
}

pub(crate) fn laid(views: &[View], bodies: &[Body], axles: &[Axle], lost: &[usize]) -> Vec<Spot> {
    let outer = |view: &&View| {
        view.cut.is_empty() && view.at.is_none() && view.scale.is_none() && view.name != "iso"
    };
    let mut out: Vec<Spot> = Vec::new();
    for axle in axles {
        let host = views
            .iter()
            .filter(outer)
            .find(|view| view.camera.toward.dot(axle.way).abs() < 1e-6);
        let (Some(view), Some(reach)) = (host, around(axle, bodies, lost)) else {
            continue;
        };
        out.push(Spot::boxed(reach, &view.name, &view.camera, ROOM));
        if out.len() == MOST {
            break;
        }
    }
    out
}

pub(crate) fn sticks(bodies: &[Body], reach: &Box3) -> bool {
    bodies.iter().any(|body| {
        let past = |own: Box3| own.low.x < reach.low.x + 0.5 || own.high.x > reach.high.x - 0.5;
        let lying = |own: &(V3, V3)| own.1.cross(V3::X).size() < 1e-6;
        body.bounds().is_some_and(past)
            && long(body)
                .filter(lying)
                .is_some_and(|own| carried(bodies, own).len() > 2)
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

    use super::axles;

    fn bar(path: &str, x0: f64, x1: f64, r: f64) -> Body {
        Body {
            path: path.to_owned(),
            leaves: vec![Leaf::new(
                path,
                Shape::Turn {
                    outline: Outline {
                        vertices: vec![
                            Vertex {
                                x: x0,
                                y: 0.0,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: x1,
                                y: 0.0,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: x1,
                                y: r,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: x0,
                                y: r,
                                bulge: 0.0,
                            },
                        ],
                    },
                    sweep: TAU,
                },
                Pose::default(),
            )],
        }
    }

    #[test]
    fn coaxial_shafts_share_axle_with_both_owners() -> Result<(), String> {
        let shaft_a = bar("gb.in_shaft", 0.0, 120.0, 15.0);
        let shaft_b = bar("gb.out_shaft", 130.0, 260.0, 20.0);
        let gear = Body {
            path: "gb.gear".to_owned(),
            leaves: vec![Leaf::new(
                "gb.gear",
                Shape::Turn {
                    outline: Outline {
                        vertices: vec![
                            Vertex {
                                x: 160.0,
                                y: 20.0,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: 190.0,
                                y: 20.0,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: 190.0,
                                y: 60.0,
                                bulge: 0.0,
                            },
                            Vertex {
                                x: 160.0,
                                y: 60.0,
                                bulge: 0.0,
                            },
                        ],
                    },
                    sweep: TAU,
                },
                Pose::default(),
            )],
        };
        let bodies = [shaft_a, shaft_b, gear];
        let found = axles(&bodies);
        if found.len() != 1 {
            return Err(format!("expected 1 merged axle, got {}", found.len()));
        }
        let Some(axle) = found.first() else {
            return Err("missing merged axle".to_owned());
        };
        if !axle.owns(0) || !axle.owns(1) {
            return Err(format!("expected owners 0 and 1, got {:?}", axle.owners()));
        }
        if axle.owns(2) {
            return Err("gear body should not be recorded as a shaft owner".to_owned());
        }
        if axle.owners().len() != 2 {
            return Err(format!("expected 2 owners, got {:?}", axle.owners()));
        }
        Ok(())
    }
}
