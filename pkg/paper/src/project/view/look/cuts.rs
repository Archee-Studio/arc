use std::cell::RefCell;

use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Box3, Leaf, Shape, V3};

use crate::project::hatch;
use crate::project::hatch::etch;
pub(crate) use crate::project::hatch::etch::Etch;
pub(crate) use crate::ink::flat::Box2;
use crate::layout::sheet::{View, letter};
use crate::layout::table::block::label;
use crate::project::part::fastener;
pub(crate) use crate::project::part::fastener::Hex;
pub(crate) use crate::project::part::helix::{Helix, Sight};
use crate::project::part::knurl;
use crate::project::part::rolling;
pub(crate) use crate::project::part::rolling::Rolling;
use crate::project::part::thread;
pub(crate) use crate::project::part::thread::{Look, Thread};
use crate::project::view::camera::Camera;
use crate::project::view::keep::{astride, auto_sliced, eased, kept, opened, yielded};
use crate::project::view::lines;
use crate::project::view::look::memo::{Cut, Key, Plain};
use crate::project::view::open;
use crate::project::view::open::{Made, Mode, Piece, Spot, matches_prefix};
use crate::ink::flat::{Ink, Path2};
use crate::project::view::sight::{Plane, Scene, see};
use crate::project::view::window;

pub(crate) const DEEP: f64 = 0.3;
const CLEAR: f64 = 0.7;
const AXLE: f64 = 2.0;
pub(crate) const UNNAMED: &str = "SECTION";
const LIFTED: f64 = 1.0;
const LID: f64 = 0.3;

pub(crate) fn lifted(root: &Node, (bodies, keep): (&[Body], &[bool]), plane: Plane) -> Option<String> {
    let across = |own: &Box3| {
        let V3 { x, y, z } = own.size();
        let V3 { x: a, y: b, z: c } = plane.toward;
        (y * z * a.abs()).max(x * z * b.abs()).max(x * y * c.abs())
    };
    let reach = |body: &Body| {
        let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
        solid.map(|leaf| leaf.bounds).reduce(|a, b| a.joined(&b))
    };
    let all = bodies.iter().filter_map(reach).reduce(|a, b| a.joined(&b))?;
    let lids = bodies.iter().zip(keep).filter(|(_, keep)| !**keep);
    let lids = lids.filter_map(|(body, _)| {
        let own = reach(body)?;
        let middle = own.low + own.size() * 0.5;
        let V3 { x, y, z } = own.size();
        let V3 { x: a, y: b, z: c } = plane.toward;
        let half = 0.5 * (x * a.abs() + y * b.abs() + z * c.abs());
        let near = (middle - plane.at).dot(plane.toward) - half;
        (near.abs() < LIFTED && across(&own) > LID * across(&all)).then(|| (body, across(&own)))
    });
    let (lid, _) = lids.max_by(|a, b| a.1.total_cmp(&b.1))?;
    let path = lid.path.split('#').next()?;
    let node = root.find(path.get(root.path.len() + 1..)?)?;
    Some(format!("{} removed", label(node)))
}

pub(crate) fn body_material(root: &Node, body: &Body) -> Option<String> {
    let start = root.path.len() + 1;
    let path = body.path.split('#').next().unwrap_or("");
    let mut local = path.get(start..).unwrap_or("");
    let mut node = root.find(local).unwrap_or(root);
    loop {
        if let Some(text) = node.fact("material").and_then(Value::text)
            && !text.trim().is_empty()
        {
            return Some(text.to_owned());
        }
        let Some((upper, _)) = local.rsplit_once('.') else {
            break;
        };
        let Some(parent) = root.find(upper) else {
            break;
        };
        (local, node) = (upper, parent);
    }
    root.fact("material")
        .and_then(Value::text)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

pub(crate) fn solid(body: &Body) -> bool {
    let Some(first) = body.leaves.iter().find(|leaf| !leaf.cut) else {
        return false;
    };
    let mut reach: Option<Box3> = None;
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let pose = first.back.then(&leaf.pose);
        let on = pose.x.x.abs() > 1.0 - 1e-9 && pose.at.y.hypot(pose.at.z) < 1e-6;
        let full = matches!(leaf.shape, Shape::Turn { .. })
            && leaf.shape.outline().bounds().0.1.abs() < 1e-6;
        if !on || !full {
            return false;
        }
        let own = leaf.shape.bounds().moved(&pose);
        reach = Some(reach.map_or(own, |known| known.joined(&own)));
    }
    reach.is_some_and(|reach| reach.size().x > 1.5 * reach.size().y)
}

