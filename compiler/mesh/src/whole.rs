use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use arc_solid::{Body, Box3, Leaf, Pose, Shape, V3};
use boolmesh::prelude::{Manifold, OpType, compute_boolean};

use crate::loft::{Loft, grown, lofted};
use crate::skin::{Detail, Skin, skin};
use crate::surface::Surface;

#[derive(Default)]
struct FastHash(u64);

impl Hasher for FastHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(u64::try_from(value).unwrap_or(u64::MAX));
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;

#[derive(Debug, thiserror::Error)]
#[error("{path} could not be closed into one solid: {why}")]
pub struct Broken {
    pub path: String,
    pub why: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weight {
    pub volume: f64,
    pub area: f64,
    pub middle: V3,
}

fn number(index: usize) -> f64 {
    u32::try_from(index).map_or(0.0, f64::from)
}

fn closed(skin: &Skin) -> Result<Manifold<f64>, String> {
    let points: Vec<f64> = skin.points.iter().flat_map(|p| [p.x, p.y, p.z]).collect();
    let faces: Vec<usize> = skin.faces.iter().flatten().copied().collect();
    let on: Vec<f64> = skin.on.iter().flat_map(|on| [number(*on); 3]).collect();
    Manifold::new_with_values(&points, &faces, &on)
}

type Cell = [u64; 3];

struct Shelf {
    surfaces: Vec<Surface>,
    reach: f64,
    known: FastMap<Cell, V3>,
}

const SAME: f64 = 1e-7;

fn reach(body: &Body) -> f64 {
    let turned = body.leaves.iter().filter_map(|leaf| match &leaf.shape {
        Shape::Turn { outline, .. } => Some(outline.bounds().1.1),
        Shape::Extrude { .. } => None,
    });
    turned.fold(0.0, f64::max)
}

impl Shelf {
    fn weld(&mut self, p: V3) -> V3 {
        let exact = cell(p);
        if let Some(found) = self.known.get(&exact) {
            return *found;
        }
        let near = |way: V3| cell(p + way * SAME);
        for x in [0.0, -1.0, 1.0] {
            for y in [0.0, -1.0, 1.0] {
                for z in [0.0, -1.0, 1.0] {
                    if x == 0.0 && y == 0.0 && z == 0.0 {
                        continue;
                    }
                    if let Some(found) = self.known.get(&near(V3::new(x, y, z))) {
                        return *found;
                    }
                }
            }
        }
        self.known.insert(exact, p);
        p
    }

    fn close(&mut self, leaf: &Leaf, detail: Detail) -> Result<Manifold<f64>, String> {
        let mut made = self.shell(leaf, detail)?;
        for trim in leaf.shells() {
            let trim = self.shell(&trim, detail)?;
            made = compute_boolean(&made, &trim, OpType::Subtract)?;
        }
        Ok(made)
    }

    fn shell(&mut self, leaf: &Leaf, detail: Detail) -> Result<Manifold<f64>, String> {
        let mut found = skin(leaf, self.reach, detail);
        let existing = self.surfaces.len();
        let map: Vec<usize> = found
            .surfaces
            .iter()
            .map(|surface| {
                let known = self.surfaces.iter().position(|known| known.same(surface));
                known.unwrap_or_else(|| {
                    self.surfaces.push(*surface);
                    self.surfaces.len() - 1
                })
            })
            .collect();
        for on in &mut found.on {
            *on = map.get(*on).copied().unwrap_or(0);
        }
        snap_points_to_planes(&mut found, &self.surfaces, existing);
        for p in &mut found.points {
            *p = self.weld(*p);
        }
        closed(&found)
    }

