use arc_kernel::solid::{Body, Box3, Shape, V3};

use crate::ink::norm::SOFT_SOLID;
use crate::project::view::camera::Camera;
use crate::project::view::open::Piece;
use crate::project::view::section::Loop;

const FAR: f64 = 1e4;
const SHEET: f64 = 11.0;
const SQUARE: f64 = 1e-6;
const STEPS: u32 = 240;
const HALVES: u32 = 12;
const SHORT: f64 = 0.2;

struct Sheet {
    middle: V3,
    normal: V3,
    thick: f64,
    half: Option<f64>,
}

fn turned(body: &Body) -> Option<Sheet> {
    let mut solids = body.leaves.iter().filter(|leaf| !leaf.cut);
    let (Some(leaf), None) = (solids.next(), solids.next()) else {
        return None;
    };
    let Shape::Turn { outline, .. } = &leaf.shape else {
        return None;
    };
    let ((from, _), (to, r)) = outline.bounds();
    Some(Sheet {
        middle: leaf.pose.apply(V3::X * f64::midpoint(from, to)),
        normal: leaf.pose.x.unit(),
        thick: to - from,
        half: Some(r),
    })
}

fn flat(bounds: &Box3) -> Sheet {
    let size = bounds.size();
    let (normal, thick) = [(V3::X, size.x), (V3::Y, size.y), (V3::Z, size.z)]
        .into_iter()
        .fold(
            (V3::X, f64::MAX),
            |best, next| {
                if next.1 < best.1 { next } else { best }
            },
        );
    Sheet {
        middle: bounds.middle(),
        normal,
        thick,
        half: None,
    }
}

fn reach(sheet: &Sheet, bounds: &Box3, across: V3) -> f64 {
    let size = bounds.size();
    sheet.half.unwrap_or_else(|| {
        0.5 * across.z.abs().mul_add(
            size.z,
            across.x.abs().mul_add(size.x, across.y.abs() * size.y),
        )
    })
}

fn front(bodies: &[Body], boxes: &[Option<Box3>], from: V3, toward: V3) -> Option<usize> {
    bodies
        .iter()
        .zip(boxes)
        .enumerate()
        .filter(|(_, (_, around))| around.is_some_and(|around| around.hit(from, toward)))
        .filter_map(|(index, (body, _))| {
            let near = body
                .spans(from, toward)
                .iter()
                .map(|span| span.1)
                .reduce(f64::max)?;
            Some((index, near))
        })
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .map(|(index, _)| index)
}

fn runs(from: f64, to: f64, seen: &dyn Fn(f64) -> bool) -> Vec<(f64, f64)> {
    let at = |step: u32| (to - from).mul_add(f64::from(step) / f64::from(STEPS), from);
    let edge = |mut off: f64, mut on: f64| {
        for _ in 0..HALVES {
            let middle = f64::midpoint(off, on);
            if seen(middle) {
                on = middle
            } else {
                off = middle
            }
        }
        on
    };
    let mut out = Vec::new();
    let mut open: Option<f64> = None;
    for step in 0..=STEPS {
        let here = at(step);
        match (open, seen(here)) {
            (None, true) => {
                open = Some(if step == 0 {
                    here
                } else {
                    edge(at(step - 1), here)
                });
            }
            (Some(start), false) => {
                out.push((start, edge(here, at(step - 1))));
                open = None;
            }
            _ => {}
        }
    }
    out.extend(open.map(|start| (start, to)));
    out
}

pub(crate) fn skins(
    bodies: &[Body],
    camera: &Camera,
    windows: &[Piece],
    scale: f64,
    soft: &[bool],
) -> Vec<(usize, Vec<Loop>)> {
    let toward = camera.toward;
    let boxes: Vec<Option<Box3>> = bodies.iter().map(Body::bounds).collect();
    let mut out = Vec::new();
    for (index, (body, around)) in bodies.iter().zip(&boxes).enumerate() {
        let Some(around) = around else { continue };
        if soft.get(index).copied().unwrap_or(false) {
            continue;
        }
        let sheet = turned(body).unwrap_or_else(|| flat(around));
        if sheet.thick * scale > SOFT_SOLID || sheet.normal.dot(toward).abs() > SQUARE {
            continue;
        }
        let across = sheet.normal.cross(toward).unit();
        let half = reach(&sheet, around, across);
        let deep = reach(&sheet, around, toward);
        if half.min(deep) * 2.0 < SHEET * sheet.thick {
            continue;
        }
        let base = sheet.middle - toward * FAR;
        let seen = |u: f64| {
            let p = camera.flat(sheet.middle + across * u);
            !windows.iter().any(|piece| piece.holds(p))
                && front(bodies, &boxes, base + across * u, toward) == Some(index)
        };
        let edge = SHORT.min(half / 10.0) / 10.0;
        let rise = sheet.normal * (0.5 * sheet.thick);
        let loops: Vec<Loop> = runs(edge - half, half - edge, &seen)
            .into_iter()
            .filter(|(a, b)| b - a > SHORT)
            .map(|(a, b)| {
                let a = if a <= edge - half { -half } else { a };
                let b = if b >= half - edge { half } else { b };
                [(a, -1.0), (b, -1.0), (b, 1.0), (a, 1.0)]
                    .map(|(u, side)| (camera.flat(sheet.middle + across * u + rise * side), 0.0))
                    .to_vec()
            })
            .collect();
        if !loops.is_empty() {
            out.push((index, loops));
        }
    }
    out
}
