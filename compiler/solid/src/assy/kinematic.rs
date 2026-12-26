use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use serde::{Deserialize, Serialize};

use super::{EPS, Obb, Obstacle, box_finite, box_ordered, push_unique, usize_to_f64, vec_finite};
use crate::vector::{Box3, V3};

pub const DEFAULT_KINEMATIC_SAMPLES: usize = 72;
pub const MAX_KINEMATIC_SAMPLES: usize = 360;

#[derive(Default)]
struct PairHash(u64);

impl Hasher for PairHash {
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

type PairMap<K, V> = HashMap<K, V, BuildHasherDefault<PairHash>>;

#[derive(Clone, Copy)]
struct HitEntry {
    sample_index: usize,
    sample_value: f64,
    penetration_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Motion {
    Rotate {
        pivot: V3,
        axis: V3,
        start_deg: f64,
        end_deg: f64,
    },
    Translate {
        axis: V3,
        travel: (f64, f64),
    },
}

impl Motion {
    #[must_use]
    pub const fn full_rotation(pivot: V3, axis: V3) -> Self {
        Self::Rotate {
            pivot,
            axis,
            start_deg: 0.0,
            end_deg: 360.0,
        }
    }

    #[must_use]
    pub const fn arc(pivot: V3, axis: V3, start_deg: f64, end_deg: f64) -> Self {
        Self::Rotate {
            pivot,
            axis,
            start_deg,
            end_deg,
        }
    }

