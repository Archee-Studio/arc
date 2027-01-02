use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::cam::error::CamError;
use crate::cam::toolpath::{
    COORD_EPS, ContourSliceSpec, MAX_PLAN_STEPS, Move, Operation, PocketSpec, build_z_levels,
};

const STITCH_EPS: f64 = 1e-4;
const SEG_EPS: f64 = 1e-7;

type QuantKey = (i64, i64);

fn quant_key(p: [f64; 2]) -> QuantKey {
    let to_i = |v: f64| -> i64 {
        let scaled = (v / STITCH_EPS).round();
        let clamped = scaled.clamp(-1e15, 1e15);
        format!("{clamped:.0}").parse::<i64>().unwrap_or(0)
    };
    (to_i(p[0]), to_i(p[1]))
}

pub fn slice_mesh_contours_xy(mesh: &TriMesh, z_level: f64) -> Result<Vec<Vec<[f64; 2]>>, CamError> {
    mesh.validate_buffers()?;
    if !z_level.is_finite() {
        return Err(CamError::EmptySlice { z_level });
    }

    let mut raw_segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let mut seen: BTreeSet<(QuantKey, QuantKey)> = BTreeSet::new();

    for ti in 0..mesh.indices.len() {
        let ([a, b, c], _topo) = mesh.triangle(ti)?;
        let Some((mut p0, mut p1)) = intersect_triangle_z(a, b, c, z_level) else {
            continue;
        };
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        if dx.hypot(dy) <= SEG_EPS {
            continue;
        }
        let n = (b - a).cross(c - a);
        if n.x.hypot(n.y) > 1e-12 && (dx * n.y - dy * n.x) > 0.0 {
            core::mem::swap(&mut p0, &mut p1);
        }
        let k0 = quant_key(p0);
        let k1 = quant_key(p1);
        if k0 == k1 {
            continue;
        }
        if seen.remove(&(k1, k0)) {
            continue;
        }
        if seen.insert((k0, k1)) {
            raw_segs.push((p0, p1));
        }
    }

    if raw_segs.is_empty() {
        return Err(CamError::EmptySlice { z_level });
    }

    let loops = stitch_segments(&raw_segs);
    if loops.is_empty() {
        return Err(CamError::EmptySlice { z_level });
    }
    Ok(loops)
}

