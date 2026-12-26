use std::fmt::Write as _;

use arc_cad::{Camera, Ink, P2, Pass, Path2};
use arc_solid::V3;

use crate::holes::{Hole, Seat, holes};
use crate::ink::arc;
use crate::proof::{Guess, Shot};
use crate::ring::{Area, Hand, NEAR, Ring, moved};
use crate::view::{Layout, View, cameras};
use crate::write::{Listed, Pen, cost, list, trail, wrapped};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Setup {
    pub(crate) face: usize,
    pub(crate) hand: Hand,
    pub(crate) layout: Layout,
    pub(crate) etch: bool,
}

pub(crate) struct World<'v> {
    pub(crate) views: &'v [View],
    pub(crate) cameras: Vec<Option<Camera>>,
    pub(crate) low: V3,
    pub(crate) high: V3,
}

impl World<'_> {
    pub(crate) fn real(&self, view: usize, p: P2) -> Option<V3> {
        let (own, camera) = self.views.get(view).zip(*self.cameras.get(view)?)?;
        let side = |way: V3, from: f64, to: f64| {
            let ends = (way.dot(self.low), way.dot(self.high));
            ends.0.min(ends.1) - from + to
        };
        let u = side(camera.right, own.area.low.x, p.x);
        let v = side(camera.up, own.area.low.y, p.y);
        Some(camera.right * u + camera.up * v)
    }

    pub(crate) fn span(&self, skip: usize, at: V3, way: V3, r: f64) -> Option<(f64, f64)> {
        let mut found: Option<(f64, f64)> = None;
        for (index, view) in self.views.iter().enumerate() {
            let Some(Some(camera)) = self.cameras.get(index) else {
                continue;
            };
            if index == skip || camera.toward.dot(way).abs() > 0.5 {
                continue;
            }
            let side = camera.toward.cross(way);
            let middle = side.dot(at);
            let mut walls = [Vec::new(), Vec::new()];
            for stroke in &view.strokes {
                let Path2::Line(a, b) = stroke.path else {
                    continue;
                };
                let Some((a, b)) = self.real(index, a).zip(self.real(index, b)) else {
                    continue;
                };
                let (from, to) = (way.dot(a), way.dot(b));
                for (wall, sign) in walls.iter_mut().zip([-1.0, 1.0]) {
                    let near = |p: V3| (side.dot(p) - middle - sign * r).abs() < 2.0 * NEAR;
                    if near(a) && near(b) && (from - to).abs() > NEAR {
                        wall.push((from.min(to), from.max(to)));
                    }
                }
            }
            let [one, two] =
                walls.map(|wall| wall.into_iter().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))));
            if let Some((one, two)) = one.zip(two)
                && (one.0 - two.0).abs() < 5.0 * NEAR
                && (one.1 - two.1).abs() < 5.0 * NEAR
            {
                found = Some(found.map_or(one, |old| {
                    if one.1 - one.0 < old.1 - old.0 {
                        one
                    } else {
                        old
                    }
                }));
            }
        }
        found
    }
}

fn origin(view: &View, ring: &Ring) -> P2 {
    let mut spots: Vec<P2> = Vec::new();
    let mut corners: Vec<P2> = Vec::new();
    for own in std::iter::once(ring).chain(&view.shapes.rings) {
        for path in &own.paths {
            match path {
                Path2::Arc { center, .. } => spots.push(*center),
                other => corners.extend([other.at(0.0), other.at(1.0)]),
            }
        }
    }
    let mut choices = vec![view.area.middle(), view.area.low];
    choices.extend(&spots);
    let round = ring.disc().map(|(at, _)| at);
    if let Some(at) = round {
        return at;
    }
    spots.extend(corners);
    choices
        .into_iter()
        .map(|o| {
            let moved: Vec<P2> = spots.iter().map(|p| p.shift(-o.x, -o.y)).collect();
            (cost(&moved), o)
        })
        .min_by_key(|(cost, _)| *cost)
        .map_or(view.area.low, |(_, o)| o)
}

