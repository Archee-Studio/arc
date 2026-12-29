use std::cmp::Ordering;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6, PI};

use crate::project::hatch::tone::group::pitch_rank;

pub(crate) const ANGLES: [f64; 6] = [
    FRAC_PI_4, -FRAC_PI_4, FRAC_PI_6, -FRAC_PI_6, FRAC_PI_3, -FRAC_PI_3,
];
pub(crate) const SCALES: [f64; 4] = [1.0, 0.72, 1.38, 1.72];
pub(crate) const PHASES: [f64; 3] = [0.0, 0.33, 0.67];
pub(crate) const TONE_COUNT: usize = ANGLES.len() * SCALES.len() * PHASES.len();

const ANGLE_TOL: f64 = 2.0 * PI / 180.0;
const CLOSE_ANGLE_TOL: f64 = 25.0 * PI / 180.0;
const PITCH_TOL: f64 = 0.085;
const BASE_TOUCH_EPS: f64 = 1.3;
const MAX_TOUCH_EPS: f64 = 3.2;

pub(crate) fn touch_eps(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        (BASE_TOUCH_EPS / scale).clamp(BASE_TOUCH_EPS * 0.5, MAX_TOUCH_EPS)
    } else {
        BASE_TOUCH_EPS
    }
}

pub(crate) fn tone_indices(step: usize) -> (usize, usize, usize) {
    let slot = step % TONE_COUNT;
    let angle_i = slot % ANGLES.len();
    let scale_i = (slot / ANGLES.len()) % SCALES.len();
    let phase_i = (slot / (ANGLES.len() * SCALES.len())) % PHASES.len();
    (angle_i, scale_i, phase_i)
}

pub(crate) fn palette(step: usize) -> (f64, f64, f64) {
    let (angle_i, scale_i, phase_i) = tone_indices(step);
    let angle = ANGLES.get(angle_i).copied().unwrap_or(FRAC_PI_4);
    let scale = SCALES.get(scale_i).copied().unwrap_or(1.0);
    let phase = PHASES.get(phase_i).copied().unwrap_or(0.0);
    (angle, scale, phase)
}

pub(crate) fn same_angle(a: f64, b: f64) -> bool {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff) < ANGLE_TOL
}

pub(crate) fn same_pitch(a: f64, b: f64) -> bool {
    let hi = a.max(b);
    hi > 0.0 && (a - b).abs() <= PITCH_TOL * hi
}

#[derive(Clone, Copy, Debug)]
struct HatchDir {
    angle: f64,
    cross: bool,
}

fn angle_clash(a: HatchDir, b: HatchDir) -> bool {
    same_angle(a.angle, b.angle)
        || (a.cross && same_angle(a.angle + FRAC_PI_2, b.angle))
        || (b.cross && same_angle(a.angle, b.angle + FRAC_PI_2))
}

fn fines_of(meta: Option<&GroupMeta>) -> &[f64] {
    match meta.map(|m| m.fines.as_slice()) {
        Some(fines) if !fines.is_empty() => fines,
        _ => &[1.0],
    }
}

fn any_pair_match(
    tone_a: usize,
    meta_a: Option<&GroupMeta>,
    tone_b: usize,
    meta_b: Option<&GroupMeta>,
) -> (bool, bool, bool) {
    let (aa, sa, _) = palette(tone_a);
    let (ab, sb, _) = palette(tone_b);
    let dir_a = HatchDir {
        angle: aa,
        cross: meta_a.is_some_and(|m| m.cross),
    };
    let dir_b = HatchDir {
        angle: ab,
        cross: meta_b.is_some_and(|m| m.cross),
    };
    let fines_a = fines_of(meta_a);
    let fines_b = fines_of(meta_b);
    let angle_hit = angle_clash(dir_a, dir_b);
    let pitch_hit = fines_a
        .iter()
        .any(|fa| fines_b.iter().any(|fb| same_pitch(fa * sa, fb * sb)));
    (angle_hit && pitch_hit, angle_hit, pitch_hit)
}

