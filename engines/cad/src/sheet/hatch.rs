mod tone;

use arc_design::{Node, Value};
use arc_solid::{Body, Leaf, Shade, Shape, V3};

pub(super) use tone::{color_views, palette, recolor};

use super::axle::{Axle, best};
use crate::camera::Camera;
use crate::norm::{HATCH_FINE, SOFT_SOLID, SOLID};
use crate::paper::Hatch;
use crate::section::Loop;
use crate::share::share;
use crate::sight::{Plane, glimpse};

const THIN: f64 = 4.0;
const NEAR: f64 = 0.5;
const LIP_SEAL_DEPTH: f64 = 4.0;

pub(super) fn offset_planes(seats: &[(V3, V3)], toward: V3) -> Vec<Plane> {
    let mut offsets: Vec<f64> = Vec::new();
    for (at, way) in seats {
        if way.dot(toward).abs() >= 1e-6 {
            continue;
        }
        let d = at.dot(toward);
        if offsets.iter().all(|known| (known - d).abs() >= NEAR) {
            offsets.push(d);
        }
    }
    offsets
        .into_iter()
        .map(|d| Plane {
            at: toward * d,
            toward,
        })
        .collect()
}

pub(super) fn opened(bodies: &[Body], names: Vec<String>, seats: &[(V3, V3)]) -> Vec<String> {
    let cameras: Vec<Camera> = names.iter().filter_map(|n| Camera::named(n)).collect();
    let shades: Vec<(&Camera, Shade<'_>)> = cameras
        .iter()
        .map(|camera| (camera, Shade::new(bodies, camera.toward)))
        .collect();
    let numbered: Vec<(usize, &Body)> = bodies.iter().enumerate().collect();
    let shown = share(&numbered, |(index, body)| {
        let seen = |(camera, shade): &(&Camera, Shade<'_>)| {
            !glimpse(*index, body, shade, camera).spots.is_empty()
        };
        shades.iter().any(seen)
    });
    let buried = || {
        let pairs = bodies.iter().zip(&shown).filter(|(_, shown)| !**shown);
        pairs.filter_map(|(body, _)| body.bounds())
    };
    let planes_for = |toward: V3| {
        let mut planes = vec![Plane {
            at: V3::default(),
            toward,
        }];
        for plane in offset_planes(seats, toward) {
            if planes
                .iter()
                .all(|known| (known.at - plane.at).dot(toward).abs() >= NEAR)
            {
                planes.push(plane);
            }
        }
        planes
    };
    let cuts = |toward: V3| {
        let planes = planes_for(toward);
        buried().any(|bounds| planes.iter().any(|plane| plane.holds(&bounds)))
    };
    let seated = |toward: V3| {
        let planes = planes_for(toward);
        let flat = |(at, way): &(V3, V3)| {
            way.dot(toward).abs() < 1e-6
                && planes
                    .iter()
                    .any(|plane| (*at - plane.at).dot(toward).abs() < NEAR)
        };
        seats.iter().any(flat)
    };
    let front = cuts(V3::Y) || seated(V3::Y);
    let top = buried().any(|bounds| {
        let held = |toward: V3| {
            let planes = planes_for(toward);
            planes.iter().any(|plane| plane.holds(&bounds))
        };
        held(V3::Z) && !held(V3::Y)
    }) || (!front && seated(V3::Z));
    let swap = |name: String| match name.as_str() {
        "front" if front => "section".to_owned(),
        "top" if top => "section_top".to_owned(),
        _ => name,
    };
    names.into_iter().map(swap).collect()
}

pub(super) fn more(names: &[&str], seats: &[(V3, V3)], axles: &[Axle]) -> Option<String> {
    let mut turned: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    super::axle::turned(&mut turned, axles, &mut Vec::new());
    let names: Vec<&str> = turned.iter().map(String::as_str).collect();
    let plane = |name: &str| Camera::named(name).map(|camera| best(axles, camera.toward).0);
    let candidate_planes = |name: &str| -> Vec<Plane> {
        let Some(camera) = Camera::named(name) else {
            return Vec::new();
        };
        let mut planes = vec![best(axles, camera.toward).0];
        for extra in offset_planes(seats, camera.toward) {
            if planes
                .iter()
                .all(|known| (known.at - extra.at).dot(camera.toward).abs() >= NEAR)
            {
                planes.push(extra);
            }
        }
        planes
    };
    let holds = |plane: &Plane, (at, way): &(V3, V3)| {
        (*at - plane.at).dot(plane.toward).abs() < NEAR && way.dot(plane.toward).abs() < 1e-6
    };
    let cuts: Vec<Plane> = names
        .iter()
        .filter(|name| name.starts_with("section") || **name == "half")
        .filter_map(|name| plane(name))
        .collect();
    let open: Vec<&(V3, V3)> = seats
        .iter()
        .filter(|seat| !cuts.iter().any(|cut| holds(cut, seat)))
        .collect();
    let taken = |name: &str| match name {
        "section_top" => names.contains(&"top"),
        _ => false,
    };
    ["section", "section_top"]
        .into_iter()
        .filter(|name| !taken(name))
        .filter_map(|name| {
            let planes = candidate_planes(name);
            let first = planes.first()?;
            let fresh = cuts
                .iter()
                .all(|cut| cut.toward.dot(first.toward).abs() < 0.999);
            let count = open
                .iter()
                .filter(|seat| planes.iter().any(|plane| holds(plane, seat)))
                .count();
            (fresh && count > 0).then_some((count, name))
        })
        .max_by_key(|(count, _)| *count)
        .map(|(_, name)| name.to_owned())
}

fn room(leaf: &Leaf) -> f64 {
    let V3 { x, y, z } = leaf.shape.bounds().size();
    x * y * z
}

fn deep(leaf: &Leaf, toward: V3) -> Option<(f64, f64)> {
    let V3 { x, y, z } = leaf.shape.bounds().size();
    let pose = &leaf.pose;
    let ways = [
        (pose.x, x, y.min(z)),
        (pose.y, y, x.min(z)),
        (pose.z, z, x.min(y)),
    ];
    let mut along = ways
        .into_iter()
        .filter(|(way, ..)| way.dot(toward).abs() > 0.999);
    along.next().map(|(_, deep, least)| (deep, least))
}

pub(super) fn ribs(root: &Node, bodies: &[Body], plane: Option<Plane>) -> Vec<String> {
    let Some(plane) = plane.filter(|plane| plane.toward.z.abs() < 0.5) else {
        return Vec::new();
    };
    let shown = |leaf: &Leaf| {
        let path = leaf.path.split('#').next().unwrap_or("");
        let node = path.get(root.path.len() + 1..).and_then(|p| root.find(p));
        node.and_then(|node| node.hint("cad", "hatch"))
            .and_then(Value::flag)
            == Some(true)
    };
    let mut out = Vec::new();
    for body in bodies {
        let solid = || body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill);
        for leaf in solid().filter(|leaf| matches!(leaf.shape, Shape::Extrude { .. })) {
            let Some((own, least)) = deep(leaf, plane.toward) else {
                continue;
            };
            let host = |other: &Leaf| {
                room(other) > room(leaf)
                    && other.bounds.meets(&leaf.bounds, NEAR)
                    && deep(other, plane.toward).is_none_or(|(deep, _)| deep > 2.0 * own)
            };
            let pierced = body.leaves.iter().any(|cut| {
                cut.cut
                    && matches!(cut.shape, Shape::Turn { .. })
                    && cut.pose.x.dot(plane.toward).abs() > 0.999
                    && cut.bounds.meets(&leaf.bounds, -NEAR)
            });
            let held = plane.holds(&leaf.bounds) && own * THIN <= least;
            if held && !pierced && solid().any(host) && !shown(leaf) {
                out.push(leaf.path.clone());
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tone {
    pub(super) body: usize,
    pub(super) step: usize,
    slim: f64,
    cross: bool,
    ring: Option<usize>,
}

pub(super) fn fine_factor(slim: f64, scale: f64) -> f64 {
    let scaled = slim * scale;
    HATCH_FINE
        .iter()
        .find(|(most, _)| scaled < *most)
        .map_or(1.0, |(_, part)| *part)
}

impl Tone {
    pub(super) fn all(cut: Vec<(usize, Vec<Loop>)>) -> Vec<(Self, Vec<Loop>)> {
        let tone = |body: usize| Self {
            body,
            step: body,
            slim: 0.0,
            cross: false,
            ring: None,
        };
        cut.into_iter()
            .map(|(body, loops)| (tone(body), loops))
            .collect()
    }

    pub(super) fn hatches(self, loops: Vec<Loop>, (scale, gaps): (f64, (f64, f64))) -> Vec<Hatch> {
        if loops.is_empty() {
            return Vec::new();
        }
        let (turn, ratio, phase) = tone::palette(self.step);
        let usual = gaps.0 * fine_factor(self.slim, scale);
        let gap = usual * ratio;
        let rule = if self.cross {
            tone::ThinRule::Section {
                hydraulic: SOFT_SOLID,
                min_depth: LIP_SEAL_DEPTH * scale,
            }
        } else {
            tone::ThinRule::Hydraulic(SOLID)
        };
        let (thin, thick) = tone::split_thin(loops, rule);
        let mut out = Vec::new();
        if !thin.is_empty() {
            out.push(Hatch {
                loops: thin,
                turn,
                gap: 0.0,
                cross: false,
                phase: 0.0,
                origin: crate::flat::P2::default(),
            });
        }
        if !thick.is_empty() {
            let kind = if self.cross {
                tone::HatchKind::Soft
            } else {
                tone::HatchKind::Metal
            };
            for (group_loops, group_gap) in tone::group_gaps(thick, gap, kind) {
                out.push(Hatch {
                    loops: group_loops,
                    turn,
                    gap: group_gap,
                    cross: self.cross,
                    phase,
                    origin: crate::flat::P2::default(),
                });
            }
        }
        out
    }
}

fn non_empty_material(n: &Node) -> Option<&str> {
    n.fact("material")
        .and_then(Value::text)
        .filter(|t| !t.trim().is_empty())
}

fn is_soft_material(root: &Node, body: &Body) -> bool {
    let mut node = root;
    let start = root.path.len() + 1;
    let mut mat = non_empty_material(node);
    for step in body.path.get(start..).unwrap_or("").split('.') {
        let name = step.split('#').next().unwrap_or("");
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        node = next;
        if let Some(own) = non_empty_material(node) {
            mat = Some(own);
        }
    }
    let Some(text) = mat else {
        return false;
    };
    let low = text.to_lowercase();
    [
        "nbr", "rubber", "cao su", "felt", "phớt", "gioăng", "gasket", "ptfe", "viton", "epdm",
        "silicone", "plastic", "nylon", "pom",
    ]
    .iter()
    .any(|word| low.contains(word))
}

fn resolved_open_spots(root: &Node, names: &[&str]) -> Vec<super::open::Spot> {
    if matches!(
        crate::wrap::sheet_hint(root, "open"),
        Some(Value::Flag(false))
    ) {
        return Vec::new();
    }
    let (spots, _) = super::open::broken(root);
    spots
        .into_iter()
        .filter(|spot| names.is_empty() || names.iter().any(|name| spot.shows(name)))
        .collect()
}

fn has_resolved_open(root: &Node, names: &[&str]) -> bool {
    !resolved_open_spots(root, names).is_empty()
}

fn seat_covered_by_spot(spot: &super::open::Spot, names: &[&str], (at, way): &(V3, V3)) -> bool {
    names.iter().any(|name| {
        spot.shows(name)
            && Camera::named(name).is_some_and(|cam| {
                way.dot(cam.toward).abs() < 1e-6 && spot.piece(&cam, 0.0).holds(cam.flat(*at))
            })
    })
}

fn uncovered_seats<'a>(names: &[&str], seats: &'a [(V3, V3)], axles: &[Axle]) -> Vec<&'a (V3, V3)> {
    let mut turned: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    super::axle::turned(&mut turned, axles, &mut Vec::new());
    let plane = |name: &str| Camera::named(name).map(|camera| best(axles, camera.toward).0);
    let holds = |plane: &Plane, (at, way): &(V3, V3)| {
        (*at - plane.at).dot(plane.toward).abs() < NEAR && way.dot(plane.toward).abs() < 1e-6
    };
    let cuts: Vec<Plane> = turned
        .iter()
        .filter(|name| name.starts_with("section") || name.as_str() == "half")
        .filter_map(|name| plane(name))
        .collect();
    seats
        .iter()
        .filter(|seat| !cuts.iter().any(|cut| holds(cut, seat)))
        .collect()
}

pub(super) fn suppress_extra_for(
    root: &Node,
    names: &[&str],
    auto: Option<bool>,
    seats: &[(V3, V3)],
    axles: &[Axle],
) -> bool {
    if auto == Some(true) || names.len() < 3 {
        return false;
    }
    let has_section = names
        .iter()
        .any(|name| name.starts_with("section") || *name == "half");
    if !has_section {
        return false;
    }
    let spots = resolved_open_spots(root, names);
    if spots.is_empty() {
        return false;
    }
    let open = uncovered_seats(names, seats, axles);
    !open.is_empty()
        && open.iter().all(|seat| {
            spots
                .iter()
                .any(|spot| seat_covered_by_spot(spot, names, seat))
        })
}

pub(super) fn extra(
    root: &Node,
    bodies: &[Body],
    fits: &[super::Size],
    named: Option<&[&str]>,
) -> Option<String> {
    let names = named.filter(|n| !n.is_empty())?;
    let auto = crate::wrap::sheet_hint(root, "auto").and_then(Value::flag);
    let free = crate::wrap::sheet_hint(root, "section_path").is_none() && auto != Some(false);
    if !free || fits.is_empty() {
        return None;
    }
    let seats = super::mate::axes(fits);
    let axles = super::axle::axles(bodies);
    if suppress_extra_for(root, names, auto, &seats, &axles) {
        return None;
    }
    more(names, &seats, &axles)
}

pub(super) fn keep_extra(root: &Node, first: f64, more: f64) -> bool {
    let views = crate::wrap::sheet_hint(root, "views").and_then(|v| match v {
        Value::List(items) => items.iter().map(Value::text).collect::<Option<Vec<_>>>(),
        _ => None,
    });
    let explicit = views.as_deref().is_some_and(|names| {
        names.len() >= 3
            && names
                .iter()
                .any(|n| n.starts_with("section") || *n == "half")
    });
    let has_open = views
        .as_deref()
        .is_some_and(|names| has_resolved_open(root, names));
    !(explicit && has_open && more * 1.5 <= first + 1e-9)
}

pub(super) fn mend(root: &str, names: &[&str], lost: &[super::Size], axles: &[Axle]) -> String {
    let seats = super::mate::axes(lost);
    if let Some(name) = more(names, &seats, axles) {
        return format!("add the view `{name}` to cad.views");
    }
    let first = lost.iter().find_map(|size| match size {
        super::Size::Round { from, to, path, .. } => Some((path, (*to - *from).unit())),
        _ => None,
    });
    let Some((path, way)) = first else {
        return "add a view that cuts across them to cad.views".to_owned();
    };
    let along =
        |name: &&str| Camera::named(name).is_some_and(|camera| way.dot(camera.toward).abs() < 1e-6);
    let view = ["front", "left", "top"]
        .into_iter()
        .find(along)
        .unwrap_or("front");
    let path = path
        .strip_prefix(root)
        .unwrap_or(path)
        .trim_start_matches('.');
    format!("add {{ of = \"{path}\", view = \"{view}\" }} to cad.open")
}

#[cfg(test)]
#[path = "hatch.test.rs"]
mod tests;
