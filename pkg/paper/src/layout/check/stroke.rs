use std::collections::HashMap;

use crate::ink::flat::{Ink, P2, Path2, near, sampled};
use crate::ink::paper::{Item, Sheet};

const CELL: f64 = 3.0;
const STEP: f64 = 0.8;

#[derive(Clone, Copy)]
pub(crate) struct Seg {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) id: usize,
}

pub(crate) struct Pen {
    pub(crate) ink: Ink,
    pub(crate) path: Path2,
    pub(crate) solid: bool,
}

#[derive(Default)]
pub(crate) struct Soup {
    pub(crate) pens: Vec<Pen>,
    pub(crate) segs: Vec<Seg>,
    cells: HashMap<(i64, i64), Vec<u32>>,
}

fn cell(v: f64) -> i64 {
    (v / CELL).floor() as i64
}

pub(crate) fn points(path: &Path2) -> Vec<P2> {
    match path {
        Path2::Line(a, b) => vec![*a, *b],
        Path2::Poly(points) => points.clone(),
        _ => {
            let count = (path.length() / STEP).ceil().clamp(8.0, 600.0) as u32;
            (0..=count)
                .map(|step| path.at(f64::from(step) / f64::from(count)))
                .collect()
        }
    }
}

impl Soup {
    pub(crate) fn of(sheet: &Sheet) -> Self {
        let mut soup = Self::default();
        soup.items(&sheet.items);
        soup
    }

    fn items(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Stroke(stroke) => {
                    let solid = stroke.ink != Ink::Dim && stroke.ink != Ink::Text;
                    if solid {
                        self.add(stroke.ink, stroke.path.clone(), false);
                    }
                }
                Item::Sign(sign) => self.items(&sign.placed()),
                Item::Hatch(hatch) => {
                    for ring in &hatch.loops {
                        self.face(sampled(ring, 24));
                    }
                }
                Item::Fill(ring) | Item::Shade { points: ring, .. } => self.face(ring.clone()),
                _ => {}
            }
        }
    }

    fn face(&mut self, mut ring: Vec<P2>) {
        ring.extend(ring.first().copied());
        if ring.len() > 2 {
            self.add(Ink::Outline, Path2::Poly(ring), true);
        }
    }

    fn add(&mut self, ink: Ink, path: Path2, face: bool) {
        let id = self.pens.len();
        let pts = points(&path);
        for pair in pts.windows(2) {
            let [a, b] = *pair else { continue };
            let at = u32::try_from(self.segs.len()).unwrap_or(u32::MAX);
            self.segs.push(Seg { a, b, id });
            let steps = (a.to(b) / (CELL / 6.0)).ceil().max(1.0) as u32;
            let mut last = None;
            for step in 0..=steps {
                let p = a.mix(b, f64::from(step) / f64::from(steps));
                let key = (cell(p.x), cell(p.y));
                if last != Some(key) {
                    self.cells.entry(key).or_default().push(at);
                    last = Some(key);
                }
            }
        }
        self.pens.push(Pen {
            ink,
            path,
            solid: face,
        });
    }

    pub(crate) fn around(&self, p: P2, reach: f64, mut each: impl FnMut(&Seg)) {
        let (x0, x1) = (cell(p.x - reach), cell(p.x + reach));
        let (y0, y1) = (cell(p.y - reach), cell(p.y + reach));
        for x in x0..=x1 {
            for y in y0..=y1 {
                for at in self.cells.get(&(x, y)).into_iter().flatten() {
                    if let Some(seg) = self.segs.get(*at as usize) {
                        each(seg);
                    }
                }
            }
        }
    }

    pub(crate) fn touched(&self, p: P2, own: usize, reach: f64) -> bool {
        let mut hit = false;
        self.around(p, reach * 1.5, |seg| {
            let wide = if self
                .pens
                .get(seg.id)
                .is_some_and(|pen| pen.ink == Ink::Center)
            {
                reach * 1.5
            } else {
                reach
            };
            hit |= seg.id != own && near(seg.a, seg.b, p) <= wide && self.joins(seg.id);
        });
        hit
    }

    pub(crate) fn joins(&self, id: usize) -> bool {
        self.pens
            .get(id)
            .is_some_and(|pen| matches!(pen.ink, Ink::Outline | Ink::Thin | Ink::Center))
    }
}

pub(crate) fn named(sheet: &Sheet, at: P2) -> String {
    let mut best = (f64::MAX, "");
    for part in &sheet.parts {
        for path in &part.paths {
            for pair in points(path).windows(2) {
                let [a, b] = *pair else { continue };
                let gap = near(a, b, at);
                if gap < best.0 {
                    best = (gap, part.part.as_str());
                }
            }
        }
    }
    best.1.rsplit('.').next().unwrap_or("").to_owned()
}
