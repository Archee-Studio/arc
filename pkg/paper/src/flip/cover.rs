use std::sync::Arc;

use arc_kernel::mesh::Skin;
use arc_kernel::solid::V3;
use rayon::prelude::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::{Camera, Draw, Layer, Reel, Take, raster, to_len};

const SIDE: usize = 384;
const SPOTS: usize = 400;
const CLOSE: f64 = 0.05;

#[derive(Clone, Debug)]
pub struct Thing {
    pub names: Vec<String>,
    pub sides: Vec<V3>,
}

fn spots(skins: &[(usize, &Arc<Skin>)]) -> Vec<V3> {
    let count: usize = skins.iter().map(|(_, skin)| skin.points.len()).sum();
    let every = skins.iter().flat_map(|(_, skin)| skin.points.iter().copied());
    every.step_by((count / SPOTS).max(1)).collect()
}

fn along(side: V3) -> (V3, V3, V3) {
    let towards = side.unit();
    let apart = if towards.z.abs() < 0.9 { V3::Z } else { V3::Y };
    let right = apart.cross(towards).unit();
    (right, towards.cross(right), towards)
}

fn outline(skins: &[(usize, &Arc<Skin>)], side: V3) -> (Camera, Layer) {
    let (right, up, towards) = along(side);
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for point in skins.iter().flat_map(|(_, skin)| &skin.points) {
        let at = [point.dot(right), point.dot(up)];
        low = [low[0].min(at[0]), low[1].min(at[1])];
        high = [high[0].max(at[0]), high[1].max(at[1])];
    }
    let wide = (high[0] - low[0]).max(high[1] - low[1]).max(1e-6);
    let cells = f64::from(u32::try_from(SIDE).unwrap_or(1));
    let grow = f64::from(u32::try_from(super::SUPER).unwrap_or(1));
    let cam = Camera {
        right,
        up,
        towards,
        left: low[0],
        top: high[1],
        scale: cells / wide / grow,
        size: [SIDE, SIDE],
    };
    let mut layer = Layer::new([SIDE, SIDE]);
    let draws: Vec<Draw<'_>> = skins.iter().map(|(_, skin)| Draw { skin, fresh: &[], body: 0 }).collect();
    raster(&mut layer, &cam, &draws, Take::All);
    (cam, layer)
}

fn behind(cam: &Camera, layer: &Layer, spot: V3) -> bool {
    let grow = cam.scale * f64::from(u32::try_from(super::SUPER).unwrap_or(1));
    let at = [(spot.dot(cam.right) - cam.left) * grow, (cam.top - spot.dot(cam.up)) * grow];
    if at[0] < 0.0 || at[1] < 0.0 {
        return false;
    }
    let (x, y) = (to_len(at[0].floor() + 1.0) - 1, to_len(at[1].floor() + 1.0) - 1);
    let [w, h] = layer.size;
    if x >= w || y >= h {
        return false;
    }
    let front = layer.depth.get(y * w + x).copied().unwrap_or(f32::NEG_INFINITY);
    f64::from(front) > spot.dot(cam.towards) + super::NEAR
}

type Held<'s> = Vec<(usize, &'s Arc<Skin>)>;

fn same(a: V3, b: V3) -> bool {
    (a.unit() - b.unit()).size() < 1e-3
}

fn part(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

impl Reel<'_> {
    #[must_use]
    pub fn open_side(&self, thing: &[String], under: &[String], first: V3) -> V3 {
        let own: Held<'_> = self.of(thing).collect();
        let hosts: Held<'_> = self.of(under).collect();
        let spots = spots(&own);
        let ways = [first, V3::Z, first * -1.0, V3::X, V3::Y, V3::X * -1.0, V3::Y * -1.0, V3::Z * -1.0];
        let shut = |way: V3| {
            let (cam, layer) = outline(&hosts, way);
            let hidden = spots.iter().filter(|spot| behind(&cam, &layer, **spot)).count();
            part(hidden) / part(spots.len().max(1))
        };
        let seen: Vec<(f64, V3)> = ways.into_iter().map(|way| (shut(way), way)).collect();
        let least = seen.iter().map(|(share, _)| *share).fold(1.0, f64::min);
        seen.into_iter().find(|(share, _)| *share <= least + CLOSE).map_or(first, |(_, way)| way)
    }

    #[must_use]
    pub fn hidden(&self, things: &[Thing]) -> Vec<Vec<Vec<f64>>> {
        let skins: Vec<Held<'_>> = things.iter().map(|thing| self.of(&thing.names).collect()).collect();
        let points: Vec<Vec<V3>> = skins.iter().map(|skins| spots(skins)).collect();
        let mut sides: Vec<V3> = Vec::new();
        for own in things.iter().flat_map(|thing| &thing.sides) {
            if !sides.iter().any(|side| same(*side, *own)) {
                sides.push(*own);
            }
        }
        skins
            .par_iter()
            .map(|skins| {
                let views: Vec<(Camera, Layer)> = sides.iter().map(|side| outline(skins, *side)).collect();
                let share = |spots: &[V3], side: &V3| {
                    let at = sides.iter().position(|one| same(*one, *side));
                    at.and_then(|at| views.get(at)).map_or(0.0, |(cam, layer)| {
                        let hidden = spots.iter().filter(|spot| behind(cam, layer, **spot)).count();
                        part(hidden) / part(spots.len().max(1))
                    })
                };
                let each = points.iter().zip(things);
                each.map(|(spots, other)| other.sides.iter().map(|side| share(spots, side)).collect()).collect()
            })
            .collect()
    }
}
