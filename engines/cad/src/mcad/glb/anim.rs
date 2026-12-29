use core::f64::consts::TAU;

use crate::mcad::error::GltfError;
use crate::mcad::glb::scene::GlbNodePart;
use crate::mcad::num::{f64_to_f32_finite, normalize_f32, validate_name};

const QUAT_NORM_TOL: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimChannelKind {
    Translation,
    Rotation,
    Scale,
}

impl AnimChannelKind {
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Translation => "translation",
            Self::Rotation => "rotation",
            Self::Scale => "scale",
        }
    }

    #[must_use]
    pub const fn stride(self) -> usize {
        match self {
            Self::Translation | Self::Scale => 3,
            Self::Rotation => 4,
        }
    }

    pub(crate) const fn gltf_type(self) -> &'static str {
        match self {
            Self::Translation | Self::Scale => "VEC3",
            Self::Rotation => "VEC4",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub node_index: usize,
    pub kind: AnimChannelKind,
    pub times_s: Vec<f32>,
    pub values: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimClip {
    pub name: String,
    pub tracks: Vec<AnimTrack>,
}

#[must_use]
pub fn build_spin_track(
    node_index: usize,
    axis: [f32; 3],
    angular_vel_rad_s: f32,
    duration_s: f32,
    steps: usize,
) -> AnimTrack {
    let ax = normalize_axis(axis);
    let omega = if angular_vel_rad_s.is_finite() { f64::from(angular_vel_rad_s) } else { 0.0 };
    let dur = if duration_s.is_finite() && duration_s > 0.0 { f64::from(duration_s) } else { 1.0 };
    let segs = steps.max(1);
    let segs_f = usize_to_f64(segs);
    let count = segs.saturating_add(1);
    let mut times_s = Vec::with_capacity(count);
    let mut values = Vec::with_capacity(count.saturating_mul(4));
    for i in 0..=segs {
        let t = dur * (usize_to_f64(i) / segs_f);
        let (s, c) = (0.5 * omega * t).sin_cos();
        let q = norm_quat_f64([ax[0] * s, ax[1] * s, ax[2] * s, c]);
        times_s.push(f64_to_f32_clamped(t));
        for comp in q {
            values.push(f64_to_f32_clamped(comp));
        }
    }
    AnimTrack { node_index, kind: AnimChannelKind::Rotation, times_s, values }
}

#[must_use]
pub fn build_explode_clip(
    parts: &[GlbNodePart<'_>],
    directions: &[[f32; 3]],
    distances_m: &[f32],
    duration_s: f32,
) -> AnimClip {
    let dur = if duration_s.is_finite() && duration_s > 0.0 { normalize_f32(duration_s) } else { 1.0 };
    let mut tracks = Vec::with_capacity(parts.len());
    for (idx, part) in parts.iter().enumerate() {
        let (Some(&dir), Some(&dist)) = (directions.get(idx), distances_m.get(idx)) else {
            continue;
        };
        let d_norm = normalize_axis(dir);
        let d = if dist.is_finite() { f64::from(dist) } else { 0.0 };
        let start = part.translation;
        let end = [
            f64_to_f32_clamped(f64::from(start[0]) + d_norm[0] * d),
            f64_to_f32_clamped(f64::from(start[1]) + d_norm[1] * d),
            f64_to_f32_clamped(f64::from(start[2]) + d_norm[2] * d),
        ];
        tracks.push(AnimTrack {
            node_index: idx,
            kind: AnimChannelKind::Translation,
            times_s: vec![0.0, dur],
            values: vec![
                normalize_f32(start[0]),
                normalize_f32(start[1]),
                normalize_f32(start[2]),
                end[0],
                end[1],
                end[2],
            ],
        });
    }
    AnimClip { name: "explode".to_owned(), tracks }
}

#[must_use]
pub fn build_cutaway_clip(
    hidden_nodes: &[usize],
    slide_offset_m: [f32; 3],
    duration_s: f32,
) -> AnimClip {
    let dur = if duration_s.is_finite() && duration_s > 0.0 { normalize_f32(duration_s) } else { 1.0 };
    let off = [
        if slide_offset_m[0].is_finite() { normalize_f32(slide_offset_m[0]) } else { 0.0 },
        if slide_offset_m[1].is_finite() { normalize_f32(slide_offset_m[1]) } else { 0.0 },
        if slide_offset_m[2].is_finite() { normalize_f32(slide_offset_m[2]) } else { 0.0 },
    ];
    let mut tracks = Vec::with_capacity(hidden_nodes.len().saturating_mul(2));
    for &node_index in hidden_nodes {
        tracks.push(AnimTrack {
            node_index,
            kind: AnimChannelKind::Translation,
            times_s: vec![0.0, dur],
            values: vec![0.0, 0.0, 0.0, off[0], off[1], off[2]],
        });
        tracks.push(AnimTrack {
            node_index,
            kind: AnimChannelKind::Scale,
            times_s: vec![0.0, dur],
            values: vec![1.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        });
    }
    AnimClip { name: "cutaway".to_owned(), tracks }
}

pub type RawJointTrack = (usize, bool, Vec<f32>, Vec<f32>);

#[must_use]
pub fn build_motion_clip(
    raw_tracks: Option<Vec<RawJointTrack>>,
) -> Option<AnimClip> {
    let raw = raw_tracks?;
    let mut tracks: Vec<AnimTrack> = raw
        .into_iter()
        .map(|(node_index, is_rotation, times_s, values)| AnimTrack {
            node_index,
            kind: if is_rotation {
                AnimChannelKind::Rotation
            } else {
                AnimChannelKind::Translation
            },
            times_s,
            values,
        })
        .collect();
    if tracks.is_empty() {
        tracks.push(build_spin_track(
            0,
            [0.0, 0.0, 1.0],
            f64_to_f32_clamped(TAU),
            1.0,
            16,
        ));
    }
    Some(AnimClip {
        name: "motion".to_owned(),
        tracks,
    })
}

#[must_use]
pub fn build_radial_explode_clip(nodes: &[GlbNodePart<'_>]) -> AnimClip {
    let mut dirs = Vec::with_capacity(nodes.len());
    let mut dists = Vec::with_capacity(nodes.len());
    let n_f = f64::from(u32::try_from(nodes.len().max(1)).unwrap_or(1));
    for idx in 0..nodes.len() {
        let ang = TAU * (f64::from(u32::try_from(idx).unwrap_or(0)) / n_f);
        dirs.push([
            f64_to_f32_clamped(ang.cos()),
            f64_to_f32_clamped(ang.sin()),
            0.25,
        ]);
        dists.push(0.08 * f64_to_f32_clamped(f64::from(u32::try_from(idx + 1).unwrap_or(1))));
    }
    build_explode_clip(nodes, &dirs, &dists, 1.0)
}

pub(crate) fn validate_clip(clip: &AnimClip, node_count: usize) -> Result<(), GltfError> {
    validate_name(&clip.name)?;
    if clip.tracks.is_empty() {
        return Err(GltfError::InvalidAnimation {
            name: clip.name.clone(),
            reason: "clip must contain at least one track",
        });
    }
    for track in &clip.tracks {
        validate_track(&clip.name, track, node_count)?;
    }
    Ok(())
}

fn validate_track(clip_name: &str, track: &AnimTrack, node_count: usize) -> Result<(), GltfError> {
    let err = |reason: &'static str| GltfError::InvalidAnimation {
        name: clip_name.to_owned(),
        reason,
    };
    if track.node_index >= node_count {
        return Err(err("track node_index out of bounds"));
    }
    if track.times_s.is_empty() {
        return Err(err("track times_s must not be empty"));
    }
    let mut prev: Option<f32> = None;
    for &t in &track.times_s {
        if !t.is_finite() || t < 0.0 {
            return Err(err("keyframe times must be finite and non-negative"));
        }
        if let Some(p) = prev
            && t <= p
        {
            return Err(err("keyframe times must be strictly increasing"));
        }
        prev = Some(t);
    }
    let expected = track
        .times_s
        .len()
        .checked_mul(track.kind.stride())
        .ok_or(GltfError::IntegerOverflow { field: "animation value count" })?;
    if track.values.len() != expected {
        return Err(err("track values length does not match times_s * stride"));
    }
    if track.values.iter().any(|v| !v.is_finite()) {
        return Err(err("track values must be finite"));
    }
    if track.kind == AnimChannelKind::Rotation {
        for &q in track.values.as_chunks::<4>().0 {
            check_unit_quat(q, clip_name, "rotation keyframe must be unit quaternion")?;
        }
    }
    Ok(())
}

pub(crate) fn check_unit_quat(q: [f32; 4], name: &str, reason: &'static str) -> Result<(), GltfError> {
    if q.iter().any(|c| !c.is_finite()) {
        return Err(GltfError::InvalidAnimation { name: name.to_owned(), reason });
    }
    let sq = f64::from(q[0]) * f64::from(q[0])
        + f64::from(q[1]) * f64::from(q[1])
        + f64::from(q[2]) * f64::from(q[2])
        + f64::from(q[3]) * f64::from(q[3]);
    if (sq.sqrt() - 1.0).abs() > QUAT_NORM_TOL {
        return Err(GltfError::InvalidAnimation { name: name.to_owned(), reason });
    }
    Ok(())
}

pub(crate) fn f64_to_f32_clamped(v: f64) -> f32 {
    f64_to_f32_finite(v).unwrap_or(0.0)
}

#[must_use]
pub(crate) fn zup_to_yup_vec3(v: [f32; 3]) -> [f32; 3] {
    [normalize_f32(v[0]), normalize_f32(v[2]), normalize_f32(-v[1])]
}

#[must_use]
pub(crate) fn zup_to_yup_scale(s: [f32; 3]) -> [f32; 3] {
    [normalize_f32(s[0]), normalize_f32(s[2]), normalize_f32(s[1])]
}

#[must_use]
pub(crate) fn zup_to_yup_quat(q: [f32; 4]) -> [f32; 4] {
    [
        normalize_f32(q[0]),
        normalize_f32(q[2]),
        normalize_f32(-q[1]),
        normalize_f32(q[3]),
    ]
}

#[must_use]
pub(crate) fn convert_track_values_yup(kind: AnimChannelKind, values: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(values.len());
    match kind {
        AnimChannelKind::Translation => {
            for &v in values.as_chunks::<3>().0 {
                out.extend_from_slice(&zup_to_yup_vec3(v));
            }
        }
        AnimChannelKind::Rotation => {
            for &q in values.as_chunks::<4>().0 {
                out.extend_from_slice(&zup_to_yup_quat(q));
            }
        }
        AnimChannelKind::Scale => {
            for &s in values.as_chunks::<3>().0 {
                out.extend_from_slice(&zup_to_yup_scale(s));
            }
        }
    }
    out
}

fn usize_to_f64(val: usize) -> f64 {
    let mut out = 0.0_f64;
    let mut bit = 1.0_f64;
    let mut rem = val;
    while rem > 0 {
        if (rem & 1) == 1 {
            out += bit;
        }
        bit *= 2.0;
        rem >>= 1;
    }
    out
}

fn normalize_axis(axis: [f32; 3]) -> [f64; 3] {
    let x = if axis[0].is_finite() { f64::from(axis[0]) } else { 0.0 };
    let y = if axis[1].is_finite() { f64::from(axis[1]) } else { 0.0 };
    let z = if axis[2].is_finite() { f64::from(axis[2]) } else { 0.0 };
    let len = (x * x + y * y + z * z).sqrt();
    if len > 0.0 && len.is_finite() {
        [x / len, y / len, z / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn norm_quat_f64(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 0.0 && len.is_finite() {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}
