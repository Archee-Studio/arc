pub(crate) mod cutaway;

use arc_kernel::mesh::{Detail, Skin, skin, whole};
use arc_kernel::solid::{Body, Shape, V3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::view::camera::Camera;
use crate::project::view::share::share_lpt;

const DETAIL: Detail = Detail {
    sag: 0.25,
    fair: false,
};
const BASE: f64 = 0.56;
const SPAN: f64 = 0.44;
const GRID: f64 = 1200.0;
const BLEED: f64 = 1.0;
const TONES: f64 = 40.0;

const STEEL: [f32; 3] = [0.58, 0.66, 0.74];
const BRASS: [f32; 3] = [0.86, 0.72, 0.30];
const COPPER: [f32; 3] = [0.84, 0.46, 0.28];
const BRONZE: [f32; 3] = [0.74, 0.56, 0.34];
const CAST_IRON: [f32; 3] = [0.28, 0.44, 0.34];
const ALUMINUM: [f32; 3] = [0.79, 0.82, 0.85];
const RUBBER: [f32; 3] = [0.20, 0.21, 0.23];
const OAK: [f32; 3] = [0.64, 0.44, 0.24];
const PAINT_RED: [f32; 3] = [0.66, 0.22, 0.20];
const DEFAULT_GRAY: [f32; 3] = [0.76, 0.78, 0.80];

pub(crate) fn material_base_rgb(material: Option<&str>) -> [f32; 3] {
    let Some(raw) = material.map(str::trim).filter(|s| !s.is_empty()) else {
        return DEFAULT_GRAY;
    };
    let lower = raw.to_ascii_lowercase();
    if lower.contains("gx15") && !lower.contains("cast iron") {
        return DEFAULT_GRAY;
    }
    match arc_std::norms::materials::lookup_material(raw).map(|spec| spec.key) {
        Some("cast_iron") => return CAST_IRON,
        Some("brass") => return BRASS,
        Some("bronze") => return BRONZE,
        Some("copper") => return COPPER,
        Some("al_6061" | "orange_anodized") => return ALUMINUM,
        Some("nbr") => return RUBBER,
        Some("oak") => return OAK,
        Some("c45" | "ct3" | "ct38" | "s355" | "q345" | "42crmo4" | "stainless_316l") => {
            return STEEL;
        }
        _ => {}
    }
    if lower.contains("copper") || lower.contains("radiator") || lower.contains("cu ") {
        COPPER
    } else if lower.contains("brass") || lower.contains("cuzn") {
        BRASS
    } else if lower.contains("bronze") || lower.contains("cusn") {
        BRONZE
    } else if lower.contains("cast iron")
        || lower.contains("cast_iron")
        || lower.contains("enamel")
        || lower.contains("green")
        || lower.contains("gg2")
        || lower.contains("ggg")
    {
        CAST_IRON
    } else if lower.contains("oak") || lower.contains("wood") || lower.contains("walnut") {
        OAK
    } else if lower.contains("rubber")
        || lower.contains("fkm")
        || lower.contains("viton")
        || lower.contains("epdm")
        || lower.contains("nbr")
        || lower.contains("gasket")
        || lower.contains("seal")
    {
        RUBBER
    } else if lower.contains("red") || lower.contains("maroon") || lower.contains("crimson") {
        PAINT_RED
    } else if lower.contains("alum") || lower.contains("6061") || lower.contains("7075") {
        ALUMINUM
    } else if lower.contains("steel")
        || lower.contains("iron")
        || lower.contains("100cr")
        || lower.contains("c45")
        || lower.contains("s355")
    {
        STEEL
    } else {
        DEFAULT_GRAY
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "shade factor is clamped between 0 and 1"
)]
pub(crate) fn shade_rgb(base: [f32; 3], factor: f64) -> [f32; 3] {
    let gain = factor.clamp(0.0, 1.0) as f32;
    base.map(|channel| (channel.clamp(0.0, 1.0) * gain).clamp(0.0, 1.0))
}

type Tri = [V3; 3];
type Shade = (Vec<P2>, f64, [f32; 3]);

struct Tile {
    points: Tri,
    gray: f64,
    rgb: [f32; 3],
}

struct Deep {
    low: P2,
    step: f64,
    wide: usize,
    high: usize,
    near: Vec<Option<(f64, usize)>>,
}

struct Run {
    from: usize,
    to: usize,
    top: usize,
    end: usize,
    tile: usize,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    reason = "the place on the grid is clamped to the grid"
)]
fn slot(place: f64, most: usize) -> usize {
    (place.max(0.0) as usize).min(most)
}

