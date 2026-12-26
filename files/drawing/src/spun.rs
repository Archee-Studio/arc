use std::fmt::Write as _;

use arc_cad::{Camera, Ink, P2, Pass, Path2};
use arc_solid::V3;

use crate::groove::{Cut, cuts, key, keyed};
use crate::holes::pattern;
use crate::lathe::{Span, Step, Trim, Wall, envelope, ring, steps};
use crate::prism::{World, named};
use crate::proof::{Guess, Shot};
use crate::ring::{Hand, NEAR, moved};
use crate::view::{Layout, View, cameras};
use crate::write::{Pen, list, wrapped};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Turned {
    pub(crate) main: usize,
    pub(crate) upright: bool,
    pub(crate) layout: Layout,
    pub(crate) whole: bool,
}

struct Text {
    body: String,
    solids: usize,
    uses: Vec<&'static str>,
}

impl Text {
    fn line(&mut self, text: &str) {
        if writeln!(self.body, "  {text}").is_err() {
            self.body.clear();
        }
    }

    fn library(&mut self, name: &'static str) {
        if !self.uses.contains(&name) {
            self.uses.push(name);
        }
    }
}

fn halves(view: &View, paths: &[Path2]) -> [Vec<Path2>; 2] {
    let (x, axis) = (view.area.low.x, view.area.middle().y);
    [Hand::Same, Hand::Mirror].map(|hand| {
        let go = |p: P2| {
            P2::new(
                p.x - x,
                if hand == Hand::Mirror {
                    axis - p.y
                } else {
                    p.y - axis
                },
            )
        };
        paths.iter().map(|path| moved(path, &go, hand)).collect()
    })
}

fn height(spans: &[Span], x: f64) -> f64 {
    spans
        .iter()
        .find(|span| x > span.a.x && x < span.b.x)
        .map_or(0.0, |span| {
            let t = (x - span.a.x) / (span.b.x - span.a.x);
            (span.b.y - span.a.y).mul_add(t, span.a.y)
        })
}

fn outside(view: &View) -> [Vec<Span>; 2] {
    let top = |_: f64, here: &[(f64, usize, f64)]| {
        here.iter()
            .filter(|(y, ..)| *y > NEAR)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, index, side)| (*index, *side))
    };
    halves(view, &view.paths(Ink::Outline)).map(|paths| envelope(&paths, &top))
}

fn inside(view: &View, whole: &View) -> Vec<Span> {
    let edges: Vec<Path2> = view.fills.iter().flatten().flatten().cloned().collect();
    if edges.is_empty() {
        let [upper, lower] = halves(whole, &whole.paths(Ink::Hidden));
        let pick = |x: f64, here: &[(f64, usize, f64)]| {
            let twin = |y: f64| {
                lower
                    .iter()
                    .any(|path| crate::ring::far(path, P2::new(x, y)) < 2.0 * NEAR)
            };
            here.iter()
                .filter(|(y, ..)| *y > NEAR && twin(*y))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, index, side)| (*index, *side))
        };
        return envelope(&upper, &pick);
    }
    let open = |_: f64, here: &[(f64, usize, f64)]| {
        let above = here.iter().filter(|(y, ..)| *y > 1e-4).count();
        if above % 2 == 1 || above == 0 {
            return None;
        }
        here.iter()
            .filter(|(y, ..)| *y > 1e-4)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, index, side)| (*index, *side))
    };
    let [upper, lower] = halves(view, &edges).map(|paths| envelope(&paths, &open));
    let size = |spans: &[Span]| -> f64 {
        spans
            .iter()
            .map(|span| (span.b.x - span.a.x) * (span.a.y + span.b.y))
            .sum()
    };
    if size(&upper) <= size(&lower) {
        upper
    } else {
        lower
    }
}

fn fields(
    step: &Step,
    pen: &Pen,
    common: &[(&'static str, f64, &'static str)],
    cut: &str,
) -> String {
    let length = pen.size(step.to - step.from);
    if let Some(end) = step.end {
        return format!(
            "cone {{ d = {}, d_end = {}, length = {length}{cut} }}",
            pen.size(step.d),
            pen.size(end)
        );
    }
    let mut out = format!("cylinder {{ d = {}, length = {length}", pen.across(step.d));
    for Trim { name, size, angle } in &step.trims {
        let shared = |(kind, known, _): &&(&str, f64, &str)| {
            angle.is_none() && name.ends_with(kind) && (known - size).abs() < NEAR
        };
        let word = match (common.iter().find(shared), angle) {
            (Some((_, _, word)), _) => (*word).to_owned(),
            (None, Some(angle)) => format!("[{}, {angle} deg]", pen.size(*size)),
            (None, None) => pen.size(*size),
        };
        for part in [", ", name, " = ", &word] {
            out.push_str(part);
        }
    }
    format!("{out}{cut} }}")
}