    fn gaps(
        &mut self,
        body: &Body,
        (leaf, loft): (&Leaf, &Loft),
        detail: Detail,
    ) -> Result<Option<Manifold<f64>>, String> {
        let Some(room) = grown(body, leaf) else {
            return Err("only a round solid can have a section of its own".to_owned());
        };
        let room = self.close(&room, detail)?;
        let mut section = lofted(loft, leaf, detail);
        for on in &mut section.on {
            *on += self.surfaces.len();
        }
        self.surfaces.append(&mut section.surfaces);
        match compute_boolean(&room, &closed(&section)?, OpType::Subtract) {
            Ok(found) => Ok(Some(found)),
            Err(why) if why.starts_with("empty") => Ok(None),
            Err(why) => Err(why),
        }
    }
}

pub fn whole(body: &Body, detail: Detail) -> Result<Skin, Broken> {
    shaped(body, &[], detail)
}

pub fn shared(
    (a, first): (&Body, &[Option<Loft>]),
    (b, second): (&Body, &[Option<Loft>]),
    detail: Detail,
) -> Result<Weight, Broken> {
    let origin = body_origin(a);
    let (one, two) = (
        built(a, first, detail, origin)?.0,
        built(b, second, detail, origin)?.0,
    );
    let both = match compute_boolean(&one, &two, OpType::Intersect) {
        Ok(both) => both,
        Err(why) if why.starts_with("empty") => return Ok(Weight::default()),
        Err(why) => {
            return Err(Broken {
                path: format!("{} with {}", a.path, b.path),
                why,
            });
        }
    };
    let (points, faces) = flat(&both);
    let found = Skin {
        points,
        faces,
        ..Skin::default()
    };
    Ok(found.weight())
}

fn flat(made: &Manifold<f64>) -> (Vec<V3>, Vec<[usize; 3]>) {
    let faces = made.hs.chunks(3).filter_map(|three| match three {
        [a, b, c] => Some([a.tail, b.tail, c.tail]),
        _ => None,
    });
    let points = made.ps.iter().map(|p| V3::new(p.x, p.y, p.z));
    (points.collect(), faces.collect())
}

fn snap_points_to_planes(skin: &mut Skin, surfaces: &[Surface], existing: usize) {
    let mut touched: Vec<Vec<usize>> = vec![Vec::new(); skin.points.len()];
    for (face, &on) in skin.faces.iter().zip(&skin.on) {
        if on >= existing {
            continue;
        }
        if !matches!(surfaces.get(on), Some(Surface::Plane { .. })) {
            continue;
        }
        for &corner in face {
            if let Some(list) = touched.get_mut(corner)
                && !list.contains(&on)
            {
                list.push(on);
            }
        }
    }
    for (point, planes) in skin.points.iter_mut().zip(touched) {
        for on in planes {
            if let Some(Surface::Plane { at, normal }) = surfaces.get(on) {
                let unit = normal.unit();
                let gap = (*point - *at).dot(unit);
                if gap.abs() > 0.0 && gap.abs() < SAME {
                    *point = *point - unit * gap;
                }
            }
        }
    }
}

fn body_origin(body: &Body) -> V3 {
    body.bounds().map_or_else(V3::default, |bounds| bounds.low)
}

fn shifted_body(body: &Body, offset: V3) -> Body {
    let shift = Pose::shift(offset);
    Body {
        path: body.path.clone(),
        leaves: body
            .leaves
            .iter()
            .map(|leaf| {
                let pose = shift.then(&leaf.pose);
                Leaf::new(leaf.path.clone(), leaf.shape.clone(), pose).like(leaf)
            })
            .collect(),
    }
}

fn min_corner(points: &[V3]) -> V3 {
    points
        .iter()
        .copied()
        .reduce(|acc, p| V3::new(acc.x.min(p.x), acc.y.min(p.y), acc.z.min(p.z)))
        .unwrap_or_default()
}

fn built(
    body: &Body,
    lofts: &[Option<Loft>],
    detail: Detail,
    origin: V3,
) -> Result<(Manifold<f64>, Vec<Surface>), Broken> {
    let local = shifted_body(body, V3::default() - origin);
    let broken = |why: String| Broken {
        path: local.path.clone(),
        why,
    };
    let mut shelf = Shelf {
        surfaces: Vec::new(),
        reach: reach(&local),
        known: FastMap::default(),
    };
    let mut made: Option<Manifold<f64>> = None;
    let mut solid_bounds: Option<Box3> = None;
    for leaf in local.leaves.iter().filter(|leaf| !leaf.cut) {
        solid_bounds = Some(match solid_bounds {
            None => leaf.bounds,
            Some(bounds) => bounds.joined(&leaf.bounds),
        });
        let next = shelf.close(leaf, detail).map_err(broken)?;
        made = Some(match made {
            None => next,
            Some(held) => compute_boolean(&held, &next, OpType::Add).map_err(broken)?,
        });
    }
    let mut made = made.ok_or_else(|| broken("it has no shape".to_owned()))?;
    let shaped = local.leaves.iter().zip(lofts);
    for one in shaped.filter_map(|(leaf, loft)| Some((leaf, loft.as_ref()?))) {
        if let Some(gaps) = shelf.gaps(&local, one, detail).map_err(broken)? {
            made = compute_boolean(&made, &gaps, OpType::Subtract).map_err(broken)?;
        }
    }
    let cuts: Vec<&Leaf> = local
        .leaves
        .iter()
        .filter(|leaf| {
            leaf.cut && solid_bounds.is_none_or(|bounds| leaf.bounds.meets(&bounds, 1e-3))
        })
        .collect();
    for batch in disjoint_batches(&cuts) {
        made = subtract_batch(&mut shelf, made, &batch, detail).map_err(broken)?;
    }
    Ok((made, shelf.surfaces))
}

fn disjoint_batches<'a>(cuts: &[&'a Leaf]) -> Vec<Vec<&'a Leaf>> {
    if cuts.len() <= 1 {
        return if cuts.is_empty() {
            Vec::new()
        } else {
            vec![cuts.to_vec()]
        };
    }
    let mut sorted: Vec<&'a Leaf> = cuts.to_vec();
    sorted.sort_unstable_by(|a, b| a.bounds.low.x.total_cmp(&b.bounds.low.x));
    let mut batches: Vec<(f64, Vec<&'a Leaf>)> = Vec::new();
    for leaf in sorted {
        let placed = batches.iter_mut().find(|(max_hi_x, batch)| {
            *max_hi_x + 1e-3 < leaf.bounds.low.x
                || batch
                    .iter()
                    .all(|other| !other.bounds.meets(&leaf.bounds, 1e-3))
        });
        if let Some((max_hi_x, batch)) = placed {
            if leaf.bounds.high.x > *max_hi_x {
                *max_hi_x = leaf.bounds.high.x;
            }
            batch.push(leaf);
        } else {
            batches.push((leaf.bounds.high.x, vec![leaf]));
        }
    }
    batches.into_iter().map(|(_, batch)| batch).collect()
}

