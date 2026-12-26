mod fit;
mod shift;
mod size;
mod tell;

use std::f64::consts::FRAC_PI_2;

use arc_cad::{Camera, Ink, P2, Pass, Path2, Stroke, project, shaped, threads};
use arc_design::Design;
use arc_solid::{Body, Shape, V3};
use serde::Serialize;

use crate::page::{Page, Seen};
use crate::ring::{Hand, extent, moved};
use crate::view::{Layout, View, cameras};
pub(crate) use fit::{Cover, Fit, fit};
pub use tell::judge;

const FEW: usize = 4;
const KNOWN: f64 = 0.5;
const RARE: f64 = 0.06;
const TURNED: f64 = 0.02;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewScore {
    pub view: String,
    pub camera: String,
    pub score: f64,
    pub recall: f64,
    pub precision: f64,
    pub missing_mm: f64,
    pub extra_mm: f64,
    pub wrong_ink_mm: f64,
    pub moved: usize,
    pub missing: usize,
    pub extra: usize,
    pub size_diffs: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Judged {
    pub lines: Vec<String>,
    pub pass: bool,
    pub score: f64,
    pub views: Vec<ViewScore>,
}

pub(crate) struct Shot {
    pub(crate) camera: Camera,
    pub(crate) cut: Option<V3>,
    pub(crate) strokes: Vec<Stroke>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub(crate) shot: usize,
    pub(crate) turn: usize,
    pub(crate) fit: Fit,
}

pub(crate) struct Match {
    pub(crate) shots: Vec<Shot>,
    pub(crate) poses: Vec<Option<Pose>>,
    pub(crate) layout: Option<Layout>,
    pub(crate) details: Vec<Option<Camera>>,
}

pub(crate) fn toward(way: V3) -> Camera {
    let named = ["front", "top", "left", "right", "bottom"]
        .into_iter()
        .filter_map(Camera::named)
        .find(|camera| (camera.toward - way).size() < 1e-6);
    named.unwrap_or(Camera {
        right: -V3::X,
        up: V3::Z,
        toward: V3::Y,
    })
}

pub(crate) fn rolled(camera: Camera, turn: usize) -> Camera {
    (0..turn).fold(camera, |own, _| Camera {
        right: -own.up,
        up: own.right,
        toward: own.toward,
    })
}

pub(crate) fn turned(strokes: &[Stroke], turn: usize) -> Vec<Stroke> {
    let angle = f64::from(u32::try_from(turn).unwrap_or(0)) * FRAC_PI_2;
    let (sin, cos) = (angle.sin().round(), angle.cos().round());
    let go = |p: P2| P2::new(p.x.mul_add(cos, -(p.y * sin)), p.x.mul_add(sin, p.y * cos));
    strokes
        .iter()
        .map(|stroke| Stroke {
            ink: stroke.ink,
            path: moved(&stroke.path, &go, Hand::Same),
        })
        .collect()
}

fn planes(bodies: &[Body], way: V3) -> Vec<V3> {
    let bounds = bodies.iter().filter_map(Body::bounds);
    let Some(all) = bounds.reduce(|a, b| a.joined(&b)) else {
        return Vec::new();
    };
    let mut out = vec![V3::default(), all.middle()];
    for leaf in bodies.iter().flat_map(|body| &body.leaves) {
        if matches!(leaf.shape, Shape::Turn { .. }) && leaf.pose.x.dot(way).abs() < 1e-6 {
            out.push(leaf.pose.at);
        }
    }
    let inside = |p: &V3| {
        let reach = all.corners().map(|corner| way.dot(corner - *p));
        reach.iter().any(|d| *d > 1e-6) && reach.iter().any(|d| *d < -1e-6)
    };
    out.retain(inside);
    let mut kept: Vec<V3> = Vec::new();
    for p in out {
        if kept.len() < FEW && !kept.iter().any(|own| way.dot(*own - p).abs() < 1e-6) {
            kept.push(p);
        }
    }
    kept
}

pub(crate) fn shots(design: &Design, bodies: &[Body], cuts: usize) -> Vec<Shot> {
    let bodies = shaped(bodies, &threads(&design.root));
    let ways = [-V3::Y, V3::Z, -V3::X, V3::X, -V3::Z, V3::Y];
    let mut out: Vec<Shot> = Vec::new();
    for way in ways {
        let camera = toward(way);
        let mut take = |cut: Option<V3>, pass: Pass| {
            let mut strokes = project(design, &bodies, camera, pass);
            strokes.retain(|stroke| matches!(stroke.ink, Ink::Outline | Ink::Hidden));
            out.push(Shot {
                camera,
                cut,
                strokes,
            });
        };
        take(None, Pass::Through);
        for at in planes(&bodies, way).into_iter().take(cuts) {
            take(Some(at), Pass::Section(at));
        }
    }
    out
}

pub(crate) fn lines(seen: &Seen) -> Vec<Stroke> {
    let low = seen.view.area.low;
    let own = seen.view.strokes.iter();
    own.filter(|stroke| matches!(stroke.ink, Ink::Outline | Ink::Hidden))
        .map(|stroke| Stroke {
            ink: stroke.ink,
            path: crate::page::scaled(&stroke.path, low, seen.scale),
        })
        .collect()
}

pub(crate) fn same(a: Camera, b: Camera) -> bool {
    (a.right - b.right).size() < 1e-6 && (a.up - b.up).size() < 1e-6
}

impl Match {
    pub(crate) fn camera(&self, pose: &Pose) -> Option<Camera> {
        Some(rolled(self.shots.get(pose.shot)?.camera, pose.turn))
    }

    pub(crate) fn drawn(&self, pose: &Pose, inks: &[Ink]) -> Vec<Stroke> {
        let Some(shot) = self.shots.get(pose.shot) else {
            return Vec::new();
        };
        let mut strokes = turned(&shot.strokes, pose.turn);
        strokes.retain(|stroke| inks.contains(&stroke.ink));
        let by = pose.fit.by;
        for stroke in &mut strokes {
            stroke.path = moved(&stroke.path, &|p| p.shift(by.x, by.y), Hand::Same);
        }
        strokes
    }
}

fn poses(seen: &Seen, shots: &[Shot]) -> Vec<Pose> {
    let own = lines(seen);
    let hidden = own.iter().any(|stroke| stroke.ink == Ink::Hidden);
    let cut = !seen.view.fills.is_empty();
    let mut jobs = Vec::new();
    for (index, shot) in shots.iter().enumerate() {
        if shot.cut.is_some() && !cut {
            continue;
        }
        for turn in 0..4 {
            jobs.push((index, turn));
        }
    }
    let workers = std::thread::available_parallelism().map_or(2, |count| count.get().min(8));
    let size = jobs.len().div_ceil(workers).max(1);
    let one = |(shot, turn): (usize, usize)| {
        let mut strokes = turned(&shots.get(shot)?.strokes, turn);
        strokes.retain(|stroke| hidden || stroke.ink == Ink::Outline);
        let fit = fit(&own, &strokes)?;
        Some(Pose { shot, turn, fit })
    };
    let one = &one;
    let mut out: Vec<Pose> = std::thread::scope(|scope| {
        let hands: Vec<_> = jobs
            .chunks(size)
            .map(|chunk| {
                scope.spawn(move || chunk.iter().filter_map(|job| one(*job)).collect::<Vec<_>>())
            })
            .collect();
        hands
            .into_iter()
            .flat_map(|hand| hand.join().unwrap_or_default())
            .collect()
    });
    out.sort_by(|a, b| b.fit.score.total_cmp(&a.fit.score));
    out
}

fn chosen(all: &[Vec<Pose>], page: &Page, shots: &[Shot]) -> (Vec<Option<Pose>>, Option<Layout>) {
    let views: Vec<&View> = page.views.iter().map(|seen| &seen.view).collect();
    let camera = |pose: &Pose| {
        let shot = shots.get(pose.shot)?;
        Some(rolled(shot.camera, pose.turn))
    };
    let mut best: Option<(f64, Vec<Option<Pose>>, Layout, usize)> = None;
    for (main, own) in all.iter().enumerate() {
        let Some(top) = own.first() else { continue };
        let near = own
            .iter()
            .filter(|pose| pose.fit.score > top.fit.score - 0.15);
        for pose in near.take(12) {
            for layout in [Layout::First, Layout::Third] {
                let Some(first) = camera(pose) else { continue };
                let known = cameras(&views, main, first, layout);
                let mut total = 0.0;
                let mut tied = 0;
                let mut picked = Vec::new();
                for (index, (poses, wanted)) in all.iter().zip(&known).enumerate() {
                    let free = poses.first().copied();
                    let held = wanted.and_then(|wanted| {
                        let fits = |pose: &&Pose| camera(pose).is_some_and(|own| same(own, wanted));
                        poses.iter().find(fits).copied()
                    });
                    let one = if index == main { Some(*pose) } else { held };
                    let score = |pose: Option<Pose>| {
                        pose.map_or(0.0, |pose| {
                            let rare = shots.get(pose.shot).is_some_and(|shot| {
                                let way = shot.camera.toward;
                                way.y > 0.5 || way.z < -0.5
                            });
                            let rare = if rare { RARE } else { 0.0 };
                            let turned = if pose.turn == 0 { 0.0 } else { TURNED };
                            pose.fit.score - rare - turned
                        })
                    };
                    let one = if score(one) + 0.2 < score(free) && score(free) > 0.98 {
                        free
                    } else {
                        tied += usize::from(one.is_some());
                        one.or(free)
                    };
                    let weight = page
                        .views
                        .get(index)
                        .map_or(0.0, |seen| seen.wide() + seen.high());
                    total += score(one) * weight;
                    picked.push(one);
                }
                if best.as_ref().is_none_or(|old| total > old.0 + 1e-9) {
                    best = Some((total, picked, layout, tied));
                }
            }
        }
    }
    best.map_or_else(
        || (vec![None; all.len()], None),
        |(_, picked, layout, tied)| (picked, (tied > 1).then_some(layout)),
    )
}

pub(crate) fn matched(page: &Page, design: &Design, bodies: &[Body]) -> Match {
    let cut = page.real().any(|(_, seen)| !seen.view.fills.is_empty());
    let shots = shots(design, bodies, if cut { FEW } else { 0 });
    let all: Vec<Vec<Pose>> = page
        .views
        .iter()
        .map(|seen| {
            if seen.table {
                Vec::new()
            } else {
                poses(seen, &shots)
            }
        })
        .collect();
    let (poses, layout) = chosen(&all, page, &shots);
    let detail = |poses: &Vec<Pose>| {
        let pose = poses.iter().find(|pose| pose.fit.detail)?;
        Some(rolled(shots.get(pose.shot)?.camera, pose.turn))
    };
    let details = all.iter().map(detail).collect();
    Match {
        shots,
        poses,
        layout,
        details,
    }
}

impl Pose {
    pub(crate) fn known(&self) -> bool {
        self.fit.score > KNOWN
    }
}

pub(crate) fn size(strokes: &[Stroke]) -> P2 {
    let paths: Vec<&Path2> = strokes.iter().map(|stroke| &stroke.path).collect();
    extent(paths).map_or_else(P2::default, |own| P2::new(own.wide(), own.high()))
}
