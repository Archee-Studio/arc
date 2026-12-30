use std::collections::HashMap;
use std::sync::Arc;

use arc_kernel::mesh::{Skin, Surface, skin_of};
use arc_kernel::solid::{Body, V3};
use rayon::prelude::{IntoParallelIterator as _, ParallelIterator as _};

use crate::error::PaperError;
use crate::project::plain::ViewDir;

const SUPER: usize = 2;
const MARGIN: f64 = 24.0;
const NEAR: f64 = 1e-3;
const BACK: [u8; 3] = [255, 255, 255];
const OLD_FILL: f64 = 244.0;
const NEW_FILL: [f64; 3] = [214.0, 228.0, 247.0];
const OLD_LINE: [u8; 3] = [150, 150, 150];
const NEW_LINE: [u8; 3] = [16, 16, 16];
const GHOST_LINE: [u8; 3] = [70, 120, 200];

type Mask = Vec<bool>;
type Cache = HashMap<(usize, Mask), Option<Arc<Skin>>>;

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

fn masks(bodies: &[Body], pages: &[Vec<String>]) -> Vec<Vec<Mask>> {
    let mut placed: Vec<&String> = Vec::new();
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        placed.extend(page);
        let row = bodies.iter().map(|body| {
            let mask: Mask = body
                .leaves
                .iter()
                .map(|leaf| placed.iter().any(|name| under(&leaf.path, name)))
                .collect();
            let metal = body.leaves.iter().zip(&mask).any(|(leaf, on)| *on && !leaf.cut);
            if metal { mask } else { Mask::new() }
        });
        out.push(row.collect());
    }
    out
}

fn skins(bodies: &[Body], masks: &[Vec<Mask>]) -> Result<Cache, PaperError> {
    let mut wanted: Vec<(usize, Mask)> = Vec::new();
    for row in masks {
        for (index, mask) in row.iter().enumerate() {
            let key = (index, mask.clone());
            if !mask.is_empty() && !wanted.contains(&key) {
                wanted.push(key);
            }
        }
    }
    let made: Vec<Result<((usize, Mask), Option<Arc<Skin>>), PaperError>> = wanted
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
            Ok(((index, mask), Some(Arc::new(skin))))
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
    Old,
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
            if (take == Take::Fresh && !is_fresh) || (take == Take::Old && is_fresh) {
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
            let depth = depth as f32;
            if let Some(known) = layer.depth.get_mut(at)
                && depth > *known
            {
                *known = depth;
                if let Some(slot) = layer.key.get_mut(at) {
                    *slot = key;
                }
                if let Some(slot) = layer.shade.get_mut(at) {
                    *slot = shade as f32;
                }
                if let Some(slot) = layer.fresh.get_mut(at) {
                    *slot = is_fresh;
                }
            }
        }
    }
}

fn edges(layer: &Layer) -> Vec<bool> {
    let [w, h] = layer.size;
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            let key = layer.key.get(at).copied().unwrap_or(u64::MAX);
            if key == u64::MAX {
                continue;
            }
            let depth = layer.depth.get(at).copied().unwrap_or(f32::NEG_INFINITY);
            let (cx, cy) = (isize::try_from(x).unwrap_or(0), isize::try_from(y).unwrap_or(0));
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                let Some(other) = layer.at(cx + dx, cy + dy) else {
                    return true;
                };
                let theirs = layer.key.get(other).copied().unwrap_or(u64::MAX);
                if theirs == key {
                    return false;
                }
                theirs == u64::MAX
                    || layer.depth.get(other).copied().unwrap_or(f32::NEG_INFINITY) <= depth
            });
            if near && let Some(slot) = out.get_mut(at) {
                *slot = true;
            }
        }
    }
    out
}

