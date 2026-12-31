mod cover;
mod paint;

use std::collections::HashMap;
use std::sync::Arc;

use arc_kernel::mesh::{Skin, Surface, skin_of};
use arc_kernel::solid::{Body, V3};
use arc_machine::Machine;
use rayon::prelude::{IndexedParallelIterator as _, IntoParallelIterator as _, ParallelIterator as _};

pub use self::cover::Thing;
use self::paint::{encode, paint};
use crate::codec::print::f64_to_f32;
use crate::error::PaperError;
use crate::project::plain::ViewDir;

const SUPER: usize = 2;
const MARGIN: f64 = 24.0;
const NEAR: f64 = 1e-3;

type Mask = Vec<bool>;
type Cache = HashMap<(usize, Mask), Arc<Skin>>;

#[derive(Clone, Copy)]
struct Camera {
    right: V3,
    up: V3,
    towards: V3,
    left: f64,
    top: f64,
    scale: f64,
    size: [usize; 2],
}

struct Layer {
    depth: Vec<f32>,
    key: Vec<u64>,
    shade: Vec<f32>,
    fresh: Vec<bool>,
    size: [usize; 2],
}

fn under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

fn mask(body: &Body, names: &[String]) -> Mask {
    let mask: Mask = body
        .leaves
        .iter()
        .map(|leaf| names.iter().any(|name| under(&leaf.path, name)))
        .collect();
    let metal = body.leaves.iter().zip(&mask).any(|(leaf, on)| *on && !leaf.cut);
    if metal { mask } else { Mask::new() }
}

type MadeSkin = Result<((usize, Mask), Arc<Skin>), PaperError>;

fn skins(bodies: &[Body], wanted: Vec<(usize, Mask)>) -> Result<Cache, PaperError> {
    let made: Vec<MadeSkin> = wanted
        .into_par_iter()
        .map(|(index, mask)| {
            let body = bodies
                .get(index)
                .ok_or_else(|| PaperError::Write("a body is missing".to_owned()))?;
            let kept = body
                .leaves
                .iter()
                .zip(&mask)
                .filter(|(_, on)| **on)
                .map(|(leaf, _)| leaf.clone())
                .collect();
            let part = Body {
                path: body.path.clone(),
                leaves: kept,
            };
            let skin = skin_of(&part).map_err(|err| PaperError::Write(format!("{}: {err:?}", body.path)))?;
            Ok(((index, mask), Arc::new(skin)))
        })
        .collect();
    made.into_iter().collect()
}

fn same_surface(a: &Surface, b: &Surface) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < NEAR;
    let apart = |p: V3, q: V3, axis: V3| (p - q).cross(axis.unit()).size() < NEAR;
    let along = |p: V3, q: V3| near(p.x, q.x) && near(p.y, q.y) && near(p.z, q.z);
    match (a, b) {
        (Surface::Plane { at: p, normal: n }, Surface::Plane { at: q, normal: m }) => {
            let (n, m) = (n.unit(), m.unit());
            (along(n, m) || along(n, V3::new(-m.x, -m.y, -m.z))) && near((*p - *q).dot(n), 0.0)
        }
        (
            Surface::Cylinder { at: p, axis: x, radius: r },
            Surface::Cylinder { at: q, axis: y, radius: s },
        ) => near(*r, *s) && x.unit().cross(y.unit()).size() < NEAR && apart(*p, *q, *x),
        (
            Surface::Cone { at: p, axis: x, radius: r, slope: k },
            Surface::Cone { at: q, axis: y, radius: s, slope: l },
        ) => near(*k, *l) && near(*r, *s) && along(*p, *q) && along(x.unit(), y.unit()),
        (Surface::Sphere { at: p, radius: r }, Surface::Sphere { at: q, radius: s }) => {
            near(*r, *s) && along(*p, *q)
        }
        (
            Surface::Torus { at: p, axis: x, major: m, minor: n },
            Surface::Torus { at: q, axis: y, major: o, minor: r },
        ) => near(*m, *o) && near(*n, *r) && along(*p, *q) && along(x.unit(), y.unit()),
        _ => false,
    }
}

