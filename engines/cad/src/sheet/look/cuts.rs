use std::cell::RefCell;

use arc_design::{Node, Value};
use arc_solid::{Body, Box3, Shape, V3};

use super::super::etch::{self, Etch};
use super::super::fastener::{self, Hex};
use super::super::helix::{Helix, Sight};
use super::super::knurl;
use super::super::open::{self, Made, Mode, Piece, Spot, matches_prefix};
use super::super::rolling::{self, Rolling};
use super::super::window;
use super::super::{View, hatch, letter, lines};
use super::memo::{Cut, Key, Plain};
use crate::camera::Camera;
use crate::flat::Box2;
use crate::keep::{auto_sliced, kept, opened};
use crate::sight::{Plane, Scene, see};
use crate::thread::{self, Look, Thread};

pub(super) const DEEP: f64 = 0.3;
pub(super) const UNNAMED: &str = "SECTION";

pub(super) fn body_material(root: &Node, body: &Body) -> Option<String> {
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

pub(super) fn solid(body: &Body) -> bool {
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

pub(super) fn whole(root: &Node, body: &Body) -> Option<bool> {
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
pub(in crate::sheet) struct Shot<'a> {
    pub(in crate::sheet) root: &'a Node,
    pub(in crate::sheet) bodies: &'a [Body],
    pub(in crate::sheet) keep: &'a [bool],
    pub(in crate::sheet) excluded: &'a [bool],
    pub(in crate::sheet) plain: &'a [String],
    pub(in crate::sheet) rooms: &'a [String],
    pub(in crate::sheet) threads: &'a [Thread],
    pub(in crate::sheet) etches: &'a [Etch],
    pub(in crate::sheet) helices: &'a [Helix],
    pub(in crate::sheet) hexes: &'a [Hex],
    pub(in crate::sheet) rollings: &'a [Rolling],
    pub(in crate::sheet) upper: bool,
    pub(in crate::sheet) camera: Camera,
    pub(in crate::sheet) hidden: bool,
    pub(in crate::sheet) bores: bool,
}

impl Shot<'_> {
    pub(in crate::sheet) fn take(&self, plane: Option<Plane>) -> Made {
        let hidden = self.hidden && plane.is_none();
        let bores = self.bores && plane.is_none();
        let Self { bodies, camera, .. } = *self;
        let aligned = fastener::align_view(bodies, self.hexes, &camera);
        let (bodies, hexes) = aligned
            .as_ref()
            .map_or((bodies, self.hexes), |(b, h)| (b.as_slice(), h.as_slice()));
        let mut keep = kept(bodies, self.keep, plane);
        for (flag, exc) in keep.iter_mut().zip(self.excluded) {
            *flag |= *exc;
        }
        let keep = keep.as_slice();
        let ribs = hatch::ribs(self.root, bodies, plane);
        let mut seen = see(&Scene {
            bodies,
            whole: keep,
            camera,
            plane,
            hidden,
            bores,
            only_cut: false,
            plain: self.plain,
            rooms: self.rooms,
            ribs: &ribs,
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
        let scale = self
            .root
            .hint("cad", "scale")
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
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
        };
        seen.strokes.extend(roll_sight.seen(self.rollings));
        if plane.is_none() {
            let etched = etch::seen(self.etches, bodies, &camera);
            seen.strokes.extend(etched);
        }
        Made::new(seen)
    }

    pub(super) fn take_exterior(&self, unmasked: &[bool], prefer: Option<crate::flat::P2>) -> Made {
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
            camera: self.camera,
            plane: None,
            hidden: false,
            bores: false,
            only_cut: false,
            plain: self.plain,
            rooms: &[],
            ribs: &[],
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

    pub(super) fn part(&self, pieces: &[Piece]) -> Made {
        open::blend(pieces, &|piece| self.take(piece.plane))
    }
}

pub(super) struct Bench<'a> {
    pub(super) name: &'a str,
    pub(super) bodies: &'a [Body],
    pub(super) keep: &'a [bool],
    pub(super) spots: &'a [Spot],
    pub(super) camera: Camera,
    pub(super) plane: Plane,
}

impl Bench<'_> {
    pub(super) fn lay(
        &self,
        plain: Made,
        used: &mut [bool],
        scale: f64,
        take: &dyn Fn(&[bool]) -> Made,
        take_exterior: &dyn Fn(&[bool], Option<crate::flat::P2>) -> Made,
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
                    crate::flat::P2::new(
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
            let piece = spot.piece(&self.camera, DEEP);
            let pieces = (self.bodies, open.as_slice(), keep.as_slice());
            let sight = (&self.camera, self.plane);
            out = open::mend(out, &piece, pieces, sight, &take(&keep), scale);
        }
        out
    }
}

pub(super) fn cover_view(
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
        let mut piece = spot.piece(&camera, 0.0);
        let auto = if spot.ringed_spot() {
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
                let targeted = !spot.path.is_empty() && matches_prefix(&body.path, &spot.path);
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
    let plain = RefCell::new(plain);
    open::cover(
        made,
        &pieces,
        &camera,
        (bodies, fixed),
        scale,
        &|index, piece| {
            let plane = piece.plane;
            let excluded: Vec<bool> = bodies
                .iter()
                .map(|body| piece.excludes(&body.path))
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

pub(super) fn name_cuts(views: &mut [View], used: usize, reach: &Box3) {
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