pub(crate) struct GroupMeta {
    pub(crate) fines: Vec<f64>,
    pub(crate) area: f64,
    pub(crate) min_body: usize,
    pub(crate) is_ring: bool,
    pub(crate) cross: bool,
}

fn angle_sep(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff)
}

fn close_angle_clash(a: HatchDir, b: HatchDir) -> bool {
    angle_sep(a.angle, b.angle) < CLOSE_ANGLE_TOL
        || (a.cross && angle_sep(a.angle + FRAC_PI_2, b.angle) < CLOSE_ANGLE_TOL)
        || (b.cross && angle_sep(a.angle, b.angle + FRAC_PI_2) < CLOSE_ANGLE_TOL)
}

fn close_angle_weight(
    tone: usize,
    gid: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> f64 {
    let (angle, _, _) = palette(tone);
    let own = HatchDir {
        angle,
        cross: meta.get(gid).is_some_and(|m| m.cross),
    };
    let mut weight = 0.0;
    for &neighbor in group_adj.get(gid).into_iter().flatten() {
        let Some(seen) = assigned.get(neighbor).copied().flatten() else {
            continue;
        };
        let nb_meta = meta.get(neighbor);
        let (nb_angle, _, _) = palette(seen);
        let nb = HatchDir {
            angle: nb_angle,
            cross: nb_meta.is_some_and(|m| m.cross),
        };
        if close_angle_clash(own, nb) {
            weight += nb_meta.map_or(1.0, |m| m.area.max(1.0));
        }
    }
    weight
}

#[derive(Clone, Copy)]
struct ToneScore {
    same_pair: usize,
    same_tuple: usize,
    same_ang: usize,
    pair_weight: f64,
    ang_weight: f64,
    fallback_angle: usize,
    close_weight: f64,
    same_pit: usize,
    fallback_scale: usize,
    shifted_phase: usize,
    rank: usize,
    tone: usize,
}

impl ToneScore {
    fn cmp(self, other: Self) -> Ordering {
        self.same_pair
            .cmp(&other.same_pair)
            .then_with(|| self.same_tuple.cmp(&other.same_tuple))
            .then_with(|| self.same_ang.cmp(&other.same_ang))
            .then_with(|| self.pair_weight.total_cmp(&other.pair_weight))
            .then_with(|| self.ang_weight.total_cmp(&other.ang_weight))
            .then_with(|| self.fallback_angle.cmp(&other.fallback_angle))
            .then_with(|| self.close_weight.total_cmp(&other.close_weight))
            .then_with(|| self.same_pit.cmp(&other.same_pit))
            .then_with(|| self.fallback_scale.cmp(&other.fallback_scale))
            .then_with(|| self.shifted_phase.cmp(&other.shifted_phase))
            .then_with(|| self.rank.cmp(&other.rank))
            .then_with(|| self.tone.cmp(&other.tone))
    }
}

fn score_tone(
    tone: usize,
    gid: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> ToneScore {
    let (angle_i, scale_i, phase_i) = tone_indices(tone);
    let own_meta = meta.get(gid);
    let is_ring = own_meta.is_some_and(|m| m.is_ring);
    let mut same_pair = 0_usize;
    let mut same_tuple = 0_usize;
    let mut same_ang = 0_usize;
    let mut pair_weight = 0.0;
    let mut ang_weight = 0.0;
    let mut same_pit = 0_usize;
    for &neighbor in group_adj.get(gid).into_iter().flatten() {
        let Some(seen) = assigned.get(neighbor).copied().flatten() else {
            continue;
        };
        let nb_meta = meta.get(neighbor);
        let weight = nb_meta.map_or(1.0, |m| m.area.max(1.0));
        let (pair_hit, angle_hit, pitch_hit) = any_pair_match(tone, own_meta, seen, nb_meta);
        if pair_hit {
            same_pair += 1;
            pair_weight += weight;
            if tone_indices(seen).2 == phase_i {
                same_tuple += 1;
            }
        }
        if angle_hit {
            same_ang += 1;
            ang_weight += weight;
        }
        if pitch_hit {
            same_pit += 1;
        }
    }
    let fallback_angle = usize::from(angle_i >= 2);
    let fallback_scale = usize::from(scale_i >= 3);
    let rank = if is_ring { pitch_rank(scale_i) } else { 0 };
    let close_weight = if fallback_angle > 0 {
        close_angle_weight(tone, gid, meta, group_adj, assigned)
    } else {
        0.0
    };
    ToneScore {
        same_pair,
        same_tuple,
        same_ang,
        pair_weight,
        ang_weight,
        fallback_angle,
        close_weight,
        same_pit,
        fallback_scale,
        shifted_phase: usize::from(phase_i != 0),
        rank,
        tone,
    }
}

fn saturation(
    gid: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> (u32, usize) {
    let own_cross = meta.get(gid).is_some_and(|m| m.cross);
    let mut angle_mask = 0_u8;
    let mut seen_pairs: Vec<(usize, u64)> = Vec::new();
    for &neighbor in group_adj.get(gid).into_iter().flatten() {
        let Some(tone) = assigned.get(neighbor).copied().flatten() else {
            continue;
        };
        let (angle_i, scale_i, _) = tone_indices(tone);
        let Some(nb_meta) = meta.get(neighbor) else {
            continue;
        };
        let nb_dir = HatchDir {
            angle: ANGLES.get(angle_i).copied().unwrap_or(FRAC_PI_4),
            cross: nb_meta.cross,
        };
        for (cand_i, &cand_angle) in ANGLES.iter().enumerate() {
            let cand_dir = HatchDir {
                angle: cand_angle,
                cross: own_cross,
            };
            if angle_clash(cand_dir, nb_dir) {
                angle_mask |= 1_u8 << cand_i;
            }
        }
        let scale = SCALES.get(scale_i).copied().unwrap_or(1.0);
        for &fine in &nb_meta.fines {
            let bucket = (fine * scale * 100.0).round();
            let key = (angle_i, bucket.to_bits());
            if !seen_pairs.contains(&key) {
                seen_pairs.push(key);
            }
        }
    }
    (angle_mask.count_ones(), seen_pairs.len())
}

fn best_tone(
    gid: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> usize {
    (0..TONE_COUNT)
        .min_by(|a, b| {
            score_tone(*a, gid, meta, group_adj, assigned)
                .cmp(score_tone(*b, gid, meta, group_adj, assigned))
        })
        .unwrap_or(0)
}

fn node_conflicts(
    gid: usize,
    tone: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> (usize, usize, usize, f64) {
    let own_meta = meta.get(gid);
    let mut pair_hits = 0_usize;
    let mut angle_hits = 0_usize;
    for &neighbor in group_adj.get(gid).into_iter().flatten() {
        let Some(seen) = assigned.get(neighbor).copied().flatten() else {
            continue;
        };
        let (pair_hit, angle_hit, _) = any_pair_match(tone, own_meta, seen, meta.get(neighbor));
        if pair_hit {
            pair_hits += 1;
        }
        if angle_hit {
            angle_hits += 1;
        }
    }
    let fallback_angle = usize::from(tone_indices(tone).0 >= 2);
    let close_weight = if fallback_angle > 0 {
        close_angle_weight(tone, gid, meta, group_adj, assigned)
    } else {
        0.0
    };
    (pair_hits, angle_hits, fallback_angle, close_weight)
}

fn better_conflict(next: (usize, usize, usize, f64), cur: (usize, usize, usize, f64)) -> bool {
    (next.0, next.1, next.2)
        .cmp(&(cur.0, cur.1, cur.2))
        .then_with(|| next.3.total_cmp(&cur.3))
        .is_lt()
}

fn cmp_candidate(
    a: usize,
    b: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> Ordering {
    let sat_a = saturation(a, meta, group_adj, assigned);
    let sat_b = saturation(b, meta, group_adj, assigned);
    let deg_a = group_adj.get(a).map_or(0, Vec::len);
    let deg_b = group_adj.get(b).map_or(0, Vec::len);
    let area_a = meta.get(a).map_or(0.0, |m| m.area);
    let area_b = meta.get(b).map_or(0.0, |m| m.area);
    let body_a = meta.get(a).map_or(usize::MAX, |m| m.min_body);
    let body_b = meta.get(b).map_or(usize::MAX, |m| m.min_body);
    sat_a
        .cmp(&sat_b)
        .then_with(|| deg_a.cmp(&deg_b))
        .then_with(|| area_a.total_cmp(&area_b))
        .then_with(|| body_b.cmp(&body_a))
}

fn total_conflicts(
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
) -> (usize, usize) {
    let mut pairs = 0_usize;
    let mut angles = 0_usize;
    for i in 0..meta.len() {
        let Some(ta) = assigned.get(i).copied().flatten() else {
            continue;
        };
        let ma = meta.get(i);
        for &j in group_adj.get(i).into_iter().flatten() {
            if j <= i {
                continue;
            }
            let Some(tb) = assigned.get(j).copied().flatten() else {
                continue;
            };
            let (pair_hit, angle_hit, _) = any_pair_match(ta, ma, tb, meta.get(j));
            if pair_hit {
                pairs += 1;
            }
            if angle_hit {
                angles += 1;
            }
        }
    }
    (pairs, angles)
}

fn repair_pair(
    gid: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &mut [Option<usize>],
) -> bool {
    let Some(cur_tone) = assigned.get(gid).copied().flatten() else {
        return false;
    };
    let cur = total_conflicts(meta, group_adj, assigned);
    if cur.0 == 0 {
        return false;
    }
    let neighbors: Vec<usize> = group_adj.get(gid).cloned().unwrap_or_default();
    for nb in neighbors {
        let Some(nb_tone) = assigned.get(nb).copied().flatten() else {
            continue;
        };
        if !any_pair_match(cur_tone, meta.get(gid), nb_tone, meta.get(nb)).0 {
            continue;
        }
        let alt = best_tone(nb, meta, group_adj, assigned);
        if alt == nb_tone {
            continue;
        }
        if let Some(slot) = assigned.get_mut(nb) {
            *slot = Some(alt);
        }
        let next_gid = best_tone(gid, meta, group_adj, assigned);
        let prev_gid = assigned.get(gid).copied().flatten();
        if let Some(slot) = assigned.get_mut(gid) {
            *slot = Some(next_gid);
        }
        if total_conflicts(meta, group_adj, assigned) < cur {
            return true;
        }
        if let Some(slot) = assigned.get_mut(gid) {
            *slot = prev_gid;
        }
        if let Some(slot) = assigned.get_mut(nb) {
            *slot = Some(nb_tone);
        }
    }
    false
}

pub(crate) fn solve_groups(meta: &[GroupMeta], group_adj: &[Vec<usize>]) -> Vec<Option<usize>> {
    let count = meta.len();
    let mut assigned: Vec<Option<usize>> = vec![None; count];
    let mut remaining: Vec<usize> = (0..count).collect();
    while !remaining.is_empty() {
        let Some((pos, &gid)) = remaining
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| cmp_candidate(**a, **b, meta, group_adj, &assigned))
        else {
            break;
        };
        remaining.swap_remove(pos);
        let choice = best_tone(gid, meta, group_adj, &assigned);
        if let Some(slot) = assigned.get_mut(gid) {
            *slot = Some(choice);
        }
    }
    for _ in 0..16 {
        let mut improved = false;
        for gid in 0..count {
            let Some(current) = assigned.get(gid).copied().flatten() else {
                continue;
            };
            let cur_conflicts = node_conflicts(gid, current, meta, group_adj, &assigned);
            if (cur_conflicts.0, cur_conflicts.1, cur_conflicts.2) == (0, 0, 0) {
                continue;
            }
            let choice = best_tone(gid, meta, group_adj, &assigned);
            let next_conflicts = node_conflicts(gid, choice, meta, group_adj, &assigned);
            if better_conflict(next_conflicts, cur_conflicts) {
                if let Some(slot) = assigned.get_mut(gid) {
                    *slot = Some(choice);
                }
                improved = true;
            } else if cur_conflicts.0 > 0 && repair_pair(gid, meta, group_adj, &mut assigned) {
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    assigned
}
