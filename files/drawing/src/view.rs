use std::borrow::Borrow;

use arc_cad::{Camera, Ink, P2, Path2, Stroke};

use crate::ink::Drawing;
use crate::ring::{Area, Hand, NEAR, Shapes, area, extent, moved, shapes};

const CRACK: f64 = 0.6;
const SHARE: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layout {
    First,
    Third,
}

#[derive(Debug)]
pub(crate) struct View {
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) fills: Vec<Vec<Vec<Path2>>>,
    pub(crate) area: Area,
    pub(crate) shapes: Shapes,
    pub(crate) centers: Vec<Path2>,
}

impl View {
    pub(crate) fn paths(&self, ink: Ink) -> Vec<Path2> {
        self.strokes
            .iter()
            .filter(|stroke| stroke.ink == ink)
            .map(|stroke| stroke.path.clone())
            .collect()
    }

    pub(crate) fn outline(&self) -> Option<usize> {
        let size = |index: usize| {
            let ring = self.shapes.rings.get(index)?;
            let own = ring.extent()?;
            let same = (own.wide() - self.area.wide()).abs() < 2.0 * NEAR
                && (own.high() - self.area.high()).abs() < 2.0 * NEAR;
            same.then(|| ring.turn())
        };
        (0..self.shapes.rings.len())
            .filter_map(|index| Some((index, size(index)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    pub(crate) fn axial(&self) -> bool {
        let axis = self.area.middle().y;
        let on = self.centers.iter().filter_map(area).filter(|own| {
            (own.low.y - axis).abs() < 5.0 * NEAR && (own.high.y - axis).abs() < 5.0 * NEAR
        });
        on.reduce(Area::joined).is_some_and(|own| {
            own.low.x < self.area.low.x + NEAR && own.high.x > self.area.high.x - NEAR
        })
    }

    pub(crate) fn turned(&self) -> Self {
        let go = |p: P2| P2::new(-p.y, p.x);
        let path = |path: &Path2| moved(path, &go, Hand::Same);
        let strokes: Vec<Stroke> = self
            .strokes
            .iter()
            .map(|stroke| Stroke {
                ink: stroke.ink,
                path: path(&stroke.path),
            })
            .collect();
        let fills = self.fills.iter().map(|fill| {
            let rows = fill.iter().map(|row| row.iter().map(path).collect());
            rows.collect()
        });
        Self::new(
            strokes,
            fills.collect(),
            self.centers.iter().map(path).collect(),
        )
        .unwrap_or_else(|| Self {
            strokes: Vec::new(),
            fills: Vec::new(),
            area: self.area,
            shapes: Shapes::default(),
            centers: Vec::new(),
        })
    }

    fn new(strokes: Vec<Stroke>, fills: Vec<Vec<Vec<Path2>>>, centers: Vec<Path2>) -> Option<Self> {
        let bold = strokes.iter().filter(|stroke| stroke.ink == Ink::Outline);
        let bold: Vec<Path2> = bold.map(|stroke| stroke.path.clone()).collect();
        Some(Self {
            area: extent(&bold)?,
            shapes: shapes(&bold),
            strokes,
            fills,
            centers,
        })
    }
}

fn clumps(paths: &[Area], gap: f64) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for own in paths {
        let mut own = *own;
        while let Some(index) = out.iter().position(|known| known.meets(own, gap)) {
            own = own.joined(out.swap_remove(index));
        }
        out.push(own);
    }
    out
}

fn framed(drawing: &Drawing) -> Vec<Path2> {
    let bold = drawing
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline);
    let mut paths: Vec<Path2> = bold.map(|stroke| stroke.path.clone()).collect();
    for _ in 0..3 {
        let Some(all) = extent(&paths) else { break };
        let found = shapes(&paths);
        let sheet = found.rings.iter().find(|ring| {
            let own = ring.extent();
            let box4 = ring.paths.len() == 4
                && ring
                    .paths
                    .iter()
                    .all(|path| matches!(path, Path2::Line(..)));
            let round = own.is_some_and(|own| {
                own.wide() > 0.9 * all.wide()
                    && own.high() > 0.9 * all.high()
                    && !drawing.sizes.is_empty()
                    && drawing.sizes.iter().all(|size| own.holds(size.at))
                    && paths
                        .iter()
                        .filter_map(area)
                        .filter(|one| {
                            one.low.x > own.low.x + NEAR
                                && one.high.x < own.high.x - NEAR
                                && one.low.y > own.low.y + NEAR
                                && one.high.y < own.high.y - NEAR
                        })
                        .count()
                        > 3
            });
            box4 && round
        });
        let Some(sheet) = sheet.and_then(|ring| ring.extent()) else {
            break;
        };
        paths.retain(|path| {
            area(path).is_none_or(|one| {
                one.low.x > sheet.low.x + NEAR
                    && one.high.x < sheet.high.x - NEAR
                    && one.low.y > sheet.low.y + NEAR
                    && one.high.y < sheet.high.y - NEAR
            })
        });
    }
    paths
}

pub(crate) fn frame(drawing: &Drawing) -> Option<Area> {
    let strokes = drawing.strokes.iter();
    let edge = strokes.clone().filter(|stroke| stroke.ink == Ink::Frame);
    let edge = extent(edge.map(|stroke| &stroke.path));
    let bold = strokes.filter(|stroke| stroke.ink == Ink::Outline);
    let bold = extent(bold.map(|stroke| &stroke.path));
    let inner = extent(&framed(drawing));
    let ruled = bold.filter(|bold| inner.is_some_and(|inner| inner.wide() < bold.wide()));
    edge.filter(|edge| inner.is_none_or(|inner| edge.holds(inner.low) && edge.holds(inner.high)))
        .or(ruled)
}

fn whole(groups: Vec<Area>) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for mut own in groups {
        let long = |one: Area| one.wide().max(one.high());
        while let Some(index) = out.iter().position(|known| {
            let crack = CRACK.min(SHARE * long(*known).min(long(own)));
            known.meets(own, crack)
        }) {
            own = own.joined(out.swap_remove(index));
        }
        out.push(own);
    }
    out
}

pub(crate) fn views(drawing: &Drawing) -> Vec<View> {
    let bold = framed(drawing);
    let hidden = drawing
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Hidden)
        .filter_map(|stroke| area(&stroke.path));
    let solid: Vec<Area> = bold.iter().filter_map(area).collect();
    let groups = clumps(&solid, 2.0 * NEAR);
    let reach: Vec<Area> = groups.iter().copied().chain(hidden).collect();
    let groups = whole(clumps(&clumps(&reach, 2.0 * NEAR), 2.0 * NEAR));
    let mut out = Vec::new();
    for group in groups {
        let within = |path: &Path2| area(path).is_some_and(|own| group.meets(own, NEAR));
        let inside = |path: &Path2| {
            area(path).is_some_and(|own| {
                let grown = Area {
                    low: group.low.shift(-0.01, -0.01),
                    high: group.high.shift(0.01, 0.01),
                };
                grown.holds(own.low) && grown.holds(own.high)
            })
        };
        let mut strokes: Vec<Stroke> = bold
            .iter()
            .filter(|path| inside(path))
            .map(|path| Stroke {
                ink: Ink::Outline,
                path: path.clone(),
            })
            .collect();
        strokes.extend(
            drawing
                .strokes
                .iter()
                .filter(|stroke| matches!(stroke.ink, Ink::Hidden | Ink::Thin))
                .filter(|stroke| inside(&stroke.path))
                .cloned(),
        );
        let fills = drawing
            .fills
            .iter()
            .filter(|fill| {
                fill.iter().flatten().all(inside) && fill.iter().any(|row| !row.is_empty())
            })
            .cloned()
            .collect();
        let centers = drawing
            .strokes
            .iter()
            .filter(|stroke| stroke.ink == Ink::Center && within(&stroke.path))
            .map(|stroke| stroke.path.clone())
            .collect();
        out.extend(View::new(strokes, fills, centers));
    }
    out.sort_by(|a, b| (b.area.wide() * b.area.high()).total_cmp(&(a.area.wide() * a.area.high())));
    out
}