fn shared(steps: &[&Step]) -> Vec<(&'static str, f64, &'static str)> {
    let mut out = Vec::new();
    for (kind, word) in [("chamfer", "edge"), ("fillet", "blend"), ("round", "soft")] {
        let sizes: Vec<f64> = steps
            .iter()
            .flat_map(|step| &step.trims)
            .filter(|trim| trim.angle.is_none() && trim.name.ends_with(kind))
            .map(|trim| trim.size)
            .collect();
        let count = |size: f64| {
            sizes
                .iter()
                .filter(|own| (*own - size).abs() < NEAR)
                .count()
        };
        let best = sizes.iter().copied().max_by_key(|size| count(*size));
        if let Some(size) = best.filter(|size| count(*size) > 1) {
            out.push((kind, size, word));
        }
    }
    out
}

fn stepped(text: &mut Text, outer: &[Step], bore: &[Step], pen: &Pen) -> Vec<(String, f64, f64)> {
    let all: Vec<&Step> = outer.iter().chain(bore).collect();
    let common = shared(&all);
    for (_, size, word) in &common {
        text.line(&format!("in {word} = {}", pen.size(*size)));
    }
    if !common.is_empty() {
        text.body.push('\n');
    }
    let name = |index: usize| {
        if outer.len() == 1 {
            "body".to_owned()
        } else {
            format!("step{}", index + 1)
        }
    };
    let mut made = Vec::new();
    for (index, step) in outer.iter().enumerate() {
        text.line(&format!(
            "{} = {}",
            name(index),
            fields(step, pen, &common, "")
        ));
        made.push((name(index), step.from, step.to));
    }
    if outer.len() > 1 {
        let names: Vec<String> = (0..outer.len()).map(name).collect();
        text.line(&format!("join {}", names.join(", ")));
    }
    text.solids += outer.len() + bore.len();
    if bore.is_empty() {
        return made;
    }
    text.body.push('\n');
    let mut runs: Vec<Vec<(String, f64)>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for (index, step) in bore.iter().enumerate() {
        let name = if bore.len() == 1 {
            "bore".to_owned()
        } else {
            format!("bore{}", index + 1)
        };
        text.line(&format!(
            "{name} = {}",
            fields(step, pen, &common, ", cut = true")
        ));
        match runs.last_mut().filter(|_| (step.from - end).abs() < NEAR) {
            Some(run) => run.push((name, step.from)),
            None => runs.push(vec![(name, step.from)]),
        }
        end = step.to;
    }
    let first = name(0);
    for run in &runs {
        let Some((head, at)) = run.first() else {
            continue;
        };
        let place = if at.abs() < NEAR {
            String::new()
        } else {
            format!(" {{ at = {} }}", pen.size(*at))
        };
        text.line(&format!("join {head} on {first}{place}"));
        if run.len() > 1 {
            let names: Vec<&str> = run.iter().map(|(name, _)| name.as_str()).collect();
            text.line(&format!("join {}", names.join(", ")));
        }
    }
    made
}