pub(crate) fn boxed(ring: &Ring) -> Option<(Area, f64)> {
    let own = ring.extent()?;
    let mut round = None;
    for path in &ring.paths {
        match path {
            Path2::Line(a, b) => {
                if (a.x - b.x).abs() > 1e-4 && (a.y - b.y).abs() > 1e-4 {
                    return None;
                }
            }
            Path2::Arc { radius, sweep, .. } => {
                let r = *round.get_or_insert(*radius);
                let quarter = std::f64::consts::FRAC_PI_2;
                if (r - radius).abs() > NEAR || (sweep - quarter).abs() > 1e-3 {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let wanted = if round.is_some() { 8 } else { 4 };
    (ring.paths.len() == wanted).then_some((own, round.unwrap_or(0.0)))
}

fn chains(paths: &[Path2]) -> Vec<Vec<Path2>> {
    let mut left = paths.to_vec();
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut row = vec![first];
        while let Some((index, turned)) = row.last().and_then(|last| {
            let end = last.at(1.0);
            let touching = |p: P2| p.to(end) < NEAR;
            let busy = left
                .iter()
                .filter(|path| touching(path.at(0.0)) || touching(path.at(1.0)))
                .count();
            (busy == 1).then(|| {
                left.iter().enumerate().find_map(|(index, path)| {
                    if touching(path.at(0.0)) {
                        Some((index, false))
                    } else {
                        touching(path.at(1.0)).then_some((index, true))
                    }
                })
            })?
        }) {
            let next = left.swap_remove(index);
            row.push(if turned {
                crate::ring::back(&next)
            } else {
                next
            });
        }
        out.push(row);
    }
    out.reverse();
    out
}

pub(crate) fn named(camera: &Camera) -> Option<&'static str> {
    arc_cad::VIEWS
        .into_iter()
        .filter(|name| !["section", "section_top", "half", "iso"].contains(name))
        .find(|name| {
            Camera::named(name).is_some_and(|own| {
                (own.right - camera.right).size() < 1e-6 && (own.up - camera.up).size() < 1e-6
            })
        })
}

struct Body {
    text: String,
    list: Option<Listed>,
    solids: usize,
}

impl Body {
    fn line(&mut self, text: &str) {
        if writeln!(self.text, "  {text}").is_err() {
            self.text.clear();
        }
    }
}

pub(crate) const STAND: &str = "in thickness = 1 mm";
pub(crate) const OPEN: &str = "in thickness: length";

struct Etch {
    paths: Vec<Path2>,
    thin: bool,
    open: bool,
}

struct Draft<'d> {
    views: &'d [View],
    cameras: Vec<Option<Camera>>,
    pen: &'d Pen,
    setup: Setup,
    origin: P2,
    own: Ring,
    length: f64,
    side: bool,
}

impl Draft<'_> {
    fn place(&self, p: P2) -> P2 {
        let x = p.x - self.origin.x;
        let x = if self.setup.hand == Hand::Mirror {
            -x
        } else {
            x
        };
        P2::new(x, p.y - self.origin.y)
    }

    fn shape(&self, body: &mut Body) -> Option<()> {
        let pen = self.pen;
        let centred = boxed(&self.own).filter(|(area, _)| area.middle().to(P2::default()) < 1e-3);
        if let Some((area, round)) = centred {
            let round = if round > 0.0 {
                format!(", round = {}", pen.size(round))
            } else {
                String::new()
            };
            body.line(&format!(
                "body = block {{ length = thickness, width = {}, height = {}{round} }}",
                pen.size(area.wide()),
                pen.size(area.high())
            ));
        } else if let Some((_, r)) = self.own.disc() {
            body.line(&format!(
                "body = cylinder {{ d = {}, length = thickness }}",
                pen.across(2.0 * r)
            ));
        } else {
            let listed = list(&self.own, pen);
            body.line(&format!(
                "body = extrude {{ length = thickness, outline = {} }}",
                wrapped(&listed.items)
            ));
            body.list = Some(listed);
        }
        Some(())
    }

    fn inner(&self, world: &World<'_>, etched: &mut Vec<Etch>) -> Option<Vec<Hole>> {
        let face = self.views.get(self.setup.face)?;
        let main = face.outline()?;
        let mut found: Vec<Hole> = Vec::new();
        let mut broken: Vec<Path2> = Vec::new();
        let mut rings: Vec<(usize, &Ring)> = face.shapes.rings.iter().enumerate().collect();
        rings.retain(|(index, _)| *index != main);
        let wide = |ring: &Ring| ring.extent().map_or(0.0, Area::wide);
        rings.sort_by(|a, b| wide(b.1).total_cmp(&wide(a.1)));
        let around = |outer: &Ring, inner: Area| {
            outer.extent().is_some_and(|own| {
                own.holds(inner.low) && own.holds(inner.high) && own.wide() > inner.wide() + NEAR
            })
        };
        let go = |p: P2| self.place(p);
        for (_, ring) in &rings {
            let made = ring.mapped(&go, self.setup.hand);
            if !ring.plain {
                broken.extend(made.paths);
                continue;
            }
            let spot = made.extent()?;
            let at = V3::new(0.0, spot.middle().x, spot.middle().y);
            let span = [spot.wide(), spot.high()]
                .into_iter()
                .find_map(|size| world.span(self.setup.face, at, V3::X, size / 2.0));
            let holds = rings
                .iter()
                .any(|(_, one)| one.extent().is_some_and(|own| around(ring, own)));
            let held = found.iter().any(|hole| {
                hole.from < NEAR && hole.to > self.length - NEAR && around(&hole.ring, spot)
            });
            if held || span.is_none() && (holds || self.setup.etch && self.side) {
                etched.push(Etch {
                    paths: made.paths,
                    thin: false,
                    open: false,
                });
                continue;
            }
            let (from, to) = span.unwrap_or((0.0, self.length));
            found.push(Hole {
                ring: made,
                from,
                to,
                seat: Seat::Face,
            });
        }
        let loose = face.shapes.loose.clone();
        for (paths, thin) in [(loose, false), (face.paths(Ink::Thin), true)] {
            let mut paths: Vec<Path2> = paths
                .iter()
                .map(|path| moved(path, &go, self.setup.hand))
                .collect();
            if !thin {
                paths.append(&mut broken);
            }
            etched.extend(chains(&paths).into_iter().map(|paths| Etch {
                paths,
                thin,
                open: true,
            }));
        }
        Some(found)
    }

    fn across(&self, world: &World<'_>) -> Vec<Hole> {
        let mut found = Vec::new();
        for (index, view) in self.views.iter().enumerate() {
            let Some(Some(camera)) = self.cameras.get(index) else {
                continue;
            };
            let way = camera.toward;
            if index == self.setup.face || !view.fills.is_empty() || way.x.abs() > 0.5 {
                continue;
            }
            let discs = view.shapes.rings.iter().filter(|ring| ring.plain);
            for (center, r) in discs.filter_map(Ring::disc) {
                let Some(at) = world.real(index, center) else {
                    continue;
                };
                let ends = (way.dot(world.low), way.dot(world.high));
                let whole = (ends.0.min(ends.1), ends.0.max(ends.1));
                let (from, to) = world.span(index, at, way, r).unwrap_or(whole);
                let disc = arc(P2::new(at.y, at.z), r, 0.0, std::f64::consts::TAU);
                found.push(Hole {
                    ring: Ring {
                        paths: vec![disc],
                        plain: true,
                    },
                    from,
                    to,
                    seat: Seat::Side {
                        x: at.x,
                        way: P2::new(way.y, way.z),
                    },
                });
            }
        }
        found
    }

    fn lines(&self, etched: &[Etch]) -> Option<String> {
        let flat = self
            .views
            .iter()
            .enumerate()
            .all(|(index, view)| index == self.setup.face || view.shapes.loose.is_empty());
        if !(flat || self.setup.etch) || etched.is_empty() {
            return None;
        }
        let known = |path: &Path2| matches!(path, Path2::Line(..) | Path2::Arc { .. });
        let rows: Vec<String> = etched
            .iter()
            .filter(|etch| etch.paths.iter().all(known))
            .map(|etch| {
                let thin = if etch.thin { ", thin = true" } else { "" };
                if etch.open {
                    let items = trail(&etch.paths, self.pen);
                    return format!("    {{ outline = [{items}], open = true{thin} }}");
                }
                let ring = Ring {
                    paths: etch.paths.clone(),
                    plain: false,
                };
                let items = list(&ring, self.pen).items.join(", ");
                format!("    {{ outline = [{items}]{thin} }}")
            })
            .collect();
        Some(format!("lines = [\n{}\n  ]", rows.join(",\n")))
    }

    fn hints(&self, etched: &[Etch]) -> String {
        let mut order: Vec<&str> = self
            .views
            .iter()
            .zip(&self.cameras)
            .filter(|(view, _)| view.fills.is_empty())
            .filter_map(|(_, camera)| named(camera.as_ref()?))
            .collect();
        order.sort_by_key(|name| arc_cad::VIEWS.iter().position(|known| known == name));
        order.dedup();
        let turned = self
            .cameras
            .iter()
            .flatten()
            .any(|camera| named(camera).is_none());
        let mut hints = Vec::new();
        if !order.is_empty() && !turned {
            let quoted: Vec<String> = order.iter().map(|name| format!("\"{name}\"")).collect();
            hints.push(format!("views = [{}]", quoted.join(", ")));
        }
        if self.setup.layout == Layout::Third && order.len() > 1 {
            hints.push("projection = \"third\"".to_owned());
        }
        hints.extend(self.lines(etched));
        hints.join(", ")
    }
}

