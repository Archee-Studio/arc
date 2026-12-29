mod ray;

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use self::ray::{Batch, build_chords};
use super::Shape;
use super::fast::Analytic;
use crate::solid::outline::{Outline, Ring};
use crate::solid::trace::Past;
use crate::solid::vector::{Box3, RayInv, V3};

const HULL_CACHE_CAP: usize = 1024;

fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    }
}

fn shape_hash(shape: &Shape) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let (tag, scalar, outline) = match shape {
        Shape::Extrude { outline, length } => (0_u8, *length, outline),
        Shape::Turn { outline, sweep } => (1_u8, *sweep, outline),
    };
    tag.hash(&mut hasher);
    canonical_bits(scalar).hash(&mut hasher);
    outline.vertices.len().hash(&mut hasher);
    for vertex in &outline.vertices {
        canonical_bits(vertex.x).hash(&mut hasher);
        canonical_bits(vertex.y).hash(&mut hasher);
        canonical_bits(vertex.bulge).hash(&mut hasher);
    }
    hasher.finish()
}

struct HullCache {
    buckets: HashMap<u64, Vec<(Shape, Arc<Hull>)>>,
    entries: usize,
}

fn hull_cache() -> &'static Mutex<HullCache> {
    static CACHE: OnceLock<Mutex<HullCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(HullCache {
            buckets: HashMap::new(),
            entries: 0,
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    Length(f64),
    Sweep { sweep: f64, sin_s: f64, cos_s: f64 },
}

#[inline]
fn in_sweep(y: f64, z: f64, sweep: f64, sin_s: f64, cos_s: f64) -> bool {
    if sweep >= TAU {
        return true;
    }
    if sweep <= 0.0 {
        return false;
    }
    let cross = y.mul_add(sin_s, -(z * cos_s));
    if sweep <= PI {
        ((z > 0.0) & (cross > 0.0)) | ((z == 0.0) & (y >= 0.0))
    } else {
        (z >= 0.0) | (cross > 0.0)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Hull {
    pub(crate) bounds: Box3,
    pub(crate) analytic: Option<Analytic>,
    ring: Ring,
    reach: Reach,
    chords: Vec<Batch>,
    pub(crate) past: Past,
}

fn square(a: f64, b: f64, c: f64) -> [Option<f64>; 2] {
    if a.abs() < 1e-14 {
        return [(b.abs() > 1e-14).then_some(-c / b), None];
    }
    let inner = b.mul_add(b, -(4.0 * a * c));
    if inner < 0.0 {
        return [None, None];
    }
    let root = b.signum().mul_add(inner.sqrt(), b) * -0.5;
    [Some(root / a), (root.abs() > 1e-300).then_some(c / root)]
}

impl Hull {
    pub(crate) fn cached(shape: &Shape) -> Arc<Self> {
        let key = shape_hash(shape);
        {
            let guard = hull_cache().lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(bucket) = guard.buckets.get(&key)
                && let Some((_, hit)) = bucket.iter().find(|(known, _)| known == shape)
            {
                return Arc::clone(hit);
            }
        }
        let built = Arc::new(Self::new(shape));
        let mut guard = hull_cache().lock().unwrap_or_else(PoisonError::into_inner);
        if guard.entries >= HULL_CACHE_CAP {
            guard.buckets.clear();
            guard.entries = 0;
        }
        let bucket = guard.buckets.entry(key).or_default();
        if let Some((_, hit)) = bucket.iter().find(|(known, _)| known == shape) {
            return Arc::clone(hit);
        }
        bucket.push((shape.clone(), Arc::clone(&built)));
        guard.entries += 1;
        built
    }

    pub(crate) fn new(shape: &Shape) -> Self {
        let outline: &Outline = shape.outline();
        let ring = Ring::new(outline);
        let analytic = Analytic::detect(shape, ring.kind());
        let (reach, chords) = match shape {
            Shape::Extrude { length, .. } => (Reach::Length(*length), Vec::new()),
            Shape::Turn { sweep, .. } => {
                let chords = if analytic.is_some() {
                    Vec::new()
                } else {
                    build_chords(outline)
                };
                let (sin_s, cos_s) = sweep.sin_cos();
                (
                    Reach::Sweep {
                        sweep: *sweep,
                        sin_s,
                        cos_s,
                    },
                    chords,
                )
            }
        };
        Self {
            bounds: shape.bounds(),
            analytic,
            ring,
            reach,
            chords,
            past: Past::default(),
        }
    }

    pub(crate) fn contains(&self, p: V3) -> bool {
        if let Some(analytic) = self.analytic {
            return analytic.contains(p);
        }
        match self.reach {
            Reach::Length(length) => p.x > 0.0 && p.x < length && self.ring.contains(p.y, p.z),
            Reach::Sweep {
                sweep,
                sin_s,
                cos_s,
            } => {
                in_sweep(p.y, p.z, sweep, sin_s, cos_s)
                    && self.ring.contains(p.x, p.y.mul_add(p.y, p.z * p.z).sqrt())
            }
        }
    }

    pub(crate) fn contains_batch4(&self, lx: [f64; 4], ly: [f64; 4], lz: [f64; 4]) -> [bool; 4] {
        if let Some(analytic) = self.analytic {
            return analytic.contains_batch4(lx, ly, lz);
        }
        match self.reach {
            Reach::Length(length) => {
                let in_x = [
                    (lx[0] > 0.0) & (lx[0] < length),
                    (lx[1] > 0.0) & (lx[1] < length),
                    (lx[2] > 0.0) & (lx[2] < length),
                    (lx[3] > 0.0) & (lx[3] < length),
                ];
                if !(in_x[0] | in_x[1] | in_x[2] | in_x[3]) {
                    return [false; 4];
                }
                let hit = self.ring.contains_batch4(ly, lz);
                [
                    in_x[0] && hit[0],
                    in_x[1] && hit[1],
                    in_x[2] && hit[2],
                    in_x[3] && hit[3],
                ]
            }
            Reach::Sweep {
                sweep,
                sin_s,
                cos_s,
            } => {
                let in_sweep_m = [
                    in_sweep(ly[0], lz[0], sweep, sin_s, cos_s),
                    in_sweep(ly[1], lz[1], sweep, sin_s, cos_s),
                    in_sweep(ly[2], lz[2], sweep, sin_s, cos_s),
                    in_sweep(ly[3], lz[3], sweep, sin_s, cos_s),
                ];
                if !(in_sweep_m[0] | in_sweep_m[1] | in_sweep_m[2] | in_sweep_m[3]) {
                    return [false; 4];
                }
                let r = [
                    ly[0].mul_add(ly[0], lz[0] * lz[0]).sqrt(),
                    ly[1].mul_add(ly[1], lz[1] * lz[1]).sqrt(),
                    ly[2].mul_add(ly[2], lz[2] * lz[2]).sqrt(),
                    ly[3].mul_add(ly[3], lz[3] * lz[3]).sqrt(),
                ];
                let hit = self.ring.contains_batch4(lx, r);
                [
                    in_sweep_m[0] && hit[0],
                    in_sweep_m[1] && hit[1],
                    in_sweep_m[2] && hit[2],
                    in_sweep_m[3] && hit[3],
                ]
            }
        }
    }

    pub(crate) fn spans_into(
        &self,
        from: V3,
        way: V3,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        self.spans_into_inv(from, way, &RayInv::new(way), hits, out);
    }

    pub(crate) fn spans_into_inv(
        &self,
        from: V3,
        way: V3,
        inv: &RayInv,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        hits.clear();
        out.clear();
        if self.bounds.hit_span(from, inv).is_none() {
            return;
        }
        if let Some(analytic) = self.analytic {
            analytic.spans_into(from, way, out);
            return;
        }
        match self.reach {
            Reach::Length(length) => self.prism(length, from, way, hits),
            Reach::Sweep { sweep, .. } => self.turned(sweep, from, way, hits),
        }
        if let [a, b] = hits.as_mut_slice() {
            if *a > *b {
                std::mem::swap(a, b);
            }
        } else if hits.len() > 2 {
            hits.sort_unstable_by(f64::total_cmp);
        }
        let mut idx = 0_usize;
        let last_pair = hits.len().saturating_sub(1);
        while idx + 4 <= last_pair {
            let Some(&[h0, h1, h2, h3, h4]) = hits.get(idx..idx + 5) else {
                break;
            };
            let pairs = [(h0, h1), (h1, h2), (h2, h3), (h3, h4)];
            let m0 = f64::midpoint(h0, h1);
            let m1 = f64::midpoint(h1, h2);
            let m2 = f64::midpoint(h2, h3);
            let m3 = f64::midpoint(h3, h4);
            let lx = [
                way.x.mul_add(m0, from.x),
                way.x.mul_add(m1, from.x),
                way.x.mul_add(m2, from.x),
                way.x.mul_add(m3, from.x),
            ];
            let ly = [
                way.y.mul_add(m0, from.y),
                way.y.mul_add(m1, from.y),
                way.y.mul_add(m2, from.y),
                way.y.mul_add(m3, from.y),
            ];
            let lz = [
                way.z.mul_add(m0, from.z),
                way.z.mul_add(m1, from.z),
                way.z.mul_add(m2, from.z),
                way.z.mul_add(m3, from.z),
            ];
            let mask = self.contains_batch4(lx, ly, lz);
            for ((a, b), hit) in pairs.into_iter().zip(mask) {
                if b - a < 1e-10 || !hit {
                    continue;
                }
                match out.last_mut() {
                    Some(last) if a - last.1 < 1e-9 => last.1 = b,
                    _ => out.push((a, b)),
                }
            }
            idx += 4;
        }
        let rem = hits.get(idx..).unwrap_or(&[]);
        if rem.len() >= 3 {
            let mut pairs = [(0.0, 0.0); 4];
            let mut mids = [0.0; 4];
            let count = (rem.len() - 1).min(4);
            for (k, pair) in rem.windows(2).take(count).enumerate() {
                if let (&[a, b], Some(ps), Some(ms)) = (pair, pairs.get_mut(k), mids.get_mut(k)) {
                    *ps = (a, b);
                    *ms = f64::midpoint(a, b);
                }
            }
            let fill = mids[0];
            for k in count..4 {
                if let Some(ms) = mids.get_mut(k) {
                    *ms = fill;
                }
            }
            let lx = mids.map(|m| way.x.mul_add(m, from.x));
            let ly = mids.map(|m| way.y.mul_add(m, from.y));
            let lz = mids.map(|m| way.z.mul_add(m, from.z));
            let mask = self.contains_batch4(lx, ly, lz);
            for (&(a, b), &hit) in pairs.iter().zip(&mask).take(count) {
                if b - a < 1e-10 || !hit {
                    continue;
                }
                match out.last_mut() {
                    Some(last) if a - last.1 < 1e-9 => last.1 = b,
                    _ => out.push((a, b)),
                }
            }
        } else {
            for pair in rem.windows(2) {
                let [a, b] = *pair else { continue };
                if b - a < 1e-10 || !self.contains(from + way * f64::midpoint(a, b)) {
                    continue;
                }
                match out.last_mut() {
                    Some(last) if a - last.1 < 1e-9 => last.1 = b,
                    _ => out.push((a, b)),
                }
            }
        }
    }

    pub(crate) fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        let mut hits = Vec::new();
        let mut out = Vec::new();
        self.spans_into(from, way, &mut hits, &mut out);
        out
    }
}