fn grooves(
    text: &mut Text,
    found: &[Cut<'_>],
    made: &[(String, f64, f64)],
    pen: &Pen,
    said: &mut Vec<String>,
) {
    let many = found.len() > 1;
    for (index, cut) in found.iter().enumerate() {
        let host = made
            .iter()
            .find(|(_, from, to)| cut.from > from - NEAR && cut.to < to + NEAR);
        let Some((host, from, _)) = host else {
            said.push(format!(
                "left out: a groove from {} to {} that crosses a shoulder",
                pen.size(cut.from),
                pen.size(cut.to)
            ));
            continue;
        };
        let name = if many {
            format!("slot{}", index + 1)
        } else {
            "slot".to_owned()
        };
        let length = cut.to - cut.from;
        let at = pen.size(cut.from - from);
        let around = if cut.around.abs() < 1e-3 {
            String::new()
        } else {
            format!(", around = {} deg", crate::write::number(cut.around))
        };
        let table = keyed(2.0 * cut.r);
        let same = table.is_some_and(|(width, depth)| {
            (width - cut.width).abs() < NEAR
                && cut.depth.is_none_or(|own| (own - depth).abs() < NEAR)
        });
        if cut.round && same {
            text.library("std/key");
            let d = if host == "body" || host.starts_with("step") {
                format!("{host}.d")
            } else {
                pen.size(2.0 * cut.r)
            };
            if let Some(row) = key(&name, &d, &pen.size(length)) {
                text.line(&row);
            }
            if cut.depth.is_none() {
                said.push(format!(
                    "depth of {name}: not on the sheet, taken from the key table of std/key"
                ));
            }
        } else if let Some(depth) = cut.depth {
            if cut.round {
                text.library("std/hole");
                text.line(&format!(
                    "{name} = slot {{ width = {}, length = {}, depth = {} }}",
                    pen.size(cut.width),
                    pen.size(length),
                    pen.size(depth)
                ));
            } else {
                text.line(&format!(
                    "{name} = block {{ length = {}, width = {}, height = {}, cut = true }}",
                    pen.size(depth),
                    pen.size(length),
                    pen.size(cut.width)
                ));
            }
        } else {
            said.push(format!(
                "left out: a groove {} wide and {} long, because no view gives its depth",
                pen.size(cut.width),
                pen.size(length)
            ));
            continue;
        }
        let at = if cut.round {
            at
        } else {
            pen.size(f64::midpoint(cut.from, cut.to) - from)
        };
        text.line(&format!(
            "join {name} in {host}.side {{ at = {at}{around} }}"
        ));
        text.solids += 1;
    }
}

fn drilled(
    text: &mut Text,
    world: &World<'_>,
    skip: usize,
    made: &[(String, f64, f64)],
    pen: &Pen,
) {
    let mut groups: Vec<(f64, f64, f64, f64, Vec<P2>)> = Vec::new();
    for (index, view) in world.views.iter().enumerate() {
        let Some(Some(camera)) = world.cameras.get(index) else {
            continue;
        };
        if index == skip || camera.toward.x.abs() < 0.5 {
            continue;
        }
        for hole in view.shapes.rings.iter().filter(|ring| ring.plain) {
            let Some((center, r)) = hole.disc() else {
                continue;
            };
            let Some(at) = world.real(index, center) else {
                continue;
            };
            let spot = P2::new(at.y, at.z);
            let pitch = spot.to(P2::default());
            if pitch < NEAR {
                continue;
            }
            let (from, to) = world
                .span(index, at, V3::X, r)
                .unwrap_or((world.low.x, world.high.x));
            let same = groups.iter_mut().find(|(own, a, b, far, _)| {
                (*own - r).abs() < NEAR
                    && (*a - from).abs() < 5.0 * NEAR
                    && (*b - to).abs() < 5.0 * NEAR
                    && (*far - pitch).abs() < 2.0 * NEAR
            });
            match same {
                Some((.., spots)) if spots.iter().any(|known| known.to(spot) < NEAR) => {}
                Some((.., spots)) => spots.push(spot),
                None => groups.push((r, from, to, pitch, vec![spot])),
            }
        }
    }
    groups.sort_by(|a, b| a.3.total_cmp(&b.3).then(a.0.total_cmp(&b.0)));
    let pitched: Vec<_> = groups
        .into_iter()
        .flat_map(|(r, from, to, pitch, spots)| {
            if spots.len() < 2 || pattern(pen, &spots).is_some() {
                vec![(r, from, to, pitch, spots)]
            } else {
                spots
                    .into_iter()
                    .map(|spot| (r, from, to, pitch, vec![spot]))
                    .collect()
            }
        })
        .collect();
    let many = pitched.len() > 1;
    for (index, (r, from, to, _, spots)) in pitched.iter().enumerate() {
        let end = made.iter().find(|(_, _, x)| (x - to).abs() < 5.0 * NEAR);
        let start = made.iter().find(|(_, x, _)| (x - from).abs() < 5.0 * NEAR);
        let (host, flip) = match (end, start) {
            (Some((name, ..)), _) => (format!("{name}.end"), 1.0),
            (None, Some((name, ..))) => (format!("{name}.start"), -1.0),
            _ => continue,
        };
        let spots: Vec<P2> = spots.iter().map(|p| P2::new(p.x, p.y * flip)).collect();
        let name = if many {
            format!("holes{}", index + 1)
        } else {
            "holes".to_owned()
        };
        text.library("std/hole");
        text.line(&format!(
            "{name} = hole {{ d = {}, depth = {} }}",
            pen.across(2.0 * r),
            pen.size(to - from)
        ));
        let place = pattern(pen, &spots).unwrap_or_default();
        text.line(&format!("join {name} in {host}{place}"));
        text.solids += 1;
    }
}

pub(crate) fn guess(head: &str, views: &[View], pen: &Pen, setup: Turned) -> Option<Guess> {
    let main = views.get(setup.main)?;
    let shape = main.shapes.rings.get(main.outline()?)?;
    if shape.disc().is_some() || !main.axial() {
        return None;
    }
    let camera = Camera::named("front")?;
    let cameras = cameras(views, setup.main, camera, setup.layout);
    let same = |index: usize| {
        cameras
            .get(index)
            .copied()
            .flatten()
            .is_some_and(|own| (own.toward - camera.toward).size() < 1e-6)
    };
    let cut = (0..views.len())
        .filter(|index| same(*index))
        .filter_map(|index| views.get(index))
        .find(|view| !view.fills.is_empty())
        .unwrap_or(main);
    let [upper, lower] = outside(main);
    let size = |spans: &[Span]| -> f64 {
        spans
            .iter()
            .map(|span| (span.b.x - span.a.x) * (span.a.y + span.b.y))
            .sum()
    };
    let top = size(&upper) < size(&lower);
    let (outer, other) = if !top { (upper, lower) } else { (lower, upper) };
    let length = main.area.wide();
    let reach: f64 = outer.iter().map(|span| span.b.x - span.a.x).sum();
    if (reach - length).abs() > 10.0 * NEAR {
        return None;
    }
    let bore = inside(cut, main);
    let mut text = Text {
        body: String::new(),
        solids: 0,
        uses: Vec::new(),
    };
    let mut said = Vec::new();
    let plain = if setup.whole {
        None
    } else {
        steps(&outer, Wall::Outer).zip(steps(&bore, Wall::Bore))
    };
    let made = if let Some((outer, bore)) = plain {
        stepped(&mut text, &outer, &bore, pen)
    } else {
        let ring = ring(&outer, &bore)?;
        let listed = list(&ring, pen);
        text.line(&format!(
            "body = revolve {{ outline = {} }}",
            wrapped(&listed.items)
        ));
        text.solids += 1;
        vec![("body".to_owned(), 0.0, length)]
    };
    let side = main.area.high() / 2.0;
    let world = World {
        views,
        cameras: cameras.clone(),
        low: V3::new(0.0, -side, -side),
        high: V3::new(length, side, side),
    };
    text.body.push('\n');
    let ends: Vec<&View> = views
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != setup.main && !same(*index))
        .map(|(_, view)| view)
        .collect();
    let radius = |x: f64| height(&outer, x);
    let notch = |x: f64| height(&outer, x) - height(&other, x);
    let around = if top { 0.0 } else { 180.0 };
    let found = cuts(main, &ends, &radius, &notch, around);
    grooves(&mut text, &found, &made, pen, &mut said);
    drilled(&mut text, &world, setup.main, &made, pen);
    let mut shots = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut across: Vec<f64> = Vec::new();
    for (index, view) in views.iter().enumerate() {
        let filled = !view.fills.is_empty();
        let own = cameras.get(index).copied().flatten();
        if let Some(own) = own.filter(|own| !filled || own.toward.x.abs() < 0.5) {
            shots.push(Shot {
                view: index,
                camera: own,
                cut: filled.then(|| Pass::Section(V3::default())),
            });
            names.extend(match named(&own) {
                Some("front") if filled => Some("section"),
                Some("top") if filled => Some("section_top"),
                other => other,
            });
        } else if filled
            && let Some(cut) = found
                .iter()
                .find(|cut| cut.view.is_some_and(|own| std::ptr::eq(own, view)))
            && let Some(left) = Camera::named("left")
        {
            let x = f64::midpoint(cut.from, cut.to);
            across.push(x);
            shots.push(Shot {
                view: index,
                camera: left,
                cut: Some(Pass::Slice(V3::X * x)),
            });
        }
    }
    names.sort_by_key(|name| arc_cad::VIEWS.iter().position(|known| known == name));
    names.dedup();
    let mut hints = Vec::new();
    if names != ["front"] || across.is_empty() {
        let quoted: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
        hints.push(format!("views = [{}]", quoted.join(", ")));
        if !across.is_empty() {
            let places: Vec<String> = across.iter().map(|x| pen.size(*x)).collect();
            hints.push(format!("sections = [{}]", places.join(", ")));
        }
    }
    if setup.layout == Layout::Third {
        hints.push("projection = \"third\"".to_owned());
    }
    if setup.upright {
        hints.push("turn = -90 deg".to_owned());
    }
    if !hints.is_empty() {
        text.body.push('\n');
        text.line(&format!("cad = {{ {} }}", hints.join(", ")));
    }
    let uses: String = text
        .uses
        .iter()
        .map(|name| format!("use {name}\n"))
        .collect();
    let head = if uses.is_empty() {
        head.to_owned()
    } else {
        head.replacen("\n\n", &format!("\n\n{uses}\n"), 1)
    };
    let body = text.body.replace("\n\n\n", "\n\n");
    Some(Guess {
        text: format!("{head}{}\n}}\n", body.trim_end()),
        shots,
        said,
        solids: text.solids,
    })
}
