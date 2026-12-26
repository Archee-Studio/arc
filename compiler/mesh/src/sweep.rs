use arc_solid::{BishopFrame, Point, SweepError, SweepSpec, V3};

use crate::skin::{Skin, caps};
use crate::surface::Surface;

fn to_v3(p: [f64; 3]) -> V3 {
    V3::new(p[0], p[1], p[2])
}

fn transform_point(frame: BishopFrame, uv: [f64; 2], scale: f64, twist: f64) -> V3 {
    let (sin, cos) = twist.sin_cos();
    let u = uv[0].mul_add(cos, -(uv[1] * sin)) * scale;
    let v = uv[0].mul_add(sin, uv[1] * cos) * scale;
    let pos = to_v3(frame.pos);
    let normal = to_v3(frame.normal);
    let binormal = to_v3(frame.binormal);
    pos + normal * u + binormal * v
}

fn add_plane_face(skin: &mut Skin, three: [usize; 3]) {
    let at = |index: usize| skin.points.get(index).copied().unwrap_or_default();
    let [a, b, c] = three.map(at);
    let normal = (b - a).cross(c - a).unit();
    let on = skin.surface(Surface::Plane { at: a, normal });
    skin.face(three, on);
}

#[derive(Clone, Copy)]
enum LoopKind {
    Open,
    Closed,
}

#[derive(Clone, Copy)]
enum Winding {
    Outward,
    Inward,
}

fn arc_fractions(frames: &[BishopFrame], kind: LoopKind) -> Vec<f64> {
    let n = frames.len();
    let mut dists = Vec::with_capacity(n);
    dists.push(0.0);
    let mut acc = 0.0;
    for pair in frames.windows(2) {
        if let [a, b] = pair {
            acc += (to_v3(b.pos) - to_v3(a.pos)).size();
            dists.push(acc);
        }
    }
    if matches!(kind, LoopKind::Closed)
        && let (Some(first), Some(last)) = (frames.first(), frames.last())
    {
        acc += (to_v3(first.pos) - to_v3(last.pos)).size();
    }
    if acc <= 1e-12 {
        return vec![0.0; n];
    }
    dists.into_iter().map(|s| s / acc).collect()
}

fn build_rings(
    skin: &mut Skin,
    frames: &[BishopFrame],
    fracs: &[f64],
    profile: &[[f64; 2]],
    scale_end: f64,
    twist_rad: f64,
) -> Vec<Vec<usize>> {
    let mut rings = Vec::with_capacity(frames.len());
    for (frame, frac) in frames.iter().zip(fracs) {
        let scale = 1.0 + (scale_end - 1.0) * frac;
        let twist = twist_rad * frac;
        let ring = profile
            .iter()
            .map(|uv| skin.add(transform_point(*frame, *uv, scale, twist)))
            .collect();
        rings.push(ring);
    }
    rings
}

fn stitch_wall(skin: &mut Skin, rings: &[Vec<usize>], kind: LoopKind, winding: Winding) {
    let n = rings.len();
    let spans = match kind {
        LoopKind::Closed => n,
        LoopKind::Open => n.saturating_sub(1),
    };
    for span in 0..spans {
        let (Some(here), Some(there)) = (rings.get(span), rings.get((span + 1) % n)) else {
            continue;
        };
        let m = here.len();
        for j in 0..m {
            let j1 = (j + 1) % m;
            let (Some(&a), Some(&b), Some(&c), Some(&d)) =
                (here.get(j), here.get(j1), there.get(j1), there.get(j))
            else {
                continue;
            };
            match winding {
                Winding::Inward => {
                    add_plane_face(skin, [a, c, b]);
                    add_plane_face(skin, [a, d, c]);
                }
                Winding::Outward => {
                    add_plane_face(skin, [a, b, c]);
                    add_plane_face(skin, [a, c, d]);
                }
            }
        }
    }
}

fn cap_solid_ends(skin: &mut Skin, rings: &[Vec<usize>], profile: &[[f64; 2]]) {
    let (Some(first), Some(last)) = (rings.first(), rings.last()) else {
        return;
    };
    let pts_2d: Vec<Point> = profile.iter().map(|p| (p[0], p[1])).collect();
    let tris = caps(&pts_2d);
    let pick = |ring: &[usize], index: usize| ring.get(index).copied().unwrap_or(0);
    for [a, b, c] in tris {
        add_plane_face(skin, [pick(first, a), pick(first, c), pick(first, b)]);
        add_plane_face(skin, [pick(last, a), pick(last, b), pick(last, c)]);
    }
}

fn cap_annular_ends(skin: &mut Skin, outer: &[Vec<usize>], inner: &[Vec<usize>]) {
    let (Some(o_start), Some(o_end), Some(i_start), Some(i_end)) =
        (outer.first(), outer.last(), inner.first(), inner.last())
    else {
        return;
    };
    let m = o_start.len();
    for j in 0..m {
        let j1 = (j + 1) % m;
        if let (Some(&o0), Some(&o1), Some(&i0), Some(&i1)) = (
            o_start.get(j),
            o_start.get(j1),
            i_start.get(j),
            i_start.get(j1),
        ) {
            add_plane_face(skin, [o0, i1, o1]);
            add_plane_face(skin, [o0, i0, i1]);
        }
        if let (Some(&o0), Some(&o1), Some(&i0), Some(&i1)) =
            (o_end.get(j), o_end.get(j1), i_end.get(j), i_end.get(j1))
        {
            add_plane_face(skin, [o0, o1, i1]);
            add_plane_face(skin, [o0, i1, i0]);
        }
    }
}

pub fn sweep_skin(spec: &SweepSpec, chord_tol: f64) -> Result<Skin, SweepError> {
    if !spec.scale_end.is_finite() || spec.scale_end <= 0.0 {
        return Err(SweepError::InvalidScale);
    }
    if !spec.twist_rad.is_finite() {
        return Err(SweepError::InvalidTwist);
    }
    let base_radius = spec.profile.max_radius()?;
    let profile_radius = base_radius * 1.0_f64.max(spec.scale_end);
    let frames = spec.spine.bishop_frames(chord_tol)?;
    if let Some(bend_radius) = spec.spine.min_bend_radius(chord_tol)
        && bend_radius <= profile_radius
    {
        return Err(SweepError::SelfIntersectingBend {
            bend_radius,
            profile_radius,
        });
    }
    let loops = spec.profile.loops()?;
    let kind = if spec.spine.closed {
        LoopKind::Closed
    } else {
        LoopKind::Open
    };
    let fracs = arc_fractions(&frames, kind);
    let mut out = Skin::default();
    let outer_rings = build_rings(
        &mut out,
        &frames,
        &fracs,
        &loops.outer,
        spec.scale_end,
        spec.twist_rad,
    );
    stitch_wall(&mut out, &outer_rings, kind, Winding::Outward);
    if let Some(inner_pts) = loops.inner {
        let inner_rings = build_rings(
            &mut out,
            &frames,
            &fracs,
            &inner_pts,
            spec.scale_end,
            spec.twist_rad,
        );
        stitch_wall(&mut out, &inner_rings, kind, Winding::Inward);
        if matches!(kind, LoopKind::Open) {
            cap_annular_ends(&mut out, &outer_rings, &inner_rings);
        }
    } else if matches!(kind, LoopKind::Open) {
        cap_solid_ends(&mut out, &outer_rings, &loops.outer);
    }
    Ok(out)
}