fn combine_disjoint(parts: &[Manifold<f64>]) -> Result<Manifold<f64>, String> {
    let total_ps: usize = parts.iter().map(|m| m.ps.len()).sum();
    let total_hs: usize = parts.iter().map(|m| m.hs.len()).sum();
    let mut points = Vec::with_capacity(total_ps * 3);
    let mut faces = Vec::with_capacity(total_hs);
    let mut on = Vec::with_capacity(total_hs);
    let mut offset = 0_usize;
    for part in parts {
        for p in &part.ps {
            points.extend([p.x, p.y, p.z]);
        }
        for three in part.hs.chunks(3) {
            if let [a, b, c] = three {
                faces.extend([a.tail + offset, b.tail + offset, c.tail + offset]);
            }
        }
        on.extend_from_slice(&part.vals);
        offset += part.ps.len();
    }
    Manifold::new_with_values(&points, &faces, &on)
}

fn subtract_batch(
    shelf: &mut Shelf,
    mut made: Manifold<f64>,
    batch: &[&Leaf],
    detail: Detail,
) -> Result<Manifold<f64>, String> {
    if batch.len() == 1 {
        let Some(&leaf) = batch.first() else {
            return Ok(made);
        };
        let next = shelf.close(leaf, detail)?;
        return compute_boolean(&made, &next, OpType::Subtract);
    }
    let mut built_cuts = Vec::with_capacity(batch.len());
    for &leaf in batch {
        built_cuts.push(shelf.close(leaf, detail)?);
    }
    if let Ok(combined) = combine_disjoint(&built_cuts)
        && let Ok(done) = compute_boolean(&made, &combined, OpType::Subtract)
    {
        return Ok(done);
    }
    for next in &built_cuts {
        made = compute_boolean(&made, next, OpType::Subtract)?;
    }
    Ok(made)
}

