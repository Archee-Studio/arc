use arc_cad::{Camera, Ink, P2, Pass, Path2, Stroke, project};
use arc_design::{Design, Library, design};
use arc_solid::Body;
use arc_syntax::Report;

use crate::ink::arc;
use crate::ring::{Area, along, area, extent, far};
use crate::view::View;

const SAME: f64 = 0.01;
const ZOOMS: [f64; 7] = [2.0, 2.5, 4.0, 5.0, 10.0, 20.0, 50.0];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shot {
    pub(crate) view: usize,
    pub(crate) camera: Camera,
    pub(crate) cut: Option<Pass>,
}

#[derive(Clone, Debug)]
pub(crate) struct Guess {
    pub(crate) text: String,
    pub(crate) shots: Vec<Shot>,
    pub(crate) said: Vec<String>,
    pub(crate) solids: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Proof {
    pub(crate) all: usize,
    pub(crate) known: usize,
    pub(crate) extra: usize,
    pub(crate) zooms: Vec<usize>,
    pub(crate) left: Vec<(usize, Ink, Path2)>,
}

impl Proof {
    pub(crate) const fn whole(&self) -> bool {
        self.known == self.all && self.extra == 0
    }

    pub(crate) const fn worth(&self) -> (usize, usize) {
        (
            (2 * self.known).saturating_sub(self.extra),
            usize::MAX - self.extra,
        )
    }
}

pub(crate) fn built(name: &str, text: &str) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let file = format!("{name}.arcl");
    let reader = |path: &str| (path == file).then(|| text.to_owned());
    design(&Library::load(&file, &reader)?, None)
}

fn bold(strokes: &[Stroke]) -> Option<Area> {
    extent(
        strokes
            .iter()
            .filter(|stroke| stroke.ink == Ink::Outline)
            .map(|stroke| &stroke.path),
    )
}

fn probes(stroke: &Stroke, by: P2, others: &[(Ink, Area, &Path2)]) -> Vec<f64> {
    let mut stops = vec![0.0, 0.25, 0.5, 0.75, 1.0];
    for (_, _, path) in others {
        for p in [path.at(0.0), path.at(1.0)] {
            stops.extend(along(&stroke.path, p.shift(-by.x, -by.y)).filter(|t| *t <= 1.0));
        }
    }
    stops.sort_by(f64::total_cmp);
    let next = stops.iter().skip(1);
    let middles = stops.iter().zip(next).map(|(a, b)| f64::midpoint(*a, *b));
    middles.chain([0.0, 1.0]).collect()
}

fn covered(stroke: &Stroke, by: P2, others: &[(Ink, Area, &Path2)], wanted: Option<Ink>) -> bool {
    let Some(own) = area(&stroke.path) else {
        return false;
    };
    let (low, high) = (own.low.shift(by.x, by.y), own.high.shift(by.x, by.y));
    let close = others.iter().filter(|(_, area, _)| {
        area.low.x < high.x + SAME
            && area.high.x > low.x - SAME
            && area.low.y < high.y + SAME
            && area.high.y > low.y - SAME
    });
    let others: Vec<(Ink, Area, &Path2)> = close.copied().collect();
    let others = others.as_slice();
    probes(stroke, by, others).into_iter().all(|t| {
        let p = stroke.path.at(t).shift(by.x, by.y);
        others.iter().any(|(ink, area, path)| {
            wanted.is_none_or(|wanted| wanted == *ink)
                && p.x > area.low.x - SAME
                && p.x < area.high.x + SAME
                && p.y > area.low.y - SAME
                && p.y < area.high.y + SAME
                && far(path, p) < SAME
        })
    })
}

fn rows(strokes: &[Stroke]) -> Vec<(Ink, Area, &Path2)> {
    strokes
        .iter()
        .filter_map(|stroke| Some((stroke.ink, area(&stroke.path)?, &stroke.path)))
        .collect()
}

fn shrunk(path: &Path2, scale: f64) -> Option<Path2> {
    let go = |p: P2| P2::new(p.x / scale, p.y / scale);
    match path {
        Path2::Line(a, b) => Some(Path2::Line(go(*a), go(*b))),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => Some(arc(go(*center), radius / scale, *from, *sweep)),
        _ => None,
    }
}

fn marks(strokes: &[Stroke]) -> (Vec<f64>, Vec<f64>) {
    let mut out = (Vec::new(), Vec::new());
    for stroke in strokes.iter().filter(|stroke| stroke.ink == Ink::Outline) {
        if let Path2::Line(a, b) = &stroke.path {
            if (a.x - b.x).abs() < SAME / 10.0 {
                out.0.push(a.x);
            } else if (a.y - b.y).abs() < SAME / 10.0 {
                out.1.push(a.y);
            }
        }
    }
    out
}

fn zoomed(view: &View, seen: &[Vec<Stroke>]) -> bool {
    if view.strokes.len() < 3 {
        return false;
    }
    ZOOMS.iter().any(|scale| {
        let small: Option<Vec<Stroke>> = view
            .strokes
            .iter()
            .map(|stroke| {
                Some(Stroke {
                    path: shrunk(&stroke.path, *scale)?,
                    ..stroke.clone()
                })
            })
            .collect();
        let Some(small) = small else { return false };
        let (across, along) = marks(&small);
        let (Some(x), Some(y)) = (across.first(), along.first()) else {
            return false;
        };
        seen.iter().any(|drawn| {
            let made = rows(drawn);
            let (columns, levels) = marks(drawn);
            columns.iter().any(|column| {
                levels.iter().any(|level| {
                    let by = P2::new(column - x, level - y);
                    small
                        .iter()
                        .all(|stroke| covered(stroke, by, &made, Some(stroke.ink)))
                })
            })
        })
    })
}

pub(crate) fn prove(name: &str, guess: &Guess, views: &[View]) -> Result<Proof, String> {
    let (design, bodies) = built(name, &guess.text)
        .map_err(|reports| reports.iter().map(Report::show).collect::<String>())?;
    let mut out = Proof::default();
    let mut seen: Vec<Vec<Stroke>> = Vec::new();
    let mut inks = views.iter().flat_map(|view| &view.strokes);
    let hidden = inks.any(|stroke| stroke.ink == Ink::Hidden);
    let plain = if hidden { Pass::Through } else { Pass::Outside };
    for (index, view) in views.iter().enumerate() {
        out.all += view.strokes.len();
        let shot = guess.shots.iter().find(|shot| shot.view == index);
        let drawn =
            shot.map(|shot| project(&design, &bodies, shot.camera, shot.cut.unwrap_or(plain)));
        let drawn = drawn.unwrap_or_default();
        let by = bold(&drawn)
            .map(|own| P2::new(own.low.x - view.area.low.x, own.low.y - view.area.low.y));
        let Some(by) = by else {
            if zoomed(view, &seen) {
                out.known += view.strokes.len();
                out.zooms.push(index);
                continue;
            }
            let rest = view.strokes.iter();
            out.left
                .extend(rest.map(|stroke| (index, stroke.ink, stroke.path.clone())));
            continue;
        };
        let made = rows(&drawn);
        for stroke in &view.strokes {
            if covered(stroke, by, &made, Some(stroke.ink)) {
                out.known += 1;
            } else {
                out.left.push((index, stroke.ink, stroke.path.clone()));
            }
        }
        let given = rows(&view.strokes);
        let back = P2::new(-by.x, -by.y);
        out.extra += drawn
            .iter()
            .filter(|stroke| !covered(stroke, back, &given, None))
            .count();
        seen.push(drawn);
    }
    Ok(out)
}
