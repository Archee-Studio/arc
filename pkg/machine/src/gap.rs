use arc_kernel::mesh::{Skin, Surface};
use arc_kernel::solid::V3;

const FLAT: f64 = 1e-7;

fn chord(line: &[V3]) -> Option<(usize, f64)> {
    let (first, last) = (*line.first()?, *line.last()?);
    let way = (last - first).unit();
    let inner = line.iter().enumerate().skip(1).take(line.len().saturating_sub(2));
    inner
        .map(|(index, p)| (index, (*p - first).cross(way).size()))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

pub(crate) fn thin(line: &[V3], near: f64) -> Vec<usize> {
    let mut keep = vec![0, line.len().saturating_sub(1)];
    let mut open = vec![(0, line.len().saturating_sub(1))];
    while let Some((from, to)) = open.pop() {
        let Some((index, off)) = line.get(from..=to).and_then(chord) else {
            continue;
        };
        if off > near {
            let middle = from + index;
            keep.push(middle);
            open.extend([(from, middle), (middle, to)]);
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

fn volume(rings: &[Vec<V3>], faces: &[[(usize, usize); 3]]) -> f64 {
    let at = |(ring, index): (usize, usize)| {
        let found = rings.get(ring).and_then(|ring: &Vec<V3>| ring.get(index));
        found.copied().unwrap_or_default()
    };
    let base = at((0, 0));
    let own = |face: &[(usize, usize); 3]| {
        let [a, b, c] = face.map(|corner| at(corner) - base);
        a.dot(b.cross(c))
    };
    faces.iter().map(own).sum()
}

fn caps(count: usize, ring: usize, out: &mut Vec<[(usize, usize); 3]>, back: bool) {
    let (mut low, mut high) = (0, count.saturating_sub(1));
    while low + 1 < high {
        let inner = high - 1;
        let mut push = |a: usize, b: usize, c: usize| {
            let face = if back { [a, c, b] } else { [a, b, c] };
            out.push(face.map(|index| (ring, index)));
        };
        push(low, low + 1, high);
        if low + 1 < inner {
            push(low + 1, inner, high);
        }
        low += 1;
        high = inner;
    }
}

pub(crate) fn loft(rings: &[Vec<V3>], out: &mut Skin) {
    let count = rings.first().map_or(0, Vec::len);
    let last = rings.len().saturating_sub(1);
    if count < 3 || last == 0 || rings.iter().any(|ring| ring.len() != count) {
        return;
    }
    let mut faces = Vec::new();
    for ring in 0..last {
        for index in 0..count {
            let next = (index + 1) % count;
            let (a, b) = ((ring, index), (ring, next));
            let (c, d) = ((ring + 1, next), (ring + 1, index));
            faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    caps(count, 0, &mut faces, true);
    caps(count, last, &mut faces, false);
    if volume(rings, &faces) < 0.0 {
        for [_, b, c] in &mut faces {
            std::mem::swap(b, c);
        }
    }
    let first = out.points.len();
    out.points.extend(rings.iter().flatten());
    let mut held: Option<(V3, V3)> = None;
    for face in faces {
        let own = face.map(|(ring, index)| first + ring * count + index);
        let [a, b, c] = own.map(|index| out.points.get(index).copied().unwrap_or_default());
        let normal = (b - a).cross(c - a).unit();
        let shared = held.is_some_and(|(at, way)| {
            [a, b, c].iter().all(|p| (*p - at).dot(way).abs() < FLAT) && way.dot(normal) > 0.0
        });
        if !shared {
            out.surfaces.push(Surface::Plane { at: a, normal });
            held = Some((a, normal));
        }
        out.faces.push(own);
        out.on.push(out.surfaces.len().saturating_sub(1));
    }
}
