mod board;
mod carve;
mod grid;
mod rule;
mod search;
mod tell;
mod trace;
mod word;

use arc_cad::{Camera, Ink, Path2};
use arc_solid::V3;

use crate::ink::{Kind, Mark};
use crate::proof::{Guess, Proof, built, prove};
use crate::view::{Layout, View, cameras};
use crate::write::Pen;
use board::Board;
use carve::{Carver, Plan, sizes, sound};
use grid::Grid;
use rule::{Book, beside};
use search::Found;
pub(crate) use tell::UNSURE;
use trace::{Corner, Sheet, Sight, TIE, part};
use word::{Frame, Page, lift};

const READINGS: usize = 24;
const ROUNDS: usize = 400;
const PLANS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Task<'t> {
    pub(crate) name: &'t str,
    pub(crate) head: &'t str,
    pub(crate) views: &'t [View],
    pub(crate) pen: &'t Pen,
    pub(crate) marks: &'t [Mark],
    pub(crate) stated: Option<Layout>,
}

#[derive(Debug)]
pub(crate) struct Made {
    pub(crate) guess: Guess,
    pub(crate) proof: Proof,
    pub(crate) doubts: Vec<String>,
    pub(crate) taken: Vec<String>,
}

struct Reading {
    plans: Vec<Plan>,
    solid: Vec<bool>,
}

struct Scene {
    layout: Layout,
    cameras: Vec<Option<Camera>>,
    cuts: Vec<bool>,
    grid: Grid,
    sights: Vec<Sight>,
    sheet: Sheet,
}

struct Fit {
    made: Made,
    solid: Vec<bool>,
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 2.0 * TIE
}

impl Scene {
    fn new(views: &[View], main: usize, layout: Layout) -> Option<Self> {
        let face = views.get(main).filter(|view| view.fills.is_empty())?;
        let cameras = cameras(views, main, Camera::named("right")?, layout);
        let mut wide: Option<f64> = None;
        for (view, camera) in views.iter().zip(&cameras) {
            let Some(camera) = camera else { continue };
            let own = if camera.right.x.abs() > 0.5 {
                view.area.wide()
            } else if camera.up.x.abs() > 0.5 {
                view.area.high()
            } else {
                continue;
            };
            if wide.is_some_and(|wide| !near(wide, own)) {
                return None;
            }
            wide = Some(wide.unwrap_or(own));
        }
        let size = V3::new(wide?, face.area.wide(), face.area.high());
        let cuts: Vec<bool> = views.iter().map(|view| !view.fills.is_empty()).collect();
        let mut sights = vec![Sight::new(face, cameras.get(main)?.as_ref()?, size)];
        for (index, (view, camera)) in views.iter().zip(&cameras).enumerate() {
            let cut = cuts.get(index).copied().unwrap_or(false);
            let Some(camera) = camera.as_ref().filter(|_| index != main && !cut) else {
                continue;
            };
            let mut sight = Sight::new(view, camera, size);
            if sight.axis != 0 && !sight.squared() {
                return None;
            }
            sights.push(sight);
        }
        let seen = sights.iter().any(|sight| sight.axis != 0);
        let drawn = views.iter().any(|view| {
            let mut strokes = view.strokes.iter();
            strokes.any(|stroke| stroke.ink == Ink::Hidden)
        });
        Some(Self {
            grid: Grid::new(&sights, [size.x, size.y, size.z]).filter(|_| seen)?,
            layout,
            cameras,
            cuts,
            sights,
            sheet: if drawn { Sheet::Full } else { Sheet::Bare },
        })
    }