fn count(index: usize) -> f64 {
    u32::try_from(index).map_or(0.0, f64::from)
}

impl Deep {
    fn new(tiles: &[Tile], camera: &Camera) -> Option<Self> {
        let flat = tiles.iter().flat_map(|tile| tile.points);
        let around = Box2::around(flat.map(|p| camera.flat(p)))?;
        let (x, y) = (around.high.x - around.low.x, around.high.y - around.low.y);
        let step = (x.max(y) / GRID).max(1e-9);
        let most = slot(GRID, usize::MAX) + 1;
        let (wide, high) = (slot(x / step, most) + 1, slot(y / step, most) + 1);
        let mut out = Self {
            low: around.low,
            step,
            wide,
            high,
            near: vec![None; wide * high],
        };
        for (index, tile) in tiles.iter().enumerate() {
            out.lay(index, tile.points, camera);
        }
        Some(out)
    }

    fn lay(&mut self, index: usize, tri: Tri, camera: &Camera) {
        let [a, b, c] = tri.map(|p| camera.flat(p));
        let [da, db, dc] = tri.map(|p| p.dot(camera.toward));
        let turn = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if turn.abs() < 1e-12 {
            return;
        }
        let dx = ((db - da) * (c.y - a.y) - (dc - da) * (b.y - a.y)) / turn;
        let dy = ((dc - da) * (b.x - a.x) - (db - da) * (c.x - a.x)) / turn;
        let least = |all: [f64; 3]| all.into_iter().fold(f64::INFINITY, f64::min);
        let most = |all: [f64; 3]| all.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let (xs, ys) = ([a.x, b.x, c.x], [a.y, b.y, c.y]);
        let row = |at: f64| slot((at - self.low.y) / self.step, self.high - 1);
        let column = |at: f64| slot((at - self.low.x) / self.step, self.wide - 1);
        let (rows, columns) = (
            row(least(ys))..=row(most(ys)),
            column(least(xs))..=column(most(xs)),
        );
        let (top, floor) = (most([da, db, dc]), least([da, db, dc]));
        for row in rows {
            let y = (count(row) + 0.5).mul_add(self.step, self.low.y);
            for column in columns.clone() {
                let x = (count(column) + 0.5).mul_add(self.step, self.low.x);
                let inside = [(a, b), (b, c), (c, a)].iter().all(|(p, q)| {
                    let side = (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x);
                    side * turn >= 0.0
                });
                if !inside {
                    continue;
                }
                let depth = dy.mul_add(y - a.y, dx.mul_add(x - a.x, da));
                let depth = depth.clamp(floor, top);
                if let Some(near) = self.near.get_mut(row * self.wide + column)
                    && near.is_none_or(|(known, _)| depth > known)
                {
                    *near = Some((depth, index));
                }
            }
        }
    }

    fn runs(&self, same: &dyn Fn(usize, usize) -> bool) -> Vec<Run> {
        let mut out = Vec::new();
        let mut open: Vec<Run> = Vec::new();
        for (row, cells) in self.near.chunks(self.wide).enumerate() {
            let mut line: Vec<Run> = Vec::new();
            for (column, cell) in cells.iter().enumerate() {
                let Some((_, tile)) = *cell else {
                    continue;
                };
                match line.last_mut() {
                    Some(run) if run.to == column && same(run.tile, tile) => run.to += 1,
                    _ => line.push(Run {
                        from: column,
                        to: column + 1,
                        top: row,
                        end: row + 1,
                        tile,
                    }),
                }
            }
            let mut before = std::mem::take(&mut open).into_iter().peekable();
            for mut run in line {
                while let Some(old) = before.next_if(|old| old.from < run.from) {
                    out.push(old);
                }
                if let Some(old) = before.next_if(|old| {
                    old.from == run.from && old.to == run.to && same(old.tile, run.tile)
                }) {
                    run.top = old.top;
                }
                open.push(run);
            }
            out.extend(before);
        }
        out.extend(open);
        out
    }