fn depth(views: &[View], cameras: &[Option<Camera>]) -> Option<f64> {
    views.iter().zip(cameras).find_map(|(view, camera)| {
        let camera = camera.as_ref()?;
        if camera.right.x.abs() > 0.5 {
            Some(view.area.wide())
        } else {
            (camera.up.x.abs() > 0.5).then(|| view.area.high())
        }
    })
}

pub(crate) fn guess(
    head: &str,
    views: &[View],
    pen: &Pen,
    setup: Setup,
    stated: Option<f64>,
) -> Option<Guess> {
    let face = views.get(setup.face)?;
    let ring = face.shapes.rings.get(face.outline()?)?;
    let name = if setup.hand == Hand::Mirror {
        "left"
    } else {
        "right"
    };
    let cameras = cameras(views, setup.face, Camera::named(name)?, setup.layout);
    let seen = depth(views, &cameras);
    let mut draft = Draft {
        views,
        cameras,
        pen,
        setup,
        origin: origin(face, ring),
        own: ring.clone(),
        length: seen.or(stated).unwrap_or(1.0),
        side: seen.is_some(),
    };
    draft.own = ring.mapped(&|p| draft.place(p), setup.hand);
    let reach = draft.own.extent()?;
    let mut said = Vec::new();
    let mut body = Body {
        text: String::new(),
        list: None,
        solids: 1,
    };
    if seen.or(stated).is_none() {
        said.push(
            "thickness: not on the sheet; give it a value after `in thickness` before you use the part"
                .to_owned(),
        );
        body.line(STAND);
    } else {
        body.line(&format!("thickness = {}", pen.size(draft.length)));
    }
    body.text.push('\n');
    draft.shape(&mut body)?;
    let world = World {
        views,
        cameras: draft.cameras.clone(),
        low: V3::new(0.0, reach.low.x, reach.low.y),
        high: V3::new(draft.length, reach.high.x, reach.high.y),
    };
    let mut etched = Vec::new();
    let mut found = draft.inner(&world, &mut etched)?;
    found.extend(draft.across(&world));
    let size = (draft.length, "thickness");
    let cuts = holes(&found, pen, size, &draft.own, body.list.as_ref());
    body.solids += cuts.solids;
    if !cuts.text.is_empty() {
        body.text.push('\n');
        body.text.push_str(&cuts.text);
    }
    let hints = draft.hints(&etched);
    if !hints.is_empty() {
        body.text.push('\n');
        body.line(&format!("cad = {{ {hints} }}"));
    }
    let head = if cuts.library {
        head.replacen("\n\n", "\n\nuse std/hole\n\n", 1)
    } else {
        head.to_owned()
    };
    let shots = views
        .iter()
        .zip(&draft.cameras)
        .enumerate()
        .filter_map(|(index, (view, camera))| {
            let cut = !view.fills.is_empty();
            Some(Shot {
                view: index,
                camera: (*camera)?,
                cut: cut.then(|| Pass::Section(V3::default())),
            })
        })
        .collect();
    Some(Guess {
        text: format!("{head}{}}}\n", body.text),
        shots,
        said,
        solids: body.solids,
    })
}
