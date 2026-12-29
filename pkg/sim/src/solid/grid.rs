use arc_kernel::solid::{Box3, V3};

use super::surface::Surface;

const PER_RADIUS: f64 = 0.24;
const GROW: f64 = 1.2;
const FINEST: f64 = 0.1;
const MOST_CELLS: usize = 40_000;
const CELLS: f64 = 1200.0;

#[derive(Clone, Debug)]
pub(crate) struct Lattice {
    pub nodes: Vec<V3>,
    pub tets: Vec<[usize; 4]>,
}

fn count(value: f64, most: u32) -> u32 {
    (1..most).find(|step| f64::from(*step) >= value).unwrap_or(most)
}

fn part(v: V3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

struct Band {
    low: f64,
    high: f64,
    size: f64,
}

fn size_at(x: f64, whole: f64, bands: &[Band]) -> f64 {
    bands.iter().fold(whole, |least, band| {
        let away = (band.low - x).max(x - band.high).max(0.0);
        least.min(GROW.mul_add(away, band.size))
    })
}

fn stations(axis: usize, area: &Box3, all: &[Surface], whole: f64, scale: f64) -> Vec<f64> {
    let (low, high) = (part(area.low, axis), part(area.high, axis));
    let near = (high - low) * 1e-7;
    let mut stops = vec![low, high];
    for (at, way) in all.iter().filter_map(Surface::plane) {
        let x = part(at, axis);
        if part(way, axis).abs() > 1.0 - 1e-12 && x > low && x < high {
            stops.push(x);
        }
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < near);
    let bands: Vec<Band> = all
        .iter()
        .filter(|surface| part(surface.axis, axis).abs() < 0.99)
        .filter_map(|surface| {
            Some(Band {
                low: part(surface.bounds.low, axis),
                high: part(surface.bounds.high, axis),
                size: (surface.radius? * PER_RADIUS * scale).max(whole * FINEST),
            })
        })
        .collect();
    let mut out = vec![low];
    for pair in stops.windows(2) {
        let [a, b] = *pair else { continue };
        let slice = (b - a) / 64.0;
        let mut sums = vec![0.0];
        let mut sum = 0.0;
        for step in 0..64_u32 {
            sum += slice / size_at((f64::from(step) + 0.5).mul_add(slice, a), whole, &bands);
            sums.push(sum);
        }
        let cells = count(sum, 4000);
        for cell in 1..cells {
            let goal = sum * f64::from(cell) / f64::from(cells);
            let mut from = a;
            for step in sums.windows(2) {
                let [s0, s1] = *step else { continue };
                if goal <= s1 {
                    out.push(((goal - s0) / (s1 - s0)).mul_add(slice, from));
                    break;
                }
                from += slice;
            }
        }
        out.push(b);
    }
    out
}

const PATHS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 3, 2, 7],
    [0, 2, 6, 7],
    [0, 6, 4, 7],
    [0, 4, 5, 7],
    [0, 5, 1, 7],
];

pub(crate) fn lattice(area: &Box3, all: &[Surface], scale: f64) -> Lattice {
    let size = area.size();
    let mut whole = (size.x * size.y * size.z / CELLS).cbrt() * scale;
    let least = size.x.min(size.y).min(size.z);
    whole = whole.min(least * scale);
    let grid = |whole: f64| [0, 1, 2].map(|axis| stations(axis, area, all, whole, scale));
    let mut lines = grid(whole);
    while lines.iter().map(|line| line.len() - 1).product::<usize>() > MOST_CELLS {
        whole *= 1.25;
        let next = grid(whole);
        let same = next.iter().map(Vec::len).eq(lines.iter().map(Vec::len));
        lines = next;
        if same && whole > size.size() {
            break;
        }
    }
    let [xs, ys, zs] = &lines;
    let mut nodes = Vec::with_capacity(xs.len() * ys.len() * zs.len());
    for z in zs {
        for y in ys {
            nodes.extend(xs.iter().map(|x| V3::new(*x, *y, *z)));
        }
    }
    let (row, sheet) = (xs.len(), xs.len() * ys.len());
    let mut tets = Vec::new();
    for iz in 0..zs.len() - 1 {
        for iy in 0..ys.len() - 1 {
            for ix in 0..xs.len() - 1 {
                let base = ix + iy * row + iz * sheet;
                let corner = |bits: usize| {
                    base + (bits & 1) + ((bits >> 1) & 1) * row + ((bits >> 2) & 1) * sheet
                };
                tets.extend(PATHS.iter().map(|path| path.map(corner)));
            }
        }
    }
    Lattice { nodes, tets }
}