pub(crate) fn whole(root: &Node, body: &Body) -> Option<bool> {
    let path = body.path.split('#').next().unwrap_or("");
    let mut node = root;
    let start = root.path.len() + 1;
    let mut held = node.hint("cad", "whole").and_then(Value::flag);
    for name in path.get(start..).unwrap_or("").split('.') {
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        node = next;
        let own = node.hint("cad", "whole").and_then(Value::flag);
        held = if held == Some(true) {
            held
        } else {
            own.or(held)
        };
    }
    held
}

#[derive(Clone, Copy)]
pub(crate) struct Shot<'a> {
    pub(crate) root: &'a Node,
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) excluded: &'a [bool],
    pub(crate) plain: &'a [String],
    pub(crate) rooms: &'a [String],
    pub(crate) threads: &'a [Thread],
    pub(crate) etches: &'a [Etch],
    pub(crate) helices: &'a [Helix],
    pub(crate) hexes: &'a [Hex],
    pub(crate) rollings: &'a [Rolling],
    pub(crate) upper: bool,
    pub(crate) level: bool,
    pub(crate) camera: Camera,
    pub(crate) hidden: bool,
    pub(crate) bores: bool,
}

impl Shot<'_> {
    pub(crate) fn take(&self, plane: Option<Plane>) -> Made {
        let hidden = self.hidden && plane.is_none();
        let bores = self.bores && (plane.is_none() || (self.level && !self.rooms.is_empty()));
        let Self { bodies, hexes, camera, .. } = *self;
        let mut keep = kept(bodies, self.keep, plane);
        for (flag, exc) in keep.iter_mut().zip(self.excluded) {
            *flag |= *exc;
        }
        let keep = keep.as_slice();
        let scale = self
            .root
            .hint("cad", "scale")
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        let threaded = |body: &Body| {
            let own = |leaf: &Leaf, item: &Thread| matches_prefix(&leaf.path, &item.path);
            let mut screws = self.threads.iter().filter(|item| !item.hole);
            screws.any(|item| body.leaves.iter().any(|leaf| own(leaf, item)))
        };
        let roomy = plane.and_then(|_| eased(bodies, keep, &threaded, CLEAR / scale));
        let bodies = roomy.as_deref().unwrap_or(bodies);
        let yielded = plane.and_then(|plane| yielded(bodies, (keep, self.excluded), self.plain, plane));
        let bodies = yielded.as_deref().unwrap_or(bodies);
        let ribs = hatch::ribs(self.root, bodies, plane);
        let mut seen = see(&Scene {
            bodies,
            whole: keep,
            ahead: self.excluded,
            camera,
            plane,
            hidden,
            bores,
            only_cut: false,
            plain: self.plain,
            rooms: self.rooms,
            ribs: &ribs,
            mend: crate::layout::rules::wrap::sheet_hint(self.root, "mend").and_then(Value::flag)
                != Some(false),
        });
        let hex_sight = fastener::Sight {
            bodies,
            keep,
            camera,
            plane,
        };
        hex_sight.apply(hexes, &mut seen.strokes, &seen.traces);
        let look = Look::new(bodies, keep, camera, plane, (hidden, bores), self.rooms);
        thread::seen(self.threads, &look, &mut seen.strokes);
        let slanted = Sight {
            bodies,
            keep,
            camera,
            plane,
            upper: self.upper,
            scale,
        };
        seen.strokes.extend(slanted.seen(self.helices));
        let knurls = knurl::read(self.root);
        if !knurls.is_empty() {
            let knurl_sight = knurl::Sight {
                bodies,
                keep,
                camera,
                plane,
                scale,
            };
            knurl_sight.add(&knurls, &mut seen);
        }
        let splits = fastener::read_splits(self.root);
        if !splits.is_empty() {
            hex_sight.apply_splits(&splits, &mut seen.strokes, &seen.traces);
        }
        let roll_sight = rolling::Sight {
            bodies,
            keep,
            camera,
            plane,
            over: AXLE / scale,
        };
        roll_sight.clear(self.rollings, &mut seen.strokes);
        seen.strokes.extend(roll_sight.seen(self.rollings));
        if let Some(plane) = plane {
            let wide = 2.0 * CLEAR / scale;
            let gaps = thread::gaps(self.threads, (&camera, plane), wide, &seen.strokes);
            let beyond = |path: &Path2| gaps.iter().any(|gap| thread::in_gap(path, *gap));
            seen.strokes.retain(|stroke| stroke.ink != Ink::Outline || !beyond(&stroke.path));
            seen.traces.retain(|(_, path)| !beyond(path));
            for tip in &mut seen.tips {
                let known = tip.spots.len();
                tip.spots.retain(|spot| !gaps.iter().any(|gap| thread::spot_in_gap(*spot, *gap)));
                if tip.spots.is_empty() && known > 0 {
                    tip.area = 0.0;
                }
            }
        }
        if let Some(plane) = plane.filter(|_| !self.level) {
            let tips = thread::far_tips(self.threads, &camera, plane);
            let inside = |path: &Path2| {
                let spots = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| path.at(t));
                tips.iter().any(|(center, r)| spots.iter().all(|spot| center.to(*spot) < *r))
            };
            seen.strokes.retain(|stroke| !inside(&stroke.path));
            seen.traces.retain(|(_, path)| !inside(path));
        }
        if plane.is_none() {
            let etched = etch::seen(self.etches, bodies, &camera);
            seen.strokes.extend(etched);
        }
        Made::new(seen)
    }

    pub(crate) fn take_exterior(
        &self,
        unmasked: &[bool],
        prefer: Option<crate::ink::flat::P2>,
    ) -> Made {
        let bodies: Vec<Body> = self
            .bodies
            .iter()
            .zip(unmasked)
            .filter(|(_, flag)| **flag)
            .map(|(body, _)| body.clone())
            .collect();
        let keep = vec![true; bodies.len()];
        let helices: Vec<Helix> = self
            .helices
            .iter()
            .filter(|slant| slant.selected(self.bodies, unmasked))
            .cloned()
            .collect();
        let knurls: Vec<knurl::Knurl> = knurl::read(self.root)
            .into_iter()
            .filter(|item| item.selected(self.bodies, unmasked))
            .collect();
        let threads: Vec<Thread> = self
            .threads
            .iter()
            .filter(|item| {
                bodies.iter().any(|body| {
                    matches_prefix(&item.path, &body.path)
                        || body
                            .leaves
                            .iter()
                            .any(|leaf| matches_prefix(&leaf.path, &item.path))
                })
            })
            .cloned()
            .collect();
        let mut seen = see(&Scene {
            bodies: &bodies,
            whole: &keep,
            ahead: &[],
            camera: self.camera,
            plane: None,
            hidden: false,
            bores: false,
            only_cut: false,
            plain: self.plain,
            rooms: &[],
            ribs: &[],
            mend: crate::layout::rules::wrap::sheet_hint(self.root, "mend").and_then(Value::flag)
                != Some(false),
        });
        if !threads.is_empty() {
            let look = Look::new(&bodies, &keep, self.camera, None, (false, false), &[]);
            thread::seen(&threads, &look, &mut seen.strokes);
        }
        let scale = self
            .root
            .hint("cad", "scale")
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        if !helices.is_empty() {
            let slanted = Sight {
                bodies: &bodies,
                keep: &keep,
                camera: self.camera,
                plane: None,
                upper: self.upper,
                scale,
            };
            seen.strokes.extend(slanted.seen_toward(&helices, prefer));
        }
        if !knurls.is_empty() {
            let knurl_sight = knurl::Sight {
                bodies: &bodies,
                keep: &keep,
                camera: self.camera,
                plane: None,
                scale,
            };
            knurl_sight.add(&knurls, &mut seen);
        }
        Made::new(seen)
    }

    pub(crate) fn part(&self, pieces: &[Piece]) -> Made {
        open::blend(pieces, &|piece| self.take(piece.plane))
    }
}