    fn shades(&self, tiles: &[Tile]) -> Vec<Shade> {
        let tone = |index: usize| {
            let tile = tiles.get(index);
            tile.map(|tile| (tile.gray.to_bits(), tile.rgb.map(f32::to_bits)))
        };
        let runs = self.runs(&|a, b| a == b || tone(a) == tone(b));
        let x = |at: usize, by: f64| (count(at) + by).mul_add(self.step, self.low.x);
        let y = |at: usize, by: f64| (count(at) + by).mul_add(self.step, self.low.y);
        runs.iter()
            .filter_map(|run| {
                let tile = tiles.get(run.tile)?;
                let (left, right) = (x(run.from, 0.0), x(run.to, BLEED));
                let (low, high) = (y(run.top, 0.0), y(run.end, BLEED));
                let corners = vec![
                    P2::new(left, low),
                    P2::new(right, low),
                    P2::new(right, high),
                    P2::new(left, high),
                ];
                Some((corners, tile.gray, tile.rgb))
            })
            .collect()
    }
}

pub(crate) fn iso(
    bodies: &[Body],
    materials: &[Option<String>],
    camera: Camera,
    cut_octant: Option<&cutaway::Octant>,
    cut_mask: Option<&[bool]>,
) -> Vec<Shade> {
    let light = (camera.toward + camera.up * 0.65 - camera.right * 0.35).unit();
    let indexed: Vec<(usize, &Body)> = bodies.iter().enumerate().collect();
    let per_body = share_lpt(
        &indexed,
        |(_, body)| body.leaves.len(),
        |&(index, body)| {
            let mat = materials.get(index).and_then(Option::as_deref);
            let base = material_base_rgb(mat);
            let cut_here = cut_octant.filter(|_| {
                cut_mask.is_none_or(|mask| mask.get(index).copied().unwrap_or(false))
            });
            let skins: Vec<Skin> = match whole(body, DETAIL) {
                Ok(built) => vec![built],
                Err(_) => {
                    let max_r = body
                        .leaves
                        .iter()
                        .filter_map(|leaf| match &leaf.shape {
                            Shape::Turn { outline, .. } => Some(outline.bounds().1.1),
                            Shape::Extrude { .. }
                            | Shape::Loft { .. }
                            | Shape::Sweep { .. }
                            | Shape::Shell { .. } => None,
                        })
                        .fold(0.0_f64, f64::max);
                    body.leaves
                        .iter()
                        .filter(|leaf| !leaf.cut)
                        .map(|leaf| skin(leaf, max_r, DETAIL))
                        .collect()
                }
            };
            let mut local = Vec::new();
            let mut clipped_tris = Vec::new();
            for built in skins {
                for &[i0, i1, i2] in &built.faces {
                    let (Some(&a), Some(&b), Some(&c)) = (
                        built.points.get(i0),
                        built.points.get(i1),
                        built.points.get(i2),
                    ) else {
                        continue;
                    };
                    let normal = (b - a).cross(c - a);
                    if normal.dot(camera.toward) <= 1e-9 {
                        continue;
                    }
                    clipped_tris.clear();
                    match cut_here {
                        Some(oct) => cutaway::clip_triangle([a, b, c], oct, &mut clipped_tris),
                        None => clipped_tris.push([a, b, c]),
                    }
                    if clipped_tris.is_empty() {
                        continue;
                    }
                    let unit = normal.unit();
                    let lambert = (unit.dot(light).clamp(0.0, 1.0) * TONES).round() / TONES;
                    let gray = lambert.mul_add(SPAN, BASE);
                    let rgb = shade_rgb(base, gray);
                    for tri in &clipped_tris {
                        local.push(Tile {
                            points: *tri,
                            gray,
                            rgb,
                        });
                    }
                }
            }
            if let Some(oct) = cut_here {
                for (tri, normal) in cutaway::cap::caps(body, oct) {
                    if normal.dot(camera.toward) <= 1e-9 {
                        continue;
                    }
                    let lambert = (normal.unit().dot(light).clamp(0.0, 1.0) * TONES).round() / TONES;
                    let gray = lambert.mul_add(0.18, 0.84).clamp(0.0, 1.0);
                    let rgb = shade_rgb(base, gray);
                    local.push(Tile {
                        points: tri,
                        gray,
                        rgb,
                    });
                }
            }
            local
        },
    );
    let tiles: Vec<Tile> = per_body.into_iter().flatten().collect();
    Deep::new(&tiles, &camera).map_or_else(Vec::new, |deep| deep.shades(&tiles))
}
