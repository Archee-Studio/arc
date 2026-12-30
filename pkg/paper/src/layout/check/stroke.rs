use std::collections::{BTreeMap, HashMap};

use crate::ink::flat::{Ink, P2, Path2, cell_coord, near, sampled};
use crate::ink::paper::{Item, Sheet};
use crate::layout::check::Told;

const CELL: f64 = 3.0;
const STEP: f64 = 0.8;
const SHOWN: usize = 3;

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
    cell_coord(v, CELL).unwrap_or(0)
}

pub(super) fn steps(v: f64) -> u32 {
    cell_coord(v, 1.0)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1)
}

pub(crate) fn points(path: &Path2) -> Vec<P2> {
    match path {
        Path2::Line(a, b) => vec![*a, *b],
        Path2::Poly(points) => points.clone(),
        _ => {
            let count = steps((path.length() / STEP).ceil().clamp(8.0, 600.0));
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
            let steps = steps((a.to(b) / (CELL / 6.0)).ceil().max(1.0));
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
                    if let Some(seg) = usize::try_from(*at).ok().and_then(|i| self.segs.get(i)) {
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

pub(crate) fn viewed(sheet: &Sheet, at: P2) -> String {
    let mut best: Option<(f64, &str)> = None;
    for (name, [x0, y0, x1, y1]) in &sheet.views {
        if at.x < x0 - 1.0 || at.x > x1 + 1.0 || at.y < y0 - 1.0 || at.y > y1 + 1.0 {
            continue;
        }
        let size = (x1 - x0) * (y1 - y0);
        if best.is_none_or(|(known, _)| size < known) {
            best = Some((size, name));
        }
    }
    best.map(|(_, name)| name.to_owned()).unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct Found(BTreeMap<(String, String), (usize, Vec<P2>)>);

impl Found {
    pub(crate) fn add(&mut self, sheet: &Sheet, at: P2) {
        self.add_to(sheet, &named(sheet, at), at);
    }

    pub(crate) fn add_to(&mut self, sheet: &Sheet, name: &str, at: P2) {
        let name = name.split('#').next().unwrap_or("").to_owned();
        let slot = self.0.entry((name, viewed(sheet, at))).or_default();
        slot.0 += 1;
        if slot.1.len() < SHOWN {
            slot.1.push(at);
        }
    }

    pub(crate) fn tell(self, out: &mut Vec<Told>, one: &str, many: &str, advice: &str) {
        for ((name, view), (count, at)) in self.0 {
            let spots: Vec<String> = at
                .iter()
                .map(|p| format!("{:.0}, {:.0}", p.x, p.y))
                .collect();
            let what = if count == 1 {
                one.to_owned()
            } else {
                format!("{count} {many}")
            };
            let place = if view.is_empty() {
                name.clone()
            } else {
                format!("{name} in view {view}")
            };
            out.push(Told::fault(
                &name,
                format!(
                    "{place}: {what}, near {} mm on the sheet; {advice}",
                    spots.join("; ")
                ),
            ));
        }
    }
}