pub(crate) struct Bench<'a> {
    pub(crate) name: &'a str,
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) spots: &'a [Spot],
    pub(crate) camera: Camera,
    pub(crate) plane: Plane,
}

impl Bench<'_> {
    pub(crate) fn lay(
        &self,
        plain: Made,
        used: &mut [bool],
        scale: f64,
        take: &dyn Fn(&[bool]) -> Made,
        take_exterior: &dyn Fn(&[bool], Option<crate::ink::flat::P2>) -> Made,
    ) -> Made {
        let kept = kept(self.bodies, self.keep, Some(self.plane));
        let crossed = |body: &Body| body.bounds().is_some_and(|b| self.plane.holds(&b));
        let mut out = plain;
        for (spot, used) in self.spots.iter().zip(used) {
            if !spot.shows(self.name) || !self.plane.holds(&spot.around) {
                continue;
            }
            if spot.mode() == Mode::Exterior {
                let target = |body: &Body| {
                    matches_prefix(&body.path, &spot.path)
                        || matches_prefix(&spot.path, &body.path)
                        || body
                            .leaves
                            .iter()
                            .any(|leaf| matches_prefix(&leaf.path, &spot.path))
                };
                let unmask: Vec<bool> = self
                    .bodies
                    .iter()
                    .zip(&kept)
                    .map(|(body, is_kept)| {
                        !*is_kept
                            && !spot.excludes(&body.path)
                            && crossed(body)
                            && target(body)
                            && body.bounds().is_some_and(|b| b.meets(&spot.around, 0.5))
                    })
                    .collect();
                if !unmask.contains(&true) {
                    continue;
                }
                *used = true;
                let piece = spot.piece(&self.camera, DEEP);
                let prefer = piece.reach().map(|b| {
                    crate::ink::flat::P2::new(
                        f64::midpoint(b.low.x, b.high.x),
                        f64::midpoint(b.low.y, b.high.y),
                    )
                });
                let exterior = take_exterior(&unmask, prefer);
                out = open::unmask(
                    out,
                    &piece,
                    (self.bodies, &unmask),
                    (&self.camera, self.plane),
                    &exterior,
                    scale,
                );
                continue;
            }
            let mut open = opened(self.bodies, &kept, &spot.path);
            for (open, body) in open.iter_mut().zip(self.bodies) {
                if spot.excludes(&body.path) {
                    *open = false;
                } else if spot.slices(&body.path) && crossed(body) {
                    *open = true;
                } else {
                    *open &= crossed(body);
                }
            }
            if !open.contains(&true) {
                continue;
            }
            *used = true;
            let keep: Vec<bool> = self
                .bodies
                .iter()
                .zip(self.keep.iter().zip(&open))
                .map(|(body, (keep, open))| spot.excludes(&body.path) || (*keep && !open))
                .collect();
            let piece = spot.piece(&self.camera, DEEP).scaled(scale);
            let pieces = (self.bodies, open.as_slice(), keep.as_slice());
            let sight = (&self.camera, self.plane);
            out = open::mend(out, &piece, pieces, sight, &take(&keep), scale);
        }
        out
    }
}