pub fn slice_mesh_profile_xy(mesh: &TriMesh, z_level: f64) -> Result<Aabb3, CamError> {
    let loops = slice_mesh_contours_xy(mesh, z_level)?;
    let (min_x, min_y, max_x, max_y) = loops.iter().flatten().fold(
        (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        |(lx, ly, hx, hy), p| (lx.min(p[0]), ly.min(p[1]), hx.max(p[0]), hy.max(p[1])),
    );
    if !min_x.is_finite() || !min_y.is_finite() {
        return Err(CamError::EmptySlice { z_level });
    }
    Ok(Aabb3::try_new(Vec3::new(min_x, min_y, z_level), Vec3::new(max_x, max_y, z_level))?)
}

fn intersect_triangle_z(a: Vec3, b: Vec3, c: Vec3, z_level: f64) -> Option<([f64; 2], [f64; 2])> {
    let verts = [a, b, c];
    let dists = [a.z - z_level, b.z - z_level, c.z - z_level];
    let mut on_pts: Vec<[f64; 2]> = Vec::with_capacity(3);
    let mut above = 0_usize;
    let mut below = 0_usize;
    for i in 0..3 {
        let Some(&v) = verts.get(i) else { continue };
        let Some(&d) = dists.get(i) else { continue };
        if d.abs() <= COORD_EPS {
            on_pts.push([v.x, v.y]);
        } else if d > 0.0 {
            above += 1;
        } else {
            below += 1;
        }
    }
    match (on_pts.len(), above, below) {
        (3, _, _) | (0, 3, 0) | (0, 0, 3) | (1, 2, 0) | (1, 0, 2) | (2, 1, 0) => None,
        (2, 0, 1) => {
            let p0 = on_pts.first().copied()?;
            let p1 = on_pts.get(1).copied()?;
            Some((p0, p1))
        }
        (1, 1, 1) => {
            let p0 = on_pts.first().copied()?;
            let edges = [(0_usize, 1_usize), (1, 2), (2, 0)];
            for (i0, i1) in edges {
                let d0 = dists.get(i0).copied()?;
                let d1 = dists.get(i1).copied()?;
                if (d0 > COORD_EPS && d1 < -COORD_EPS) || (d0 < -COORD_EPS && d1 > COORD_EPS) {
                    let v0 = verts.get(i0).copied()?;
                    let v1 = verts.get(i1).copied()?;
                    let t = (z_level - v0.z) / (v1.z - v0.z);
                    let p1 = [v0.x + t * (v1.x - v0.x), v0.y + t * (v1.y - v0.y)];
                    return Some((p0, p1));
                }
            }
            None
        }
        _ => {
            let mut hits: Vec<[f64; 2]> = Vec::with_capacity(2);
            let edges = [(0_usize, 1_usize), (1, 2), (2, 0)];
            for (i0, i1) in edges {
                let d0 = dists.get(i0).copied()?;
                let d1 = dists.get(i1).copied()?;
                if (d0 > COORD_EPS && d1 < -COORD_EPS) || (d0 < -COORD_EPS && d1 > COORD_EPS) {
                    let v0 = verts.get(i0).copied()?;
                    let v1 = verts.get(i1).copied()?;
                    let t = (z_level - v0.z) / (v1.z - v0.z);
                    hits.push([v0.x + t * (v1.x - v0.x), v0.y + t * (v1.y - v0.y)]);
                }
            }
            let p0 = hits.first().copied()?;
            let p1 = hits.get(1).copied()?;
            Some((p0, p1))
        }
    }
}

fn stitch_segments(segs: &[([f64; 2], [f64; 2])]) -> Vec<Vec<[f64; 2]>> {
    let mut outgoing: BTreeMap<QuantKey, Vec<usize>> = BTreeMap::new();
    for (idx, &(p0, _)) in segs.iter().enumerate() {
        outgoing.entry(quant_key(p0)).or_default().push(idx);
    }
    let mut used = vec![false; segs.len()];
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();

    for start_idx in 0..segs.len() {
        if used.get(start_idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = used.get_mut(start_idx) {
            *slot = true;
        }
        let Some(&(s0, s1)) = segs.get(start_idx) else {
            continue;
        };
        let start_key = quant_key(s0);
        let mut chain: Vec<[f64; 2]> = vec![s0];
        let mut curr = s1;
        let mut curr_key = quant_key(curr);
        let mut closed = false;

        for _ in 0..segs.len() {
            if curr_key == start_key {
                closed = true;
                break;
            }
            let next_opt = outgoing.get(&curr_key).and_then(|cands| {
                cands.iter().copied().find(|&ci| !used.get(ci).copied().unwrap_or(true))
            });
            let Some(next_idx) = next_opt else {
                break;
            };
            if let Some(slot) = used.get_mut(next_idx) {
                *slot = true;
            }
            let Some(&(_, n1)) = segs.get(next_idx) else {
                break;
            };
            chain.push(curr);
            curr = n1;
            curr_key = quant_key(curr);
        }

        if closed {
            let simplified = simplify_collinear(&chain);
            if simplified.len() >= 3 && signed_area_2d(&simplified).abs() > 1e-6 {
                loops.push(canonical_loop(simplified));
            }
        }
    }

    loops.sort_by(|a, b| {
        let aa = signed_area_2d(a).abs();
        let ab = signed_area_2d(b).abs();
        ab.total_cmp(&aa).then_with(|| {
            let pa = a.first().copied().unwrap_or([0.0, 0.0]);
            let pb = b.first().copied().unwrap_or([0.0, 0.0]);
            pa[0].total_cmp(&pb[0]).then_with(|| pa[1].total_cmp(&pb[1]))
        })
    });
    loops
}

fn simplify_collinear(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut dedup: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for &p in pts {
        if dedup.last().is_none_or(|prev| (p[0] - prev[0]).hypot(p[1] - prev[1]) > SEG_EPS) {
            dedup.push(p);
        }
    }
    while dedup.len() > 2
        && let (Some(&first), Some(&last)) = (dedup.first(), dedup.last())
        && (first[0] - last[0]).hypot(first[1] - last[1]) <= SEG_EPS
    {
        let _ = dedup.pop();
    }
    let n = dedup.len();
    if n < 3 {
        return dedup;
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = dedup.get((i + n - 1) % n).copied().unwrap_or([0.0, 0.0]);
        let curr = dedup.get(i).copied().unwrap_or([0.0, 0.0]);
        let next = dedup.get((i + 1) % n).copied().unwrap_or([0.0, 0.0]);
        let dx1 = curr[0] - prev[0];
        let dy1 = curr[1] - prev[1];
        let dx2 = next[0] - curr[0];
        let dy2 = next[1] - curr[1];
        let cross = (dx1 * dy2 - dy1 * dx2).abs();
        let scale = dx1.hypot(dy1) * dx2.hypot(dy2);
        if scale > SEG_EPS * SEG_EPS && cross > 1e-6 * scale {
            out.push(curr);
        }
    }
    out
}

fn signed_area_2d(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    let mut sum = 0.0_f64;
    for i in 0..n {
        let a = pts.get(i).copied().unwrap_or([0.0, 0.0]);
        let b = pts.get((i + 1) % n).copied().unwrap_or([0.0, 0.0]);
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn canonical_loop(mut pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut best = 0_usize;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let bp = pts.get(best).copied().unwrap_or([f64::INFINITY, f64::INFINITY]);
        if p[0] < bp[0] - STITCH_EPS || ((p[0] - bp[0]).abs() <= STITCH_EPS && p[1] < bp[1]) {
            best = i;
        }
    }
    pts.rotate_left(best);
    pts
}

fn right_unit_normal(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy);
    if len <= SEG_EPS {
        [0.0, 0.0]
    } else {
        [dy / len, -dx / len]
    }
}

#[derive(Clone, Copy)]
enum CornerStep {
    Point([f64; 2]),
    ArcCorner {
        p_in: [f64; 2],
        p_out: [f64; 2],
        center: [f64; 2],
    },
}

fn build_offset_corner(
    p_curr: [f64; 2],
    n_prev: [f64; 2],
    n_next: [f64; 2],
    offset: f64,
    roll_arcs: bool,
) -> CornerStep {
    if offset <= COORD_EPS {
        return CornerStep::Point(p_curr);
    }
    let turn = n_prev[0] * n_next[1] - n_prev[1] * n_next[0];
    if turn > 1e-4 && roll_arcs {
        let p_in = [p_curr[0] + n_prev[0] * offset, p_curr[1] + n_prev[1] * offset];
        let p_out = [p_curr[0] + n_next[0] * offset, p_curr[1] + n_next[1] * offset];
        return CornerStep::ArcCorner { p_in, p_out, center: p_curr };
    }
    let bx = n_prev[0] + n_next[0];
    let by = n_prev[1] + n_next[1];
    let blen = bx.hypot(by);
    if blen <= SEG_EPS {
        return CornerStep::Point([p_curr[0] + n_next[0] * offset, p_curr[1] + n_next[1] * offset]);
    }
    let ux = bx / blen;
    let uy = by / blen;
    let denom = (ux * n_next[0] + uy * n_next[1]).max(0.25);
    let dist = (offset / denom).min(offset * 2.5);
    CornerStep::Point([p_curr[0] + ux * dist, p_curr[1] + uy * dist])
}

pub fn plan_z_level_contour(
    name: impl Into<String>,
    mesh: &TriMesh,
    spec: ContourSliceSpec,
) -> Result<Operation, CamError> {
    let op_name = name.into();
    let mesh_bounds = mesh.aabb()?;
    if !spec.safe_z.is_finite() || spec.safe_z <= mesh_bounds.max.z {
        return Err(CamError::ClearanceViolation {
            operation: op_name,
            safe_z: spec.safe_z,
            stock_top_z: mesh_bounds.max.z,
        });
    }
    if spec.stepdown_mm > spec.tool.flute_length_mm {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepdown_mm exceeds tool flute length",
        });
    }
    if !spec.stock_offset_mm.is_finite() || spec.stock_offset_mm < 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stock_offset_mm must be finite and >= 0",
        });
    }
    if !spec.corner_radius_mm.is_finite() || spec.corner_radius_mm < 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "corner_radius_mm must be finite and >= 0",
        });
    }

    let z_levels = build_z_levels(spec.z_top, spec.z_bottom, spec.stepdown_mm, &op_name)?;
    let offset = spec.tool.radius_mm() + spec.stock_offset_mm;
    let roll_arcs = spec.corner_radius_mm > COORD_EPS && offset > COORD_EPS;
    let mut moves = Vec::new();

    for z in z_levels {
        let loops = slice_mesh_contours_xy(mesh, z)?;
        for lp in loops {
            let n = lp.len();
            if n < 3 {
                continue;
            }
            let mut normals: Vec<[f64; 2]> = Vec::with_capacity(n);
            for i in 0..n {
                let a = lp.get(i).copied().unwrap_or([0.0, 0.0]);
                let b = lp.get((i + 1) % n).copied().unwrap_or([0.0, 0.0]);
                normals.push(right_unit_normal(a, b));
            }
            let mut steps: Vec<CornerStep> = Vec::with_capacity(n);
            for i in 0..n {
                let p_curr = lp.get(i).copied().unwrap_or([0.0, 0.0]);
                let n_prev = normals.get((i + n - 1) % n).copied().unwrap_or([0.0, 0.0]);
                let n_next = normals.get(i).copied().unwrap_or([0.0, 0.0]);
                steps.push(build_offset_corner(p_curr, n_prev, n_next, offset, roll_arcs));
            }
            let start_pt = match steps.first() {
                Some(CornerStep::Point(p)) => *p,
                Some(CornerStep::ArcCorner { p_out, .. }) => *p_out,
                None => continue,
            };
            moves.push(Move::Rapid { to: Vec3::new(start_pt[0], start_pt[1], spec.safe_z) });
            moves.push(Move::Linear {
                to: Vec3::new(start_pt[0], start_pt[1], z),
                feed_mm_min: spec.params.plunge_feed_mm_min,
            });
            for step in steps.iter().skip(1) {
                match *step {
                    CornerStep::Point(p) => {
                        moves.push(Move::Linear {
                            to: Vec3::new(p[0], p[1], z),
                            feed_mm_min: spec.params.feed_mm_min,
                        });
                    }
                    CornerStep::ArcCorner { p_in, p_out, center } => {
                        moves.push(Move::Linear {
                            to: Vec3::new(p_in[0], p_in[1], z),
                            feed_mm_min: spec.params.feed_mm_min,
                        });
                        moves.push(Move::ArcCcw {
                            to: Vec3::new(p_out[0], p_out[1], z),
                            center_offset_xy: [center[0] - p_in[0], center[1] - p_in[1]],
                            feed_mm_min: spec.params.feed_mm_min,
                        });
                    }
                }
            }
            if let Some(CornerStep::ArcCorner { p_in, p_out, center }) = steps.first().copied() {
                moves.push(Move::Linear {
                    to: Vec3::new(p_in[0], p_in[1], z),
                    feed_mm_min: spec.params.feed_mm_min,
                });
                moves.push(Move::ArcCcw {
                    to: Vec3::new(p_out[0], p_out[1], z),
                    center_offset_xy: [center[0] - p_in[0], center[1] - p_in[1]],
                    feed_mm_min: spec.params.feed_mm_min,
                });
            } else {
                moves.push(Move::Linear {
                    to: Vec3::new(start_pt[0], start_pt[1], z),
                    feed_mm_min: spec.params.feed_mm_min,
                });
            }
            moves.push(Move::Rapid { to: Vec3::new(start_pt[0], start_pt[1], spec.safe_z) });
        }
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}