pub fn shaped(body: &Body, lofts: &[Option<Loft>], detail: Detail) -> Result<Skin, Broken> {
    let origin = body_origin(body);
    let (made, surfaces) = built(body, lofts, detail, origin)?;
    let known: FastMap<u64, usize> = (0..surfaces.len())
        .map(|index| (number(index).to_bits(), index))
        .collect();
    let (points, faces) = flat(&made);
    let mut out = Skin {
        points,
        faces,
        on: made
            .vals
            .chunks(3)
            .map(|three| {
                let key = three.first().map_or(0, |value| value.round().to_bits());
                known.get(&key).copied().unwrap_or(0)
            })
            .collect(),
        surfaces,
    };
    out.fold();
    out.sweep();
    for p in &mut out.points {
        *p = *p + origin;
    }
    for surface in &mut out.surfaces {
        surface.shift(origin);
    }
    Ok(out)
}

const CRUMB: f64 = 1e-3;

fn root(links: &mut [usize], mut at: usize) -> usize {
    while let Some(up) = links.get(at).copied().filter(|up| *up != at) {
        let over = links.get(up).copied().unwrap_or(up);
        if let Some(slot) = links.get_mut(at) {
            *slot = over;
        }
        at = over;
    }
    at
}

fn cell(p: V3) -> Cell {
    [p.x, p.y, p.z].map(|value| ((value / SAME).round() + 0.0).to_bits())
}

impl Skin {
    fn fold(&mut self) {
        let origin = min_corner(&self.points);
        let at = |index: usize| self.points.get(index).copied().unwrap_or_default();
        let key_at = |index: usize| cell(at(index) - origin);
        let normal = |[a, b, c]: [usize; 3]| (at(b) - at(a)).cross(at(c) - at(a));
        let mut open: FastMap<[Cell; 3], usize> = FastMap::default();
        let mut keep = vec![true; self.faces.len()];
        let mut links: Vec<usize> = (0..self.points.len()).collect();
        for (index, face) in self.faces.iter().enumerate() {
            let mut key = face.map(key_at);
            key.sort_unstable();
            let twin = open.get(&key).and_then(|other| self.faces.get(*other));
            let Some(twin) = twin.filter(|twin| normal(**twin).dot(normal(*face)) < 0.0) else {
                open.insert(key, index);
                continue;
            };
            for (own, other) in face.iter().flat_map(|a| twin.iter().map(move |b| (*a, *b))) {
                if key_at(own) == key_at(other) {
                    let (from, to) = (root(&mut links, own), root(&mut links, other));
                    if let Some(slot) = links.get_mut(from) {
                        *slot = to;
                    }
                }
            }
            for gone in [Some(index), open.remove(&key)].into_iter().flatten() {
                if let Some(slot) = keep.get_mut(gone) {
                    *slot = false;
                }
            }
        }
        self.keep(&keep);
        for corner in self.faces.iter_mut().flatten() {
            *corner = root(&mut links, *corner);
        }
    }

