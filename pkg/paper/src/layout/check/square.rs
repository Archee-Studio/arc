use std::collections::HashMap;

use crate::ink::flat::{Ink, P2, Path2, cell_coord, near};
use crate::ink::paper::Sheet;
use crate::layout::check::Told;
use crate::layout::check::stroke::{Found, Seg, Soup};

const MEET: f64 = 0.25;
const LEAST: f64 = 3.0;
const SQUARE: f64 = 0.14;
const PAIR: f64 = 3.0;
const DOUBLE: f64 = 0.5;
const SAME: f64 = 1.0;
const SIDE: f64 = 0.8;
const SEAT: f64 = 1.5;
const GRID: f64 = 100.0;

type Key = (i64, i64, i64, i64, i64);

fn key(path: &Path2) -> Key {
    let (a, b) = (path.at(0.0), path.at(1.0));
    let cell = |v: f64| cell_coord((v * GRID).round(), 1.0).unwrap_or(0);
    (
        cell(a.x),
        cell(a.y),
        cell(b.x),
        cell(b.y),
        cell(path.length()),
    )
}

fn owners(sheet: &Sheet, soup: &Soup) -> HashMap<usize, String> {
    let mut by: HashMap<Key, Vec<usize>> = HashMap::new();
    for (id, pen) in soup.pens.iter().enumerate() {
        if pen.ink == Ink::Outline && !pen.solid && pen.path.length() >= LEAST {
            by.entry(key(&pen.path)).or_default().push(id);
        }
    }
    let mut out = HashMap::new();
    for part in sheet.parts.iter().filter(|part| part.cast) {
        let name = part.part.rsplit('.').next().unwrap_or("").to_owned();
        for path in &part.paths {
            for id in by.get(&key(path)).into_iter().flatten() {
                out.insert(*id, name.clone());
            }
        }
    }
    out
}

fn unit(a: P2, b: P2) -> P2 {
    a.way(b)
}

fn doubled(soup: &Soup, seg: &Seg) -> bool {
    let mid = seg.a.mix(seg.b, 0.5);
    let d = unit(seg.a, seg.b);
    let mut found = false;
    soup.around(mid, PAIR, |other| {
        if other.id == seg.id || other.a.to(other.b) < PAIR {
            return;
        }
        let e = unit(other.a, other.b);
        let gap = near(other.a, other.b, mid);
        found |= (DOUBLE..PAIR).contains(&gap)
            && d.x.mul_add(e.y, -(d.y * e.x)).abs() < 0.05
            && soup
                .pens
                .get(other.id)
                .is_some_and(|pen| pen.ink == Ink::Outline && !pen.solid);
    });
    found
}

fn inside(ring: &[P2], p: P2) -> bool {
    let mut odd = false;
    for pair in ring.windows(2) {
        let [a, b] = *pair else { continue };
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
    }
    odd
}

fn seam(soup: &Soup, at: P2) -> bool {
    let rings: Vec<&[P2]> = soup
        .pens
        .iter()
        .filter(|pen| pen.solid)
        .filter_map(|pen| match &pen.path {
            Path2::Poly(points) => Some(points.as_slice()),
            _ => None,
        })
        .collect();
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
        .iter()
        .all(|(x, y)| {
            let p = P2::new(at.x + x * SIDE, at.y + y * SIDE);
            rings.iter().any(|ring| inside(ring, p))
        })
}

fn centre(path: &Path2, end: P2) -> Option<P2> {
    match path {
        Path2::Arc { center, .. } | Path2::Ellipse { center, .. } => Some(*center),
        Path2::Line(..) => None,
        _ => {
            let long = path.length();
            let first = path.at(0.0).to(end) < path.at(1.0).to(end);
            let at = |step: f64| {
                let t = (step * 1.5 / long).min(1.0);
                path.at(if first { t } else { 1.0 - t })
            };
            let (a, b, c) = (at(0.0), at(1.0), at(2.0));
            let det = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
            if det.abs() < 1e-6 {
                return None;
            }
            let (qa, qb, qc) = (
                a.x * a.x + a.y * a.y,
                b.x * b.x + b.y * b.y,
                c.x * c.x + c.y * c.y,
            );
            Some(P2::new(
                (qa * (b.y - c.y) + qb * (c.y - a.y) + qc * (a.y - b.y)) / det,
                (qa * (c.x - b.x) + qb * (a.x - c.x) + qc * (b.x - a.x)) / det,
            ))
        }
    }
}

