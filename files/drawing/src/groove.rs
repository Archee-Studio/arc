use std::f64::consts::PI;

use arc_cad::{P2, Path2};
use arc_design::{Library, design};

use crate::ring::{NEAR, Ring};
use crate::view::View;

#[derive(Clone, Debug)]
pub(crate) struct Cut<'v> {
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) r: f64,
    pub(crate) width: f64,
    pub(crate) depth: Option<f64>,
    pub(crate) around: f64,
    pub(crate) round: bool,
    pub(crate) view: Option<&'v View>,
}

#[derive(Clone, Copy, Debug)]
struct Notch<'v> {
    r: f64,
    width: f64,
    depth: f64,
    around: f64,
    view: &'v View,
}

const KEY: &str = include_str!("key.arcl");

pub(crate) fn keyed(d: f64) -> Option<(f64, f64)> {
    let text = KEY.replace("50 mm", &format!("{d} mm"));
    let reader = |path: &str| (path == "key.arcl").then(|| text.clone());
    let library = Library::load("key.arcl", &reader).ok()?;
    let (found, _) = design(&library, None).ok()?;
    let pocket = found.root.find("slot")?.find("pocket")?;
    let read = |name: &str| Some(pocket.fact(name)?.number()?.base);
    Some((read("width")?, read("depth")?))
}

pub(crate) fn key(name: &str, d: &str, length: &str) -> Option<String> {
    let row = KEY
        .lines()
        .find_map(|line| line.trim().strip_prefix("slot = "))?;
    let row = row.replace("50 mm", d).replace("30 mm", length);
    Some(format!("{name} = {row}"))
}

fn notches(view: &View) -> Vec<Notch<'_>> {
    let rows = view.fills.iter().flatten().flatten();
    let edges: Vec<&Path2> = if view.fills.is_empty() {
        view.shapes
            .rings
            .iter()
            .flat_map(|ring| &ring.paths)
            .collect()
    } else {
        rows.collect()
    };
    let round = edges
        .iter()
        .filter_map(|path| match path {
            Path2::Arc { center, radius, .. } => Some((*center, *radius)),
            _ => None,
        })
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let Some((center, r)) = round else {
        return Vec::new();
    };
    edges
        .iter()
        .filter_map(|path| {
            let Path2::Line(a, b) = path else { return None };
            let middle = a.mix(*b, 0.5);
            let high = center.to(middle);
            let square = a.way(*b).dot(center.way(middle)).abs() < 1e-3;
            (square && high > NEAR && high < r - NEAR).then(|| {
                let turn = (middle.y - center.y).atan2(middle.x - center.x);
                Notch {
                    r,
                    width: a.to(*b),
                    depth: r - high,
                    around: (PI / 2.0 - turn).to_degrees().rem_euclid(360.0),
                    view,
                }
            })
        })
        .collect()
}

fn rounded(ring: &Ring) -> Option<(f64, f64, P2)> {
    let mut lines = 0;
    let mut size = None;
    for path in &ring.paths {
        match path {
            Path2::Line(a, b) if (a.y - b.y).abs() < NEAR => lines += 1,
            Path2::Arc { radius, sweep, .. } if (sweep.abs() - PI).abs() < 1e-3 => {
                size = Some(*radius);
            }
            _ => return None,
        }
    }
    let own = ring.extent()?;
    (lines == 2 && ring.paths.len() == 4).then_some(())?;
    Some((2.0 * size?, own.wide(), own.middle()))
}

pub(crate) fn cuts<'v>(
    main: &'v View,
    others: &[&'v View],
    radius: &dyn Fn(f64) -> f64,
    notch: &dyn Fn(f64) -> f64,
    turned: f64,
) -> Vec<Cut<'v>> {
    let seen: Vec<Notch<'v>> = others.iter().flat_map(|view| notches(view)).collect();
    let mut out = Vec::new();
    let axis = main.area.middle().y;
    for ring in main.shapes.rings.iter().filter(|ring| ring.plain) {
        let Some((width, length, middle)) = rounded(ring) else {
            continue;
        };
        if (middle.y - axis).abs() > 2.0 * NEAR {
            continue;
        }
        let x = middle.x - main.area.low.x;
        let r = radius(x);
        let found = seen.iter().find(|one| {
            (one.r - r).abs() < 2.0 * NEAR
                && (one.width - width).abs() < 2.0 * NEAR
                && (one.around - 90.0).abs() < 0.1
        });
        out.push(Cut {
            from: x - length / 2.0,
            to: x + length / 2.0,
            r,
            width,
            depth: found.map(|one| one.depth),
            around: 90.0,
            round: true,
            view: found.map(|one| one.view),
        });
    }
    let wide = main.area.wide();
    let steps = 2000_u32;
    let mut from: Option<f64> = None;
    let mut stops: Vec<f64> = main
        .shapes
        .rings
        .iter()
        .flat_map(|ring| &ring.paths)
        .chain(&main.shapes.loose)
        .flat_map(|path| [path.at(0.0).x, path.at(1.0).x])
        .map(|x| x - main.area.low.x)
        .collect();
    stops.sort_by(f64::total_cmp);
    let near = |x: f64| {
        stops
            .iter()
            .copied()
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or(x)
    };
    for step in 0..=steps {
        let x = (f64::from(step) + 0.37) * wide / f64::from(steps);
        let deep = step < steps && notch(x) > 0.05;
        match (deep, from) {
            (true, None) => from = Some(x),
            (false, Some(start)) => {
                from = None;
                let (a, b) = (near(start), near(x));
                let middle = f64::midpoint(a, b);
                let (r, depth) = (radius(middle), notch(middle));
                let found = seen.iter().find(|one| {
                    (one.r - r).abs() < 2.0 * NEAR
                        && (one.depth - depth).abs() < 5.0 * NEAR
                        && (one.around - turned).abs() < 0.1
                });
                let Some(found) = found else { continue };
                out.push(Cut {
                    from: a,
                    to: b,
                    r,
                    width: found.width,
                    depth: Some(depth),
                    around: turned,
                    round: true,
                    view: Some(found.view),
                });
            }
            _ => {}
        }
    }
    out
}