fn fresh_of(skin: &Skin, before: Option<&Skin>) -> Vec<bool> {
    skin.surfaces
        .iter()
        .map(|surface| {
            before.is_none_or(|old| !old.surfaces.iter().any(|known| same_surface(surface, known)))
        })
        .collect()
}

fn camera(finals: &[Arc<Skin>], width: u32) -> Camera {
    let (right, up, towards) = ViewDir::Iso.basis();
    let axes = |v: arc_kernel::geom::Vec3| V3::new(v.x, v.y, v.z);
    let (right, up, towards) = (axes(right), axes(up), axes(towards));
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for skin in finals {
        for point in &skin.points {
            let at = [point.dot(right), point.dot(up)];
            for axis in 0..2 {
                if let (Some(lo), Some(hi), Some(value)) =
                    (low.get_mut(axis), high.get_mut(axis), at.get(axis))
                {
                    *lo = lo.min(*value);
                    *hi = hi.max(*value);
                }
            }
        }
    }
    if !low[0].is_finite() {
        low = [0.0; 2];
        high = [1.0; 2];
    }
    let wide = (high[0] - low[0]).max(1e-6);
    let tall = (high[1] - low[1]).max(1e-6);
    let room = f64::from(width) - 2.0 * MARGIN;
    let scale = (room / wide).min(room / tall);
    let size = [
        to_len(wide * scale + 2.0 * MARGIN),
        to_len(tall * scale + 2.0 * MARGIN),
    ];
    Camera {
        right,
        up,
        towards,
        left: low[0] - MARGIN / scale,
        top: high[1] + MARGIN / scale,
        scale,
        size,
    }
}

fn to_len(value: f64) -> usize {
    format!("{:.0}", value.ceil().max(1.0)).parse().unwrap_or(1)
}

impl Layer {
    fn new(size: [usize; 2]) -> Self {
        let count = size[0] * size[1];
        Self {
            depth: vec![f32::NEG_INFINITY; count],
            key: vec![u64::MAX; count],
            shade: vec![0.0; count],
            fresh: vec![false; count],
            size,
        }
    }

    fn at(&self, x: isize, y: isize) -> Option<usize> {
        let (w, h) = (isize::try_from(self.size[0]).ok()?, isize::try_from(self.size[1]).ok()?);
        (x >= 0 && y >= 0 && x < w && y < h).then(|| usize::try_from(y * w + x).unwrap_or(0))
    }
}

struct Draw<'a> {
    skin: &'a Skin,
    fresh: &'a [bool],
    body: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Take {
    All,
    Fresh,
}