pub(crate) fn cameras<V: Borrow<View>>(
    views: &[V],
    first: usize,
    camera: Camera,
    layout: Layout,
) -> Vec<Option<Camera>> {
    let mut out: Vec<Option<Camera>> = vec![None; views.len()];
    if let Some(own) = out.get_mut(first) {
        *own = Some(camera);
    }
    let mut queue = vec![first];
    while let Some(index) = queue.pop() {
        let own = views.get(index).map(Borrow::borrow);
        let Some((own, Some(camera))) = own.zip(out.get(index).copied()) else {
            continue;
        };
        for (other, view) in views.iter().map(Borrow::borrow).enumerate() {
            if out.get(other).is_none_or(Option::is_some) {
                continue;
            }
            let level = (own.area.low.y - view.area.low.y).abs() < 5.0 * NEAR
                && (own.area.high.y - view.area.high.y).abs() < 5.0 * NEAR;
            let plumb = (own.area.low.x - view.area.low.x).abs() < 5.0 * NEAR
                && (own.area.high.x - view.area.high.x).abs() < 5.0 * NEAR;
            let cut = !view.fills.is_empty() && own.fills.is_empty();
            let made = if level && cut && (own.area.wide() - view.area.wide()).abs() < 5.0 * NEAR {
                camera
            } else if level {
                let right = view.area.low.x > own.area.low.x;
                let toward = if right == (layout == Layout::Third) {
                    camera.right
                } else {
                    -camera.right
                };
                Camera {
                    right: camera.up.cross(toward),
                    up: camera.up,
                    toward,
                }
            } else if plumb {
                let above = view.area.low.y > own.area.low.y;
                let toward = if above == (layout == Layout::Third) {
                    camera.up
                } else {
                    -camera.up
                };
                Camera {
                    right: camera.right,
                    up: toward.cross(camera.right),
                    toward,
                }
            } else {
                continue;
            };
            if let Some(slot) = out.get_mut(other) {
                *slot = Some(made);
            }
            queue.push(other);
        }
    }
    out
}

#[cfg(test)]
#[path = "view.test.rs"]
mod tests;