fn bore(soup: &Soup, round: &Seg, line: &Seg, end: P2) -> bool {
    soup.pens
        .get(round.id)
        .and_then(|pen| centre(&pen.path, end))
        .is_some_and(|center| near(line.a, line.b, center) < SEAT)
}

fn square(d: P2, e: P2) -> bool {
    let cos = d.x.mul_add(e.x, d.y * e.y).abs();
    cos < SQUARE
}

#[cfg_attr(not(test), expect(dead_code, reason = "measured 7.8 of 10 right, stays out of the check"))]
pub(crate) fn square_corners(sheet: &Sheet, soup: &Soup, out: &mut Vec<Told>) {
    let cast = owners(sheet, soup);
    if cast.is_empty() {
        return;
    }
    let mut seen: Vec<P2> = Vec::new();
    let mut found = Found::default();
    for seg in &soup.segs {
        let Some(name) = cast.get(&seg.id) else {
            continue;
        };
        for (end, far) in [(seg.a, seg.b), (seg.b, seg.a)] {
            let d = unit(end, far);
            let mut hit = false;
            soup.around(end, MEET * 1.5, |other| {
                if !cast.contains_key(&other.id)
                    || (other.a == seg.a && other.b == seg.b)
                    || near(other.a, other.b, end) > MEET
                {
                    return;
                }
                let dir = if other.b.to(end) <= MEET {
                    unit(other.b, other.a)
                } else {
                    unit(other.a, other.b)
                };
                hit |= square(d, dir)
                    && !doubled(soup, seg)
                    && !doubled(soup, other)
                    && !bore(soup, seg, other, end)
                    && !bore(soup, other, seg, end);
            });
            if hit && !seen.iter().any(|known| known.to(end) < SAME) && !seam(soup, end) {
                seen.push(end);
                found.add_to(sheet, name, end);
            }
        }
    }
    found.tell(
        out,
        "a cast part has a square corner",
        "square corners on a cast part",
        "round it as a casting is rounded, or mark the faces as machined",
    );
}

#[cfg(test)]
mod tests {
    use super::square_corners;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Drawing, Item, Sheet};
    use crate::layout::check::stroke::Soup;

    fn line(a: (f64, f64), b: (f64, f64)) -> Path2 {
        Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1))
    }

    fn told(paths: Vec<Path2>, cast: bool) -> usize {
        let mut sheet = Sheet::blank(1.0);
        sheet.items = paths
            .iter()
            .map(|path| {
                Item::Stroke(Stroke {
                    ink: Ink::Outline,
                    path: path.clone(),
                })
            })
            .collect();
        sheet.parts.push(Drawing {
            part: "box.base".to_owned(),
            paths,
            axes: Vec::new(),
            faces: Vec::new(),
            layer: None,
            cast,
        });
        let mut out = Vec::new();
        square_corners(&sheet, &Soup::of(&sheet), &mut out);
        out.len()
    }

    fn corner() -> Vec<Path2> {
        vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((40.0, 0.0), (40.0, 30.0)),
        ]
    }

    #[test]
    fn a_square_corner_of_a_cast_part_is_a_fault() {
        assert_eq!(told(corner(), true), 1);
    }

    #[test]
    fn the_same_corner_of_a_machined_part_is_no_fault() {
        assert_eq!(told(corner(), false), 0);
    }

    #[test]
    fn a_rounded_corner_is_no_fault() {
        let round = Path2::Arc {
            center: P2::new(35.0, 5.0),
            radius: 5.0,
            from: -std::f64::consts::FRAC_PI_2,
            sweep: std::f64::consts::FRAC_PI_2,
        };
        let paths = vec![
            line((0.0, 0.0), (35.0, 0.0)),
            round,
            line((40.0, 5.0), (40.0, 30.0)),
        ];
        assert_eq!(told(paths, true), 0);
    }

    #[test]
    fn a_slanted_corner_is_no_fault() {
        let paths = vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((40.0, 0.0), (28.0, 30.0)),
        ];
        assert_eq!(told(paths, true), 0);
    }
}