fn raster(layer: &mut Layer, cam: &Camera, draws: &[Draw<'_>], take: Take) {
    let grow = f64::from(u32::try_from(SUPER).unwrap_or(2));
    let light = V3::new(-0.35, -0.55, 0.76).unit();
    for draw in draws {
        let screen: Vec<[f64; 3]> = draw
            .skin
            .points
            .iter()
            .map(|p| {
                [
                    (p.dot(cam.right) - cam.left) * cam.scale * grow,
                    (cam.top - p.dot(cam.up)) * cam.scale * grow,
                    p.dot(cam.towards),
                ]
            })
            .collect();
        for (face, on) in draw.skin.faces.iter().zip(&draw.skin.on) {
            let is_fresh = draw.fresh.get(*on).copied().unwrap_or(true);
            if take == Take::Fresh && !is_fresh {
                continue;
            }
            let (Some(a), Some(b), Some(c)) = (
                screen.get(face[0]),
                screen.get(face[1]),
                screen.get(face[2]),
            ) else {
                continue;
            };
            let (Some(pa), Some(pb), Some(pc)) = (
                draw.skin.points.get(face[0]),
                draw.skin.points.get(face[1]),
                draw.skin.points.get(face[2]),
            ) else {
                continue;
            };
            let normal = (*pb - *pa).cross(*pc - *pa).unit();
            let lit = normal.dot(light).abs();
            let shade = 0.82 + 0.18 * lit;
            let key = (draw.body << 32) | u64::try_from(*on).unwrap_or(0);
            fill(layer, [a, b, c], key, shade, is_fresh);
        }
    }
}

fn fill(layer: &mut Layer, tri: [&[f64; 3]; 3], key: u64, shade: f64, is_fresh: bool) {
    let [a, b, c] = tri;
    let denom = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if denom.abs() < 1e-12 {
        return;
    }
    let xs = [a[0], b[0], c[0]];
    let ys = [a[1], b[1], c[1]];
    let low_x = xs.iter().copied().fold(f64::INFINITY, f64::min).floor().max(0.0);
    let high_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max).ceil();
    let low_y = ys.iter().copied().fold(f64::INFINITY, f64::min).floor().max(0.0);
    let high_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max).ceil();
    let [w, h] = layer.size;
    let (x0, y0) = (to_len(low_x + 1.0) - 1, to_len(low_y + 1.0) - 1);
    let x1 = to_len(high_x.max(0.0) + 1.0).min(w);
    let y1 = to_len(high_y.max(0.0) + 1.0).min(h);
    for y in y0..y1 {
        for x in x0..x1 {
            let px = f64::from(u32::try_from(x).unwrap_or(0)) + 0.5;
            let py = f64::from(u32::try_from(y).unwrap_or(0)) + 0.5;
            let w0 = ((b[1] - c[1]) * (px - c[0]) + (c[0] - b[0]) * (py - c[1])) / denom;
            let w1 = ((c[1] - a[1]) * (px - c[0]) + (a[0] - c[0]) * (py - c[1])) / denom;
            let w2 = 1.0 - w0 - w1;
            let eps = -1e-9;
            if w0 < eps || w1 < eps || w2 < eps {
                continue;
            }
            let depth = w0 * a[2] + w1 * b[2] + w2 * c[2];
            let at = y * w + x;
            let depth = f64_to_f32(depth);
            if let Some(known) = layer.depth.get_mut(at)
                && depth > *known
            {
                *known = depth;
                if let Some(slot) = layer.key.get_mut(at) {
                    *slot = key;
                }
                if let Some(slot) = layer.shade.get_mut(at) {
                    *slot = f64_to_f32(shade);
                }
                if let Some(slot) = layer.fresh.get_mut(at) {
                    *slot = is_fresh;
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub light: Vec<String>,
    pub strong: Vec<String>,
    pub old: Vec<String>,
}

#[derive(Debug)]
pub struct Reel<'a> {
    bodies: &'a [Body],
    skins: Cache,
}

impl<'a> Reel<'a> {
    pub fn new(bodies: &'a [Body]) -> Result<Self, PaperError> {
        let whole = bodies.iter().map(|body| vec![true; body.leaves.len()]);
        let skins = skins(bodies, whole.enumerate().collect())?;
        Ok(Self { bodies, skins })
    }

    pub fn from_machine(machine: &'a Machine) -> Result<Self, PaperError> {
        let mut carved: HashMap<String, Skin> = machine
            .skins()
            .map_err(|err| PaperError::Write(err.to_string()))?
            .into_iter()
            .collect();
        let mut cache = Cache::new();
        let mut missing = Vec::new();
        for (index, body) in machine.bodies.iter().enumerate() {
            let full = vec![true; body.leaves.len()];
            match carved.remove(&body.path) {
                Some(skin) => {
                    cache.insert((index, full), Arc::new(skin));
                }
                None => missing.push((index, full)),
            }
        }
        cache.extend(skins(&machine.bodies, missing)?);
        Ok(Self {
            bodies: &machine.bodies,
            skins: cache,
        })
    }

    fn whole(&self) -> impl Iterator<Item = (usize, &Arc<Skin>)> {
        self.bodies.iter().enumerate().filter_map(|(index, body)| {
            Some((index, self.skins.get(&(index, vec![true; body.leaves.len()]))?))
        })
    }

    fn of<'s>(&'s self, names: &'s [String]) -> impl Iterator<Item = (usize, &'s Arc<Skin>)> {
        self.whole().filter(|(index, _)| {
            self.bodies.get(*index).is_some_and(|body| names.iter().any(|name| under(&body.path, name)))
        })
    }

    pub fn pictures(&mut self, frames: &[Frame], old: Option<&Reel<'_>>, width: u32) -> Result<Vec<Vec<u8>>, PaperError> {
        let mut masks = Vec::with_capacity(frames.len());
        let mut wanted: Vec<(usize, Mask)> = Vec::new();
        for frame in frames {
            let every: Vec<String> = frame.light.iter().chain(&frame.strong).cloned().collect();
            let row: Vec<(Mask, Mask)> = self
                .bodies
                .iter()
                .map(|body| (mask(body, &every), mask(body, &frame.light)))
                .collect();
            for (index, (now, before)) in row.iter().enumerate() {
                for one in [now, before].into_iter().filter(|one| !one.is_empty()) {
                    let key = (index, one.clone());
                    if !self.skins.contains_key(&key) && !wanted.contains(&key) {
                        wanted.push(key);
                    }
                }
            }
            masks.push(row);
        }
        self.skins.extend(skins(self.bodies, wanted)?);
        let mut shown: Vec<Arc<Skin>> = self.whole().map(|(_, skin)| Arc::clone(skin)).collect();
        shown.extend(old.iter().flat_map(|old| old.whole()).map(|(_, skin)| Arc::clone(skin)));
        let cam = camera(&shown, width);
        let made: Vec<Result<Vec<u8>, PaperError>> = frames
            .into_par_iter()
            .zip(masks)
            .map(|(frame, masks)| self.picture(frame, &masks, old, &cam))
            .collect();
        made.into_iter().collect()
    }

    fn picture(&self, frame: &Frame, masks: &[(Mask, Mask)], old: Option<&Reel<'_>>, cam: &Camera) -> Result<Vec<u8>, PaperError> {
        let big = [cam.size[0] * SUPER, cam.size[1] * SUPER];
        let skin_at = |body: usize, mask: &Mask| self.skins.get(&(body, mask.clone()));
        let now: Vec<(usize, &Arc<Skin>, Vec<bool>)> = masks
            .iter()
            .enumerate()
            .filter_map(|(body, (now, before))| {
                let skin = skin_at(body, now)?;
                let before = skin_at(body, before);
                let fresh = match before {
                    Some(old) if Arc::ptr_eq(skin, old) => vec![false; skin.surfaces.len()],
                    _ => fresh_of(skin, before.map(Arc::as_ref)),
                };
                Some((body, skin, fresh))
            })
            .collect();
        let draws: Vec<Draw<'_>> = now
            .iter()
            .map(|(body, skin, fresh)| Draw { skin, fresh, body: u64::try_from(*body).unwrap_or(0) })
            .collect();
        let mut layer = Layer::new(big);
        raster(&mut layer, cam, &draws, Take::All);
        let mut ghost = Layer::new(big);
        raster(&mut ghost, cam, &draws, Take::Fresh);
        let gone = old.filter(|_| !frame.old.is_empty()).map(|old| {
            let draws: Vec<Draw<'_>> = old
                .of(&frame.old)
                .map(|(body, skin)| Draw { skin, fresh: &[], body: u64::try_from(body).unwrap_or(0) })
                .collect();
            let mut gone = Layer::new(big);
            raster(&mut gone, cam, &draws, Take::All);
            gone
        });
        encode(&paint(&layer, &ghost, gone.as_ref(), cam), cam.size)
    }
}