pub(crate) fn cover_view(
    shot: Shot<'_>,
    made: Made,
    (name, spots, fixed): (&str, &[Spot], &[bool]),
    (plain, key, used): (&mut Plain, &Key, &mut [bool]),
    scale: f64,
) -> Made {
    let Shot {
        bodies,
        keep: base_keep,
        camera,
        ..
    } = shot;
    for (spot, used) in spots.iter().zip(used.iter_mut()) {
        *used |= spot.mode() == Mode::Section && spot.shows(name);
    }
    let here: Vec<&Spot> = spots
        .iter()
        .filter(|spot| spot.mode() == Mode::Section && spot.shows(name))
        .collect();
    let mut pieces = Vec::with_capacity(here.len());
    let mut piece_keeps = Vec::with_capacity(here.len());
    for spot in &here {
        let mut piece = spot.piece(&camera, 0.0).scaled(scale);
        let auto = if spot.ringed_spot() || spot.fresh() && spot.partial(bodies) {
            vec![false; bodies.len()]
        } else {
            auto_sliced(bodies, fixed, &spot.path)
        };
        let sliced: Vec<bool> = bodies
            .iter()
            .enumerate()
            .map(|(idx, body)| {
                fixed.get(idx) == Some(&true)
                    && !spot.excludes(&body.path)
                    && (spot.slices(&body.path) || auto.get(idx).copied().unwrap_or(false))
            })
            .collect();
        let mut open = opened(bodies, base_keep, &spot.path);
        if spot.polygon()
            && let Some(cut_plane) = piece.plane
        {
            let ring_box = piece.reach();
            for (idx, (flag, body)) in open.iter_mut().zip(bodies).enumerate() {
                let is_sliced = sliced.get(idx).copied().unwrap_or(false);
                let is_whole = fixed.get(idx) == Some(&true) || base_keep.get(idx) == Some(&true);
                let targeted = spot.fresh()
                    || (!spot.path.is_empty() && matches_prefix(&body.path, &spot.path));
                let want_slice = is_sliced
                    || spot.slices(&body.path)
                    || (targeted && fixed.get(idx) != Some(&true));
                if spot.excludes(&body.path) || (is_whole && !want_slice) {
                    *flag = false;
                    continue;
                }
                if let Some(b) = body.bounds()
                    && cut_plane.holds(&b)
                    && ring_box.is_none_or(|rb| {
                        Box2::around(b.corners().map(|p| camera.flat(p)))
                            .is_some_and(|fb| fb.meets(rb))
                    })
                {
                    *flag = true;
                }
            }
        }
        for (idx, (flag, body)) in open.iter_mut().zip(bodies).enumerate() {
            let is_sliced = sliced.get(idx).copied().unwrap_or(false);
            if spot.excludes(&body.path) {
                *flag = false;
            } else if (is_sliced || spot.slices(&body.path))
                && let Some(cut_plane) = piece.plane
                && body.bounds().is_some_and(|b| cut_plane.holds(&b))
            {
                *flag = true;
            } else if spot.ringed_spot() && fixed.get(idx) == Some(&true) {
                *flag = false;
            }
        }
        let piece_keep: Vec<bool> = bodies
            .iter()
            .enumerate()
            .map(|(idx, body)| {
                spot.excludes(&body.path)
                    || (base_keep.get(idx).copied().unwrap_or(false)
                        && !open.get(idx).copied().unwrap_or(false))
            })
            .collect();
        piece.set_sliced(sliced);
        pieces.push(piece);
        piece_keeps.push(piece_keep);
    }
    let veils: Vec<Option<Vec<Body>>> = pieces
        .iter()
        .zip(&piece_keeps)
        .map(|(piece, keep)| {
            let ahead: Vec<bool> = bodies.iter().map(|body| piece.excludes(&body.path)).collect();
            yielded(bodies, (keep, &ahead), shot.plain, piece.plane?)
        })
        .collect();
    let plain = RefCell::new(plain);
    open::cover(
        made,
        &pieces,
        &camera,
        (bodies, fixed, &veils),
        scale,
        &|index, piece| {
            let plane = piece.plane;
            let across = plane.map_or_else(
                || vec![false; bodies.len()],
                |plane| astride(bodies, fixed, &camera, plane, &|p| piece.holds(p)),
            );
            let excluded: Vec<bool> = bodies
                .iter()
                .zip(across)
                .map(|(body, across)| across || piece.excludes(&body.path))
                .collect();
            let keep = piece_keeps.get(index).map_or(base_keep, Vec::as_slice);
            let piece_shot = Shot {
                keep,
                excluded: &excluded,
                ..shot
            };
            let narrowed = plane.map_or_else(
                || bodies.to_vec(),
                |plane| window::narrowed(&piece_shot, piece, plane),
            );
            let cut = Cut {
                plane,
                keep: keep.to_vec(),
                whole: excluded.clone(),
                bodies: narrowed,
            };
            plain.borrow_mut().cut(key, cut, |bodies| {
                Shot {
                    bodies,
                    keep,
                    excluded: &excluded,
                    ..shot
                }
                .take(plane)
            })
        },
    )
}

pub(crate) fn name_cuts(views: &mut [View], used: usize, reach: &Box3) {
    let unnamed = |view: &View| view.title.as_deref() == Some(UNNAMED);
    let cuts: Vec<usize> = (0..views.len())
        .filter(|index| views.get(*index).is_some_and(unnamed))
        .collect();
    for (count, index) in cuts.into_iter().enumerate() {
        let Some(look) = views.get(index).map(|view| -view.camera.toward) else {
            continue;
        };
        let carries = |view: &View| {
            let flat = view.camera.toward.dot(look).abs() < 1e-9;
            flat && view.scale.is_none() && view.name != "iso" && !view.name.starts_with("section ")
        };
        let Some(host) = views.iter_mut().find(|view| carries(view)) else {
            continue;
        };
        let mark = letter(used + count);
        host.centers.push(lines::Center::Trace {
            at: V3::default(),
            look,
            reach: *reach,
            mark,
        });
        if let Some(view) = views.get_mut(index) {
            view.title = Some(format!("{mark}-{mark}"));
        }
    }
}