    fn marks(&self, task: &Task<'_>) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        for mark in task.marks {
            let Kind::Along(turn) = mark.kind else {
                continue;
            };
            let reach = |view: &View| {
                let far = |p: &arc_cad::P2| {
                    let own = view.area;
                    let x = (own.low.x - p.x).max(p.x - own.high.x).max(0.0);
                    let y = (own.low.y - p.y).max(p.y - own.high.y).max(0.0);
                    x.hypot(y)
                };
                mark.spots.iter().map(far).fold(0.0, f64::max)
            };
            let home = task.views.iter().zip(&self.cameras);
            let home = home.min_by(|a, b| reach(a.0).total_cmp(&reach(b.0)));
            let Some((view, Some(camera))) = home else {
                continue;
            };
            let (way, get): (V3, fn(&arc_cad::P2) -> f64) = if turn.sin().abs() < 1e-4 {
                (camera.right, |p| p.x)
            } else if turn.cos().abs() < 1e-4 {
                (camera.up, |p| p.y)
            } else {
                continue;
            };
            let (low, size) = if turn.sin().abs() < 1e-4 {
                (view.area.low.x, view.area.wide())
            } else {
                (view.area.low.y, view.area.high())
            };
            let axis = (0..3).find(|axis| part(way, *axis).abs() > 0.5);
            let forward = axis.is_some_and(|axis| part(way, axis) > 0.0);
            let spots = mark.spots.iter().map(|p| {
                let at = get(p) - low;
                if forward { at } else { size - at }
            });
            let spots: Vec<f64> = spots.collect();
            let first = spots.iter().copied().fold(f64::MAX, f64::min);
            let last = spots.iter().copied().fold(f64::MIN, f64::max);
            if let Some(axis) = axis
                && near(first, 0.0)
            {
                out.push((axis, last));
            }
        }
        out
    }

    fn corners(&self, axis: usize) -> Vec<Corner> {
        let own = self.sights.iter().filter(|sight| sight.axis == axis);
        own.flat_map(|sight| sight.corners.iter().copied())
            .collect()
    }

    fn unseen(&self) -> Option<usize> {
        (0..3).find(|axis| !self.sights.iter().any(|sight| sight.axis == *axis))
    }

    fn readings(&self) -> (Vec<Reading>, bool) {
        let boards: Vec<Board> = (0..3)
            .map(|axis| Board::new(&self.grid, axis, self.corners(axis)))
            .collect();
        let sizes = sizes(&self.grid);
        let beside = beside(&self.grid);
        let mut answers = Book::new(&self.grid, &self.sights, self.sheet).answers();
        let mut out: Vec<Reading> = Vec::new();
        for _ in 0..ROUNDS {
            let solid = match answers.next() {
                Ok(solid) => solid,
                Err(found) => return (ranked(out), found == Found::No),
            };
            if !sound(&self.grid, &solid, &beside) {
                continue;
            }
            let plans = Carver::new(&boards, &solid, &sizes).plans();
            out.push(Reading { plans, solid });
            if out.len() == READINGS {
                break;
            }
        }
        (ranked(out), false)
    }

    fn fits(&self, task: &Task<'_>, keep: &mut dyn FnMut(Guess, Proof)) -> (Vec<Fit>, bool) {
        let (readings, mut sure) = self.readings();
        let marks = self.marks(task);
        let page = Page {
            head: task.head,
            pen: task.pen,
            grid: &self.grid,
            cameras: &self.cameras,
            cuts: &self.cuts,
            layout: self.layout,
            marks: &marks,
        };
        let mut out: Vec<Fit> = Vec::new();
        for reading in readings {
            let mut tried = false;
            for plan in reading.plans.iter().take(PLANS) {
                let Some(guess) = page.guess(plan) else {
                    continue;
                };
                let Ok(proof) = prove(task.name, &guess, task.views) else {
                    continue;
                };
                tried = true;
                if !proof.whole() {
                    keep(guess, proof);
                    continue;
                }
                let taken = tell::taken(self.unseen(), plan, &self.grid);
                out.push(Fit {
                    made: Made {
                        guess,
                        proof,
                        doubts: Vec::new(),
                        taken,
                    },
                    solid: reading.solid.clone(),
                });
                break;
            }
            sure &= tried;
            if out.len() == 2 {
                break;
            }
        }
        (out, sure)
    }

    fn alike(&self, fit: &Fit, name: &str, other: &str) -> bool {
        let Ok((_, bodies)) = built(name, other) else {
            return false;
        };
        let [body] = bodies.as_slice() else {
            return false;
        };
        let Some(bounds) = body.bounds() else {
            return false;
        };
        let depth = self.grid.slabs(0);
        let mut spots: Vec<(V3, bool)> = Vec::new();
        for (index, face) in self.grid.faces.iter().enumerate() {
            for slab in 0..depth {
                let levels = self.grid.line(0);
                let start = levels.get(slab).copied().unwrap_or(0.0);
                let x = self.grid.gap(0, slab).mul_add(0.5, start);
                let solid = fit.solid.get(index * depth + slab).copied();
                spots.push((lift(0, face.spot, x), solid.unwrap_or(false)));
            }
        }
        let reach = |axis: usize| self.grid.line(axis).last().copied().unwrap_or(0.0);
        let size = V3::new(reach(0), reach(1), reach(2));
        Frame::turns().into_iter().any(|frame| {
            let far = frame.turn(size);
            let fits = [0, 1, 2]
                .iter()
                .all(|axis| near(part(far, *axis).abs(), part(bounds.size(), *axis)));
            let low = V3::new(far.x.min(0.0), far.y.min(0.0), far.z.min(0.0));
            let by = bounds.low - low;
            fits && spots
                .iter()
                .all(|(p, solid)| body.contains(frame.turn(*p) + by) == *solid)
        })
    }
}

fn ranked(mut all: Vec<Reading>) -> Vec<Reading> {
    all.sort_by_key(|reading| {
        let first = reading.plans.first();
        first.map_or((usize::MAX, usize::MAX), Plan::cost)
    });
    all
}

fn flat(views: &[View]) -> bool {
    let lines = views.iter().flat_map(|view| &view.strokes);
    lines
        .filter(|stroke| matches!(stroke.ink, Ink::Outline | Ink::Hidden))
        .any(|stroke| matches!(stroke.path, Path2::Line(..)))
}

pub(crate) fn rebuild(task: &Task<'_>, keep: &mut dyn FnMut(Guess, Proof)) -> Option<Made> {
    let layouts: &[Layout] = match task.stated {
        Some(Layout::First) => &[Layout::First],
        Some(Layout::Third) => &[Layout::Third],
        None => &[Layout::First, Layout::Third],
    };
    if !flat(task.views) {
        return None;
    }
    for main in 0..task.views.len().min(4) {
        let mut best: Option<(Scene, Fit)> = None;
        for layout in layouts {
            let Some(scene) = Scene::new(task.views, main, *layout) else {
                continue;
            };
            let (fits, sure) = scene.fits(task, keep);
            let mut fits = fits.into_iter();
            let Some(mut fit) = fits.next() else {
                continue;
            };
            if let Some(other) = fits.next() {
                let say = tell::apart(&scene.grid, &fit.solid, &other.solid);
                let say = format!("{say}; {}", tell::decides(scene.sheet, scene.unseen()));
                fit.made.doubts.push(say);
            } else if !sure {
                fit.made.doubts.push(UNSURE.to_owned());
            }
            match &mut best {
                None => best = Some((scene, fit)),
                Some((known, first)) => {
                    if !known.alike(first, task.name, &fit.made.guess.text) {
                        first.made.doubts.push(tell::MIRROR.to_owned());
                    }
                }
            }
        }
        if let Some((_, fit)) = best {
            return Some(fit.made);
        }
    }
    None
}