    #[must_use]
    pub const fn slide(axis: V3, min_mm: f64, max_mm: f64) -> Self {
        Self::Translate {
            axis,
            travel: (min_mm, max_mm),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweptPart {
    pub name: String,
    pub bounds: Box3,
    pub motion: Motion,
    #[serde(default)]
    pub clearance_mm: f64,
}

impl SweptPart {
    #[must_use]
    pub fn new(name: impl Into<String>, bounds: Box3, motion: Motion) -> Self {
        Self {
            name: name.into(),
            bounds,
            motion,
            clearance_mm: 0.0,
        }
    }

    #[must_use]
    pub const fn with_clearance(mut self, clearance_mm: f64) -> Self {
        self.clearance_mm = clearance_mm;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KinematicHit {
    pub part: String,
    pub obstacle: String,
    pub sample_index: usize,
    pub sample_value: f64,
    pub penetration_mm: f64,
    pub moving_pair: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KinematicIssue {
    NonFiniteInput,
    InvalidBounds,
    InvalidAxis,
    InvalidTravel,
    InvalidClearance,
    StaticCollision,
    MovingCollision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KinematicReport {
    pub passed: bool,
    pub sample_count: usize,
    pub pair_checks: usize,
    pub collisions: Vec<KinematicHit>,
    pub worst_hit: Option<KinematicHit>,
    pub issues: Vec<KinematicIssue>,
}

struct PartCache<'a> {
    idx: usize,
    part: &'a SweptPart,
    unit_axis: V3,
    base_center: V3,
    half: V3,
    span: f64,
    full_turn: bool,
}

struct ObsCache {
    idx: usize,
    obb: Obb,
    bounds: Box3,
}

#[derive(Clone, Copy)]
struct PoseCache {
    obb: Obb,
    bounds: Box3,
    value: f64,
}

fn validate_part(part: &SweptPart, issues: &mut Vec<KinematicIssue>) -> Option<V3> {
    let mut ok = true;
    if !box_finite(part.bounds) || !part.clearance_mm.is_finite() {
        push_unique(issues, KinematicIssue::NonFiniteInput);
        return None;
    }
    if !box_ordered(part.bounds) {
        push_unique(issues, KinematicIssue::InvalidBounds);
        ok = false;
    }
    if part.clearance_mm < 0.0 {
        push_unique(issues, KinematicIssue::InvalidClearance);
        ok = false;
    }
    let axis = match part.motion {
        Motion::Rotate {
            pivot,
            axis,
            start_deg,
            end_deg,
        } => {
            if !vec_finite(pivot)
                || !vec_finite(axis)
                || !start_deg.is_finite()
                || !end_deg.is_finite()
            {
                push_unique(issues, KinematicIssue::NonFiniteInput);
                return None;
            }
            axis
        }
        Motion::Translate { axis, travel } => {
            if !vec_finite(axis) || !travel.0.is_finite() || !travel.1.is_finite() {
                push_unique(issues, KinematicIssue::NonFiniteInput);
                return None;
            }
            if travel.0 > travel.1 + EPS {
                push_unique(issues, KinematicIssue::InvalidTravel);
                ok = false;
            }
            axis
        }
    };
    let size = axis.size();
    if size <= EPS {
        push_unique(issues, KinematicIssue::InvalidAxis);
        return None;
    }
    ok.then_some(axis * (1.0 / size))
}

fn sample_pose(cache: &PartCache<'_>, idx: usize, count: usize) -> PoseCache {
    match cache.part.motion {
        Motion::Rotate {
            pivot, start_deg, ..
        } => {
            let t = if cache.full_turn {
                usize_to_f64(idx) / usize_to_f64(count)
            } else if count <= 1 {
                0.0
            } else {
                usize_to_f64(idx) / usize_to_f64(count - 1)
            };
            let deg = cache.span.mul_add(t, start_deg);
            let obb = Obb::rotated_cached(
                cache.base_center,
                cache.half,
                pivot,
                cache.unit_axis,
                deg.to_radians(),
            );
            let bounds = obb.aabb();
            PoseCache {
                obb,
                bounds,
                value: deg,
            }
        }
        Motion::Translate { travel, .. } => {
            let t = if count <= 1 {
                0.0
            } else {
                usize_to_f64(idx) / usize_to_f64(count - 1)
            };
            let stroke = cache.span.mul_add(t, travel.0);
            let shift = cache.unit_axis * stroke;
            let obb = Obb {
                center: cache.base_center + shift,
                half: cache.half,
                axes: [V3::X, V3::Y, V3::Z],
            };
            let bounds = Box3 {
                low: cache.part.bounds.low + shift,
                high: cache.part.bounds.high + shift,
            };
            PoseCache {
                obb,
                bounds,
                value: stroke,
            }
        }
    }
}

fn record_hit(
    best_by_pair: &mut PairMap<(usize, usize, bool), HitEntry>,
    key: (usize, usize, bool),
    entry: HitEntry,
) {
    match best_by_pair.get_mut(&key) {
        Some(prev) if prev.penetration_mm >= entry.penetration_mm => {}
        Some(prev) => *prev = entry,
        None => {
            best_by_pair.insert(key, entry);
        }
    }
}

fn aabb_overlap(a: Box3, b: Box3, margin: f64) -> bool {
    a.high.x + margin - b.low.x > EPS
        && b.high.x + margin - a.low.x > EPS
        && a.high.y + margin - b.low.y > EPS
        && b.high.y + margin - a.low.y > EPS
        && a.high.z + margin - b.low.z > EPS
        && b.high.z + margin - a.low.z > EPS
}

struct SweepCtx<'a> {
    parts: &'a [PartCache<'a>],
    obs: &'a [ObsCache],
    max_clearance: f64,
    poses: Vec<PoseCache>,
    part_order: Vec<usize>,
    active_obs: Vec<usize>,
    issues: Vec<KinematicIssue>,
    best: PairMap<(usize, usize, bool), HitEntry>,
}

impl SweepCtx<'_> {
    fn check_sample(&mut self, s: usize) -> usize {
        self.part_order.sort_unstable_by(|&a, &b| {
            let la = self.poses.get(a).map_or(0.0, |p| p.bounds.low.x);
            let lb = self.poses.get(b).map_or(0.0, |p| p.bounds.low.x);
            la.total_cmp(&lb)
        });
        let mut checks = 0usize;
        if !self.obs.is_empty() {
            self.active_obs.clear();
            let mut next_obs = 0usize;
            for &pi in &self.part_order {
                let (Some(pc), Some(pose)) = (self.parts.get(pi), self.poses.get(pi)) else {
                    continue;
                };
                let margin = pc.part.clearance_mm;
                let p_lo = pose.bounds.low.x - margin;
                let p_hi = pose.bounds.high.x + margin;
                while let Some(ob) = self.obs.get(next_obs) {
                    if ob.bounds.low.x > p_hi + EPS {
                        break;
                    }
                    self.active_obs.push(next_obs);
                    next_obs += 1;
                }
                self.active_obs.retain(|&oi| {
                    self.obs
                        .get(oi)
                        .is_some_and(|ob| ob.bounds.high.x >= p_lo - EPS)
                });
                for &oi in &self.active_obs {
                    let Some(ob) = self.obs.get(oi) else {
                        continue;
                    };
                    if ob.bounds.low.x > p_hi + EPS {
                        continue;
                    }
                    if !aabb_overlap(pose.bounds, ob.bounds, margin) {
                        continue;
                    }
                    checks += 1;
                    if let Some(penetration_mm) =
                        pose.obb
                            .penetration_with_aabb(pose.bounds, &ob.obb, ob.bounds, margin)
                    {
                        push_unique(&mut self.issues, KinematicIssue::StaticCollision);
                        record_hit(
                            &mut self.best,
                            (pc.idx, ob.idx, false),
                            HitEntry {
                                sample_index: s,
                                sample_value: pose.value,
                                penetration_mm,
                            },
                        );
                    }
                }
            }
        }
        let max_c = self.max_clearance;
        let len = self.part_order.len();
        for ii in 0..len {
            let Some(&a) = self.part_order.get(ii) else {
                continue;
            };
            let (Some(pa), Some(pose_a)) = (self.parts.get(a), self.poses.get(a)) else {
                continue;
            };
            let limit_x = pose_a.bounds.high.x + max_c;
            for jj in (ii + 1)..len {
                let Some(&b) = self.part_order.get(jj) else {
                    continue;
                };
                let (Some(pb), Some(pose_b)) = (self.parts.get(b), self.poses.get(b)) else {
                    continue;
                };
                if pose_b.bounds.low.x >= limit_x - EPS {
                    break;
                }
                let margin = pa.part.clearance_mm.max(pb.part.clearance_mm);
                if !aabb_overlap(pose_a.bounds, pose_b.bounds, margin) {
                    continue;
                }
                checks += 1;
                if let Some(penetration_mm) = pose_a.obb.penetration_with_aabb(
                    pose_a.bounds,
                    &pose_b.obb,
                    pose_b.bounds,
                    margin,
                ) {
                    push_unique(&mut self.issues, KinematicIssue::MovingCollision);
                    let (key, val) = if pa.idx <= pb.idx {
                        ((pa.idx, pb.idx, true), pose_a.value)
                    } else {
                        ((pb.idx, pa.idx, true), pose_b.value)
                    };
                    record_hit(
                        &mut self.best,
                        key,
                        HitEntry {
                            sample_index: s,
                            sample_value: val,
                            penetration_mm,
                        },
                    );
                }
            }
        }
        checks
    }
}

#[must_use]
pub fn prove_kinematic_sweep(
    moving: &[SweptPart],
    static_obstacles: &[Obstacle],
    samples: usize,
) -> KinematicReport {
    let sample_count = samples.clamp(1, MAX_KINEMATIC_SAMPLES);
    let mut issues = Vec::new();
    let mut valid_parts = Vec::with_capacity(moving.len());
    let mut max_clearance = 0.0_f64;
    for (idx, part) in moving.iter().enumerate() {
        if let Some(unit_axis) = validate_part(part, &mut issues) {
            let (span, full_turn) = match part.motion {
                Motion::Rotate {
                    start_deg, end_deg, ..
                } => {
                    let s = end_deg - start_deg;
                    (s, (s.abs() - 360.0).abs() <= 1e-6)
                }
                Motion::Translate { travel, .. } => (travel.1 - travel.0, false),
            };
            max_clearance = max_clearance.max(part.clearance_mm);
            valid_parts.push(PartCache {
                idx,
                part,
                unit_axis,
                base_center: part.bounds.middle(),
                half: (part.bounds.high - part.bounds.low) * 0.5,
                span,
                full_turn,
            });
        }
    }
    let mut valid_obstacles = Vec::with_capacity(static_obstacles.len());
    for (idx, obs) in static_obstacles.iter().enumerate() {
        if !box_finite(obs.bounds) {
            push_unique(&mut issues, KinematicIssue::NonFiniteInput);
            continue;
        }
        if !box_ordered(obs.bounds) {
            push_unique(&mut issues, KinematicIssue::InvalidBounds);
            continue;
        }
        valid_obstacles.push(ObsCache {
            idx,
            obb: Obb::from_box(obs.bounds),
            bounds: obs.bounds,
        });
    }
    valid_obstacles.sort_unstable_by(|a, b| a.bounds.low.x.total_cmp(&b.bounds.low.x));

    let part_count = valid_parts.len();
    let mut ctx = SweepCtx {
        parts: &valid_parts,
        obs: &valid_obstacles,
        max_clearance,
        poses: Vec::with_capacity(part_count),
        part_order: (0..part_count).collect(),
        active_obs: Vec::new(),
        issues,
        best: PairMap::default(),
    };
    let mut pair_checks = 0usize;
    for s in 0..sample_count {
        ctx.poses.clear();
        for cache in ctx.parts {
            ctx.poses.push(sample_pose(cache, s, sample_count));
        }
        pair_checks += ctx.check_sample(s);
    }

    let mut entries: Vec<((usize, usize, bool), HitEntry)> = ctx.best.into_iter().collect();
    entries.sort_unstable_by_key(|&(k, _)| k);
    let collisions: Vec<KinematicHit> = entries
        .into_iter()
        .filter_map(|((part_idx, other_idx, moving_pair), entry)| {
            let part = moving.get(part_idx)?;
            let obstacle = if moving_pair {
                moving.get(other_idx)?.name.clone()
            } else {
                static_obstacles.get(other_idx)?.name.clone()
            };
            Some(KinematicHit {
                part: part.name.clone(),
                obstacle,
                sample_index: entry.sample_index,
                sample_value: entry.sample_value,
                penetration_mm: entry.penetration_mm,
                moving_pair,
            })
        })
        .collect();
    let worst_hit = collisions
        .iter()
        .max_by(|a, b| a.penetration_mm.total_cmp(&b.penetration_mm))
        .cloned();
    let passed = ctx.issues.is_empty();
    KinematicReport {
        passed,
        sample_count,
        pair_checks,
        collisions,
        worst_hit,
        issues: ctx.issues,
    }
}