    fn keep(&mut self, keep: &[bool]) {
        let mut write = 0usize;
        let len = self.faces.len();
        for read in 0..len {
            if keep.get(read).copied().unwrap_or(true) {
                if write != read {
                    if let Some(face) = self.faces.get(read).copied()
                        && let Some(slot) = self.faces.get_mut(write)
                    {
                        *slot = face;
                    }
                    if let Some(on) = self.on.get(read).copied()
                        && let Some(slot) = self.on.get_mut(write)
                    {
                        *slot = on;
                    }
                }
                write += 1;
            }
        }
        self.faces.truncate(write);
        if self.on.len() > write {
            self.on.truncate(write);
        }
    }

    fn sweep(&mut self) {
        let npts = self.points.len();
        let mut links: Vec<usize> = (0..npts).collect();
        for [a, b, c] in &self.faces {
            for (from, to) in [(a, b), (b, c)] {
                let (from, to) = (root(&mut links, *from), root(&mut links, *to));
                if let Some(slot) = links.get_mut(from) {
                    *slot = to;
                }
            }
        }
        let at = |index: usize| self.points.get(index).copied().unwrap_or_default();
        let mut sizes = vec![0.0_f64; npts];
        for [a, b, c] in &self.faces {
            let shell = root(&mut links, *a);
            let base = at(shell);
            let (a, b, c) = (at(*a) - base, at(*b) - base, at(*c) - base);
            if let Some(slot) = sizes.get_mut(shell) {
                *slot += a.dot(b.cross(c));
            }
        }
        let limit = CRUMB * 6.0;
        let mut write = 0usize;
        let len = self.faces.len();
        for read in 0..len {
            let a = self.faces.get(read).map_or(0, |f| f[0]);
            let shell = root(&mut links, a);
            let keep = sizes.get(shell).is_none_or(|size| size.abs() > limit);
            if keep {
                if write != read {
                    if let Some(face) = self.faces.get(read).copied()
                        && let Some(slot) = self.faces.get_mut(write)
                    {
                        *slot = face;
                    }
                    if let Some(on) = self.on.get(read).copied()
                        && let Some(slot) = self.on.get_mut(write)
                    {
                        *slot = on;
                    }
                }
                write += 1;
            }
        }
        self.faces.truncate(write);
        if self.on.len() > write {
            self.on.truncate(write);
        }
    }

    #[must_use]
    pub fn weight(&self) -> Weight {
        let Some(&[first, _, _]) = self.faces.first() else {
            return Weight::default();
        };
        let at = |index: usize| self.points.get(index).copied().unwrap_or_default();
        let base = at(first);
        let mut vol6 = 0.0;
        let mut area2 = 0.0;
        let mut moment = V3::default();
        for [a, b, c] in &self.faces {
            let (a, b, c) = (at(*a) - base, at(*b) - base, at(*c) - base);
            let det = a.dot(b.cross(c));
            vol6 += det;
            area2 += (b - a).cross(c - a).size();
            moment = moment + (a + b + c) * det;
        }
        let volume = vol6 * (1.0 / 6.0);
        let area = area2 * 0.5;
        let middle = if volume.abs() > 0.0 && volume.is_finite() {
            base + moment * (1.0 / (4.0 * vol6))
        } else {
            V3::default()
        };
        Weight {
            volume,
            area,
            middle,
        }
    }
}

pub fn weigh(body: &Body) -> Result<Weight, Broken> {
    let reach = body.bounds().map_or(1.0, |bounds| bounds.size().size());
    let detail = Detail {
        sag: (reach * 1e-4).clamp(1e-4, 0.05),
        fair: true,
    };
    if let [leaf] = body.leaves.as_slice()
        && !leaf.cut
        && leaf.trims.is_empty()
    {
        return Ok(skin(leaf, self::reach(body), detail).weight());
    }
    Ok(whole(body, detail)?.weight())
}