pub fn plan_rectangular_pocket(name: impl Into<String>, spec: PocketSpec) -> Result<Operation, CamError> {
    let op_name = name.into();
    if !spec.safe_z.is_finite() || spec.safe_z <= spec.z_top {
        return Err(CamError::ClearanceViolation {
            operation: op_name,
            safe_z: spec.safe_z,
            stock_top_z: spec.z_top,
        });
    }
    if !spec.stepover_mm.is_finite()
        || spec.stepover_mm <= 0.0
        || spec.stepover_mm > spec.tool.diameter_mm
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepover_mm must be in (0, tool.diameter_mm]",
        });
    }
    if spec.stepdown_mm > spec.tool.flute_length_mm {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepdown_mm exceeds tool flute length",
        });
    }
    let tool_r = spec.tool.radius_mm();
    let ix0 = spec.bounds.min.x + tool_r;
    let ix1 = spec.bounds.max.x - tool_r;
    let iy0 = spec.bounds.min.y + tool_r;
    let iy1 = spec.bounds.max.y - tool_r;
    if !ix0.is_finite()
        || !ix1.is_finite()
        || !iy0.is_finite()
        || !iy1.is_finite()
        || ix1 < ix0
        || iy1 < iy0
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "pocket is narrower than tool diameter",
        });
    }

    let z_levels = build_z_levels(spec.z_top, spec.z_bottom, spec.stepdown_mm, &op_name)?;
    let cx = 0.5 * (ix0 + ix1);
    let cy = 0.5 * (iy0 + iy1);
    let half_x = 0.5 * (ix1 - ix0);
    let half_y = 0.5 * (iy1 - iy0);
    let max_half = half_x.min(half_y);
    let helix_r = (0.4 * spec.tool.diameter_mm).min(max_half * 0.5);

    let max_ramp_deg = 3.0_f64;
    let mut prev_z = spec.z_top;
    let mut moves = Vec::new();
    for z in z_levels {
        moves.push(Move::Rapid { to: Vec3::new(cx + helix_r, cy, spec.safe_z) });
        if helix_r > COORD_EPS {
            let circ = core::f64::consts::TAU * helix_r;
            let max_dz_per_turn = (circ * max_ramp_deg.to_radians().tan()).max(0.25);
            let dz_total = (prev_z - z).max(0.0);
            let turns_raw = (dz_total / max_dz_per_turn).ceil().clamp(1.0, 20.0);
            let mut cur_z = prev_z;
            let mut remaining = turns_raw;
            while remaining > 0.5 {
                let step = (cur_z - z) / remaining;
                cur_z -= step;
                moves.push(Move::ArcCcw {
                    to: Vec3::new(cx + helix_r, cy, cur_z),
                    center_offset_xy: [-helix_r, 0.0],
                    feed_mm_min: spec.params.plunge_feed_mm_min,
                });
                remaining -= 1.0;
            }
        } else {
            moves.push(Move::Linear {
                to: Vec3::new(cx, cy, z),
                feed_mm_min: spec.params.plunge_feed_mm_min,
            });
        }
        prev_z = z;

        let mut ring_inset = max_half;
        let mut ring_count = 0usize;
        while ring_inset > COORD_EPS {
            if ring_count >= MAX_PLAN_STEPS {
                return Err(CamError::TooManySteps { count: ring_count, limit: MAX_PLAN_STEPS });
            }
            ring_inset = (ring_inset - spec.stepover_mm).max(0.0);
            let rx0 = ix0 + ring_inset;
            let rx1 = ix1 - ring_inset;
            let ry0 = iy0 + ring_inset;
            let ry1 = iy1 - ring_inset;
            moves.push(Move::Linear { to: Vec3::new(rx0, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx1, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx1, ry1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx0, ry1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx0, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            ring_count = ring_count.saturating_add(1);
        }
        moves.push(Move::Linear {
            to: Vec3::new(ix0, iy0, (z + 0.5).min(spec.safe_z)),
            feed_mm_min: spec.params.feed_mm_min,
        });
        moves.push(Move::Rapid { to: Vec3::new(ix0, iy0, spec.safe_z) });
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}
