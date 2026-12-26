use std::collections::{HashMap, VecDeque};
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::{Hull, Shape};

const HULL_CACHE_CAP: usize = 16_384;
const HULL_CACHE_MAX: usize = 131_072;

fn hull_cache_cap() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var("ARC_HULL_CACHE_CAP")
            .ok()
            .and_then(|raw| raw.trim().parse().ok())
            .map_or(HULL_CACHE_CAP, |n: usize| n.clamp(64, HULL_CACHE_MAX))
    })
}

fn canonical_bits(value: f64) -> u64 {
    if value.abs() <= 0.0 {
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
    order: VecDeque<u64>,
    entries: usize,
}

fn hull_cache() -> &'static Mutex<HullCache> {
    static CACHE: OnceLock<Mutex<HullCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(HullCache {
            buckets: HashMap::new(),
            order: VecDeque::new(),
            entries: 0,
        })
    })
}

pub(super) fn cached(shape: &Shape) -> Arc<Hull> {
    let key = shape_hash(shape);
    {
        let guard = hull_cache().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(bucket) = guard.buckets.get(&key)
            && let Some((_, hit)) = bucket.iter().find(|(known, _)| known == shape)
        {
            return Arc::clone(hit);
        }
    }
    let built = Arc::new(Hull::new(shape));
    let mut guard = hull_cache().lock().unwrap_or_else(PoisonError::into_inner);
    let cap = hull_cache_cap();
    while guard.entries >= cap {
        let Some(old) = guard.order.pop_front() else {
            guard.buckets.clear();
            guard.entries = 0;
            break;
        };
        if let Some(removed) = guard.buckets.remove(&old) {
            guard.entries = guard.entries.saturating_sub(removed.len());
        }
    }
    let mut is_new = false;
    let bucket = guard.buckets.entry(key).or_insert_with(|| {
        is_new = true;
        Vec::new()
    });
    if let Some((_, hit)) = bucket.iter().find(|(known, _)| known == shape) {
        return Arc::clone(hit);
    }
    bucket.push((shape.clone(), Arc::clone(&built)));
    guard.entries += 1;
    if is_new {
        guard.order.push_back(key);
    }
    built
}