fn widen(mask: &[bool], size: [usize; 2]) -> Vec<bool> {
    let [w, h] = size;
    let mut out = mask.to_vec();
    for y in 0..h {
        for x in 0..w {
            if mask.get(y * w + x).copied().unwrap_or(false) {
                for (dx, dy) in [(1, 0), (0, 1), (1, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < w
                        && ny < h
                        && let Some(slot) = out.get_mut(ny * w + nx)
                    {
                        *slot = true;
                    }
                }
            }
        }
    }
    out
}

fn paint(layer: &Layer, ghost: &Layer, cam: &Camera, xray: bool) -> Vec<u8> {
    let [w, h] = layer.size;
    let lines = edges(layer);
    let strong: Vec<bool> = lines
        .iter()
        .zip(&layer.fresh)
        .map(|(line, fresh)| *line && *fresh)
        .collect();
    let strong = widen(&strong, layer.size);
    let ghost_lines = edges(ghost);
    let ghost_strong = if xray { widen(&ghost_lines, ghost.size) } else { Vec::new() };
    let mut grid = vec![[0.0_f64; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            let key = layer.key.get(at).copied().unwrap_or(u64::MAX);
            let shade = f64::from(layer.shade.get(at).copied().unwrap_or(1.0));
            let mut color = if key == u64::MAX {
                BACK.map(f64::from)
            } else if layer.fresh.get(at).copied().unwrap_or(false) {
                NEW_FILL.map(|c| c * (0.9 + 0.1 * shade))
            } else {
                [OLD_FILL * shade; 3]
            };
            let over = ghost.key.get(at).copied().unwrap_or(u64::MAX) != u64::MAX;
            let hidden = over && !layer.fresh.get(at).copied().unwrap_or(false);
            if hidden && !xray && ghost_lines.get(at).copied().unwrap_or(false) && (x + y) / 5 % 2 == 0 {
                color = GHOST_LINE.map(f64::from);
            }
            if lines.get(at).copied().unwrap_or(false) {
                let fresh = layer.fresh.get(at).copied().unwrap_or(false);
                color = if fresh { NEW_LINE } else { OLD_LINE }.map(f64::from);
            }
            if strong.get(at).copied().unwrap_or(false) {
                color = NEW_LINE.map(f64::from);
            }
            if xray && over {
                let lit = f64::from(ghost.shade.get(at).copied().unwrap_or(1.0));
                color = NEW_FILL.map(|c| c * (0.9 + 0.1 * lit));
                if ghost_lines.get(at).copied().unwrap_or(false) {
                    color = NEW_LINE.map(f64::from);
                }
            }
            if xray && ghost_strong.get(at).copied().unwrap_or(false) {
                color = NEW_LINE.map(f64::from);
            }
            if let Some(slot) = grid.get_mut(at) {
                *slot = color;
            }
        }
    }
    ring(&mut grid, ghost);
    let [ow, oh] = cam.size;
    let mut data = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh {
        for x in 0..ow {
            let mut sum = [0.0_f64; 3];
            for dy in 0..SUPER {
                for dx in 0..SUPER {
                    let cell = grid.get((y * SUPER + dy) * w + x * SUPER + dx);
                    if let Some(c) = cell {
                        for (total, part) in sum.iter_mut().zip(c) {
                            *total += part;
                        }
                    }
                }
            }
            let count = f64::from(u32::try_from(SUPER * SUPER).unwrap_or(4));
            data.extend(sum.map(|total| to_byte(total / count)));
        }
    }
    data
}

fn ring(grid: &mut [[f64; 3]], layer: &Layer) {
    let [w, h] = layer.size;
    let mut low = [usize::MAX; 2];
    let mut high = [0_usize; 2];
    for (at, key) in layer.key.iter().enumerate() {
        if *key != u64::MAX {
            let (x, y) = (at % w, at / w);
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
    }
    if low[0] == usize::MAX {
        return;
    }
    let side = (high[0] - low[0]).max(high[1] - low[1]);
    if side * 12 > w.min(h) {
        return;
    }
    let centre = [
        f64::from(u32::try_from((low[0] + high[0]) / 2).unwrap_or(0)),
        f64::from(u32::try_from((low[1] + high[1]) / 2).unwrap_or(0)),
    ];
    let radius = f64::from(u32::try_from(side).unwrap_or(0)) / 2.0 + 14.0 * f64::from(u32::try_from(SUPER).unwrap_or(2));
    let steps = 720_u32;
    for step in 0..steps {
        let angle = f64::from(step) / f64::from(steps) * std::f64::consts::TAU;
        for grow in [0.0, 1.0, 2.0] {
            let at = [
                centre[0] + (radius + grow) * angle.cos(),
                centre[1] + (radius + grow) * angle.sin(),
            ];
            if at[0] < 0.0 || at[1] < 0.0 {
                continue;
            }
            let (x, y) = (to_len(at[0] + 1.0) - 1, to_len(at[1] + 1.0) - 1);
            if x < w && y < h && let Some(slot) = grid.get_mut(y * w + x) {
                *slot = NEW_LINE.map(f64::from);
            }
        }
    }
}

fn to_byte(value: f64) -> u8 {
    u8::try_from(to_len(value.clamp(0.0, 255.0) + 1.0) - 1).unwrap_or(255)
}

fn encode(data: &[u8], size: [usize; 2]) -> Result<Vec<u8>, PaperError> {
    let failed = |err: png::EncodingError| PaperError::Write(format!("the picture cannot be written: {err}"));
    let mut out = Vec::new();
    let wide = u32::try_from(size[0]).unwrap_or(1);
    let tall = u32::try_from(size[1]).unwrap_or(1);
    let mut encoder = png::Encoder::new(&mut out, wide, tall);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

pub fn pictures(
    bodies: &[Body],
    pages: &[Vec<String>],
    width: u32,
) -> Result<Vec<Vec<u8>>, PaperError> {
    let masks = masks(bodies, pages);
    let cache = skins(bodies, &masks)?;
    let skin_at = |page: usize, body: usize| -> Option<Arc<Skin>> {
        let mask = masks.get(page)?.get(body)?;
        cache.get(&(body, mask.clone()))?.clone()
    };
    let finals: Vec<Arc<Skin>> = (0..bodies.len())
        .filter_map(|body| skin_at(pages.len().checked_sub(1)?, body))
        .collect();
    let cam = camera(&finals, width);
    let big = [cam.size[0] * SUPER, cam.size[1] * SUPER];
    let made: Vec<Result<Vec<u8>, PaperError>> = (0..pages.len())
        .into_par_iter()
        .map(|page| {
            let now: Vec<(usize, Arc<Skin>)> = (0..bodies.len())
                .filter_map(|body| Some((body, skin_at(page, body)?)))
                .collect();
            let before: Vec<Option<Arc<Skin>>> = now
                .iter()
                .map(|(body, _)| page.checked_sub(1).and_then(|last| skin_at(last, *body)))
                .collect();
            let flags: Vec<Vec<bool>> = now
                .iter()
                .zip(&before)
                .map(|((_, skin), old)| fresh_of(skin, old.as_deref()))
                .collect();
            let draws: Vec<Draw<'_>> = now
                .iter()
                .zip(&flags)
                .map(|((body, skin), fresh)| Draw {
                    skin,
                    fresh,
                    body: u64::try_from(*body).unwrap_or(0),
                })
                .collect();
            let mut layer = Layer::new(big);
            raster(&mut layer, &cam, &draws, Take::All);
            let mut ghost = Layer::new(big);
            raster(&mut ghost, &cam, &draws, Take::Fresh);
            let seen = layer.key.iter().zip(&layer.fresh).filter(|(key, fresh)| **key != u64::MAX && **fresh).count();
            let whole = ghost.key.iter().filter(|key| **key != u64::MAX).count();
            let xray = whole > 0 && seen * 2 < whole;
            if xray {
                layer = Layer::new(big);
                raster(&mut layer, &cam, &draws, Take::Old);
            }
            encode(&paint(&layer, &ghost, &cam, xray), cam.size)
        })
        .collect();
    made.into_iter().collect()
}
