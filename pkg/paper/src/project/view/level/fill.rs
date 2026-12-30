use std::collections::HashMap;
use std::sync::Mutex;

use arc_kernel::solid::Body;

pub(crate) use crate::ink::flat::{P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::detail::sifted;
use crate::project::view::level::draw::{Wet, emit};
use crate::project::view::level::pool::{Pool, Span};
use crate::project::view::level::{Medium, shelf};
use crate::project::view::lines::Center;
use crate::project::view::open::Piece;
use crate::project::view::sight::Plane;

const FINE: f64 = 0.5;
const PROBE: f64 = 0.05;
const LEAST: u32 = 8;
const MOST: f64 = 400.0;

struct Cut {
    medium: usize,
    window: Option<usize>,
    pool: Pool,
}

struct Line {
    span: Span,
    open: [bool; 2],
}

impl Line {
    fn long(&self) -> f64 {
        self.span.1 - self.span.0
    }
}

pub(crate) struct FillJob {
    view: String,
    pieces: Vec<Piece>,
    cuts: Vec<Cut>,
    fine: f64,
}

impl FillJob {
    pub(crate) fn new(
        view: &str,
        camera: &Camera,
        (plane, pieces): (Option<Plane>, Vec<Piece>),
        (media, bodies): (&[Medium], &[Body]),
        scale: f64,
    ) -> Self {
        let fine = FINE / scale;
        let mut cuts = Vec::new();
        for (index, medium) in media.iter().enumerate() {
            if !medium.shows(view) || camera.up.dot(medium.up) < 1.0 - 1e-9 {
                continue;
            }
            let mut known: Vec<(f64, Vec<Pool>)> = Vec::new();
            let windows: Vec<(Option<usize>, Plane)> = match plane {
                Some(plane) => vec![(None, plane)],
                None => pieces
                    .iter()
                    .enumerate()
                    .filter(|(_, piece)| piece.ring.iter().any(|p| p.y < medium.high))
                    .filter_map(|(at, piece)| Some((Some(at), piece.plane?)))
                    .collect(),
            };
            for (window, plane) in windows {
                let deep = camera.toward.dot(plane.at);
                let same = known.iter().find(|(own, _)| (own - deep).abs() < 1e-6);
                let pools = if let Some((_, pools)) = same {
                    pools.clone()
                } else {
                    let room = medium.room(bodies);
                    let pools = room.pools(bodies, (camera, plane), medium.high, fine);
                    known.push((deep, pools.clone()));
                    pools
                };
                cuts.extend(pools.into_iter().map(|pool| Cut {
                    medium: index,
                    window,
                    pool,
                }));
            }
        }
        Self {
            view: view.to_owned(),
            pieces,
            cuts,
            fine,
        }
    }

    fn shown(&self, window: Option<usize>, p: P2) -> bool {
        window.is_none_or(|at| {
            let mut own = self.pieces.iter().take(at + 1).rev();
            own.next().is_some_and(|piece| piece.bare(p)) && !own.any(|piece| piece.holds(p))
        })
    }

    fn spans(&self, cut: &Cut, bodies: &[Body], y: f64) -> Vec<Span> {
        let whole = cut.pool.spans(bodies, y);
        if cut.window.is_none() {
            return whole;
        }
        let held = |p: P2| self.shown(cut.window, p);
        whole
            .into_iter()
            .flat_map(|(low, high)| {
                let row = Path2::Line(P2::new(low, y), P2::new(high, y));
                let count = ((high - low) / self.fine).ceil().clamp(0.0, MOST);
                let mut fine = LEAST;
                while f64::from(fine) < count {
                    fine *= 2;
                }
                sifted(&row, fine, &held)
            })
            .filter_map(|path| match path {
                Path2::Line(a, b) => Some((a.x.min(b.x), a.x.max(b.x))),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn lines(&self, media: &[Medium], bodies: &[Body]) -> Vec<Center> {
        let mut out = Vec::new();
        for (index, medium) in media.iter().enumerate() {
            let own = self.cuts.iter().filter(|cut| cut.medium == index);
            let laid: Vec<Vec<Vec<Line>>> = own
                .map(|cut| {
                    let levels = medium.words.iter();
                    levels.map(|(y, _)| self.level(cut, bodies, *y)).collect()
                })
                .collect();
            let long = |cut: &[Vec<Line>]| cut.iter().flatten().map(Line::long).sum::<f64>();
            let most = laid.iter().map(|cut| long(cut)).fold(0.0, f64::max);
            let own = self.cuts.iter().filter(|cut| cut.medium == index);
            let shelves: Vec<Option<[(P2, P2); 2]>> = own
                .zip(&laid)
                .map(|(cut, lines)| {
                    let whole = |lines: &Vec<Line>| match lines.as_slice() {
                        [line] => Some(line.span),
                        _ => None,
                    };
                    let [(high, _), (low, _)] = medium.words.as_slice() else {
                        return None;
                    };
                    let span = lines.first().and_then(whole).filter(|_| medium.brief)?;
                    cut.window?;
                    let dry = |p: P2| self.shown(cut.window, p) && cut.pool.dry(bodies, p);
                    shelf::found(span, (*high, *low), FINE / self.fine, &dry)
                })
                .collect();
            let shelved = shelves.iter().position(Option::is_some);
            let told = shelved.or_else(|| laid.iter().position(|cut| long(cut) >= most));
            for (at, cut) in laid.iter().enumerate() {
                let mut own = shelves.get(at).copied().flatten().into_iter().flatten();
                for ((y, text), lines) in medium.words.iter().zip(cut) {
                    let shelf = own.next().filter(|_| told == Some(at));
                    let best = lines
                        .iter()
                        .enumerate()
                        .max_by(|(_, a), (_, b)| {
                            let free = |line: &Line| line.open[0] || line.open[1];
                            free(a).cmp(&free(b)).then(a.long().total_cmp(&b.long()))
                        })
                        .map(|(at, _)| at)
                        .filter(|_| told == Some(at));
                    for (place, line) in lines.iter().enumerate() {
                        out.push(Center::Level {
                            from: P2::new(line.span.0, *y),
                            to: P2::new(line.span.1, *y),
                            text: if best == Some(place) {
                                text.clone()
                            } else {
                                String::new()
                            },
                            open: line.open,
                            shelf: shelf.filter(|_| best == Some(place)),
                            mode: medium.mode,
                        });
                    }
                }
            }
        }
        out
    }

    fn level(&self, cut: &Cut, bodies: &[Body], y: f64) -> Vec<Line> {
        let spans = self.spans(cut, bodies, y).into_iter();
        spans
            .map(|(low, high)| Line {
                span: (low, high),
                open: [low - PROBE, high + PROBE]
                    .map(|x| cut.window.is_some() && cut.pool.holds(bodies, P2::new(x, y))),
            })
            .collect()
    }

    fn rows(&self, media: &[Medium], bodies: &[Body], scale: f64) -> Vec<Stroke> {
        let mut out = Vec::new();
        for cut in &self.cuts {
            let (Some(medium), Some((low, high))) = (media.get(cut.medium), cut.pool.reach())
            else {
                continue;
            };
            emit(
                medium,
                &Wet {
                    low,
                    high,
                    scale,
                    spans: &|y| self.spans(cut, bodies, y),
                    free: &|p| self.shown(cut.window, p) && cut.pool.holds(bodies, p),
                },
                &mut out,
            );
        }
        out
    }
}

pub(crate) struct FillSet<'a> {
    media: Vec<Medium>,
    bodies: &'a [Body],
    jobs: Vec<FillJob>,
    known: Mutex<HashMap<(String, u64), Vec<Stroke>>>,
}

impl<'a> FillSet<'a> {
    pub(crate) fn new(media: Vec<Medium>, bodies: &'a [Body], jobs: Vec<FillJob>) -> Self {
        Self {
            media,
            bodies,
            jobs,
            known: Mutex::default(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.media.is_empty() || self.jobs.is_empty()
    }

    pub(crate) fn draw(
        &self,
        view: &str,
        frame: &crate::layout::marks::Frame,
        items: &mut Vec<crate::ink::paper::Item>,
    ) {
        let extra = frame.strokes(&self.strokes(view, frame.scale));
        items.extend(extra.into_iter().map(crate::ink::paper::Item::Stroke));
    }

    fn strokes(&self, view: &str, scale: f64) -> Vec<Stroke> {
        let key = (view.to_owned(), scale.to_bits());
        let known = self.known.lock().ok().and_then(|own| own.get(&key).cloned());
        if let Some(known) = known {
            return known;
        }
        let jobs = self.jobs.iter().filter(|job| job.view == view);
        let made: Vec<Stroke> = jobs
            .flat_map(|job| job.rows(&self.media, self.bodies, scale))
            .collect();
        if let Ok(mut own) = self.known.lock() {
            own.insert(key, made.clone());
        }
        made
    }
}
