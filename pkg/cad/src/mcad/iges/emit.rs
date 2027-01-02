use std::f64::consts::PI;

use arc_kernel::geom::{BrepArena, EdgeCurve, FacePatch, SolidId, Surface, Vec3};

use crate::mcad::error::StepError;
use crate::mcad::num::format_real_iges;
use crate::mcad::GENERATOR;

fn push_iges_line(out: &mut String, payload: &str, section: char, seq: usize) -> Result<(), StepError> {
    if payload.len() > 72 || !payload.is_ascii() || payload.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(StepError::MalformedIges {
            line: seq,
            reason: format!("payload length {} exceeds 72 or contains non-printable/non-ASCII", payload.len()),
        });
    }
    if seq == 0 || seq > 9_999_999 {
        return Err(StepError::IntegerOverflow { context: "iges.sequence" });
    }
    let line = format!("{payload:<72}{section}{seq:>7}\n");
    if line.len() != 81 {
        return Err(StepError::MalformedIges {
            line: seq,
            reason: format!("record width {} != 80", line.len().saturating_sub(1)),
        });
    }
    out.push_str(&line);
    Ok(())
}

fn push_param_records(
    param_out: &mut String,
    p_seq: &mut usize,
    de_pointer: usize,
    data: &str,
) -> Result<(usize, usize), StepError> {
    let start_seq = p_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.param_seq" })?;
    let mut remaining = data;
    let mut lines = 0_usize;
    let chunk_limit = 64_usize;
    while !remaining.is_empty() || lines == 0 {
        let take = if remaining.len() <= chunk_limit {
            remaining.len()
        } else {
            let head = remaining.get(..chunk_limit).ok_or(StepError::MalformedIges {
                line: *p_seq,
                reason: "bad chunk slice".to_owned(),
            })?;
            head.rfind(',').map_or(chunk_limit, |idx| idx.saturating_add(1))
        };
        let chunk = remaining
            .get(..take)
            .ok_or(StepError::MalformedIges { line: *p_seq, reason: "bad chunk slice".to_owned() })?;
        remaining = remaining
            .get(take..)
            .ok_or(StepError::MalformedIges { line: *p_seq, reason: "bad rest slice".to_owned() })?;
        *p_seq = p_seq
            .checked_add(1)
            .ok_or(StepError::IntegerOverflow { context: "iges.param_seq" })?;
        let payload = format!("{chunk:<64}{de_pointer:>8}");
        push_iges_line(param_out, &payload, 'P', *p_seq)?;
        lines = lines.saturating_add(1);
    }
    Ok((start_seq, lines))
}

fn push_directory_entry(
    dir_out: &mut String,
    d_seq: &mut usize,
    entity_type: u32,
    param_start: usize,
    param_lines: usize,
    form: u32,
    label: &str,
) -> Result<usize, StepError> {
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let line1 = format!(
        "{entity_type:>8}{param_start:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}",
        0, 0, 0, 0, 0, 0, "00000000"
    );
    *d_seq = de_ptr;
    push_iges_line(dir_out, &line1, 'D', *d_seq)?;
    let short_label = label.get(..label.len().min(8)).unwrap_or(label);
    let line2 = format!(
        "{entity_type:>8}{:>8}{:>8}{param_lines:>8}{form:>8}{:>8}{:>8}{short_label:>8}{:>8}",
        0, 0, 0, 0, 0
    );
    *d_seq = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    push_iges_line(dir_out, &line2, 'D', *d_seq)?;
    Ok(de_ptr)
}

fn emit_116_point(
    dir_out: &mut String,
    param_out: &mut String,
    d_seq: &mut usize,
    p_seq: &mut usize,
    p: Vec3,
    label: &str,
) -> Result<usize, StepError> {
    let x = format_real_iges(p.x, "iges.pt.x")?;
    let y = format_real_iges(p.y, "iges.pt.y")?;
    let z = format_real_iges(p.z, "iges.pt.z")?;
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let data = format!("116,{x},{y},{z},0;");
    let (p_start, p_lines) = push_param_records(param_out, p_seq, de_ptr, &data)?;
    push_directory_entry(dir_out, d_seq, 116, p_start, p_lines, 0, label)
}

fn emit_110_line(
    dir_out: &mut String,
    param_out: &mut String,
    d_seq: &mut usize,
    p_seq: &mut usize,
    a: Vec3,
    b: Vec3,
    label: &str,
) -> Result<usize, StepError> {
    let coords = [
        format_real_iges(a.x, "iges.ln.x1")?,
        format_real_iges(a.y, "iges.ln.y1")?,
        format_real_iges(a.z, "iges.ln.z1")?,
        format_real_iges(b.x, "iges.ln.x2")?,
        format_real_iges(b.y, "iges.ln.y2")?,
        format_real_iges(b.z, "iges.ln.z2")?,
    ];
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let data = format!(
        "110,{},{},{},{},{},{};",
        coords[0], coords[1], coords[2], coords[3], coords[4], coords[5]
    );
    let (p_start, p_lines) = push_param_records(param_out, p_seq, de_ptr, &data)?;
    push_directory_entry(dir_out, d_seq, 110, p_start, p_lines, 0, label)
}

struct NurbsSurface128 {
    k1: usize,
    k2: usize,
    m1: usize,
    m2: usize,
    closed_u: bool,
    polynomial: bool,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    weights: Vec<f64>,
    cps: Vec<Vec3>,
}

fn nurbs_plane(origin: Vec3, u_axis: Vec3, v_axis: Vec3, patch: FacePatch) -> NurbsSurface128 {
    let (u_min, u_max, v_min, v_max) = match patch {
        FacePatch::Rect { u_min, u_max, v_min, v_max } => (u_min, u_max, v_min, v_max),
        FacePatch::Disk { radius, .. } => (-radius, radius, -radius, radius),
        FacePatch::Annulus { outer_radius, .. } => (-outer_radius, outer_radius, -outer_radius, outer_radius),
        FacePatch::Band { z_min, z_max, .. } => (-1.0, 1.0, z_min, z_max),
    };
    let p = |u: f64, v: f64| origin + u_axis.scale(u) + v_axis.scale(v);
    NurbsSurface128 {
        k1: 1,
        k2: 1,
        m1: 1,
        m2: 1,
        closed_u: false,
        polynomial: true,
        knots_u: vec![0.0, 0.0, 1.0, 1.0],
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        weights: vec![1.0, 1.0, 1.0, 1.0],
        cps: vec![p(u_min, v_min), p(u_max, v_min), p(u_min, v_max), p(u_max, v_max)],
    }
}

fn nurbs_ruled_revolved(
    origin: Vec3,
    axis: Vec3,
    radii: (f64, f64),
    z_span: (f64, f64),
    theta: (f64, f64),
    outward: bool,
) -> Result<NurbsSurface128, StepError> {
    let (r0, r1) = radii;
    let (z_min, z_max) = z_span;
    let (theta_start, theta_end) = theta;
    let (u_axis, v_axis) = Vec3::orthonormal_basis(axis)?;
    let raw_sweep = theta_end - theta_start;
    let is_full = raw_sweep.abs() < 1e-9 || raw_sweep.abs() >= 2.0 * PI - 1e-9;
    let (t0, sweep, n_arcs) = if is_full {
        (theta_start, 2.0 * PI, 4_usize)
    } else {
        let mut n = 1_usize;
        while n < 4 && raw_sweep.abs() / f64::from(u32::try_from(n).unwrap_or(1)) > PI * 0.5 + 1e-9 {
            n = n.saturating_add(1);
        }
        (theta_start, raw_sweep, n)
    };
    let n_f = f64::from(u32::try_from(n_arcs).unwrap_or(1));
    let dtheta = sweep / n_f;
    let half = dtheta * 0.5;
    let wm = half.cos();
    let k1 = n_arcs.saturating_mul(2);
    let mut ring_dirs = Vec::with_capacity(k1.saturating_add(1));
    let mut ring_w = Vec::with_capacity(k1.saturating_add(1));
    for i in 0..n_arcs {
        let a0 = t0 + f64::from(u32::try_from(i).unwrap_or(0)) * dtheta;
        let am = a0 + half;
        ring_dirs.push(u_axis.scale(a0.cos()) + v_axis.scale(a0.sin()));
        ring_w.push(1.0);
        ring_dirs.push(u_axis.scale(am.cos() / wm) + v_axis.scale(am.sin() / wm));
        ring_w.push(wm);
    }
    let a_end = t0 + sweep;
    ring_dirs.push(u_axis.scale(a_end.cos()) + v_axis.scale(a_end.sin()));
    ring_w.push(1.0);
    if !outward {
        ring_dirs.reverse();
        ring_w.reverse();
    }

    let mut knots_u = Vec::with_capacity(k1.saturating_add(4));
    knots_u.extend([0.0, 0.0, 0.0]);
    for i in 1..n_arcs {
        let kv = f64::from(u32::try_from(i).unwrap_or(1)) / n_f;
        knots_u.push(kv);
        knots_u.push(kv);
    }
    knots_u.extend([1.0, 1.0, 1.0]);

    let mut weights = Vec::with_capacity(ring_w.len().saturating_mul(2));
    weights.extend_from_slice(&ring_w);
    weights.extend_from_slice(&ring_w);
    let mut cps = Vec::with_capacity(ring_dirs.len().saturating_mul(2));
    let c0 = origin + axis.scale(z_min);
    let c1 = origin + axis.scale(z_max);
    for &d in &ring_dirs {
        cps.push(c0 + d.scale(r0));
    }
    for &d in &ring_dirs {
        cps.push(c1 + d.scale(r1));
    }
    Ok(NurbsSurface128 {
        k1,
        k2: 1,
        m1: 2,
        m2: 1,
        closed_u: is_full,
        polynomial: false,
        knots_u,
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        weights,
        cps,
    })
}

fn surface_to_nurbs_128(surface: Surface, patch: FacePatch) -> Result<NurbsSurface128, StepError> {
    match surface {
        Surface::Plane { origin, u_axis, v_axis, .. } => Ok(nurbs_plane(origin, u_axis, v_axis, patch)),
        Surface::Cylinder { origin, axis, radius, outward } => {
            let (z_min, z_max, ts, te) = match patch {
                FacePatch::Band { z_min, z_max, theta_start, theta_end } => {
                    (z_min, z_max, theta_start, theta_end)
                }
                _ => {
                    return Err(StepError::MalformedIges {
                        line: 0,
                        reason: "cylinder face requires band patch".to_owned(),
                    });
                }
            };
            nurbs_ruled_revolved(origin, axis, (radius, radius), (z_min, z_max), (ts, te), outward)
        }
        Surface::Cone { base_origin, axis, base_radius, top_radius, height, outward } => {
            let (z_min, z_max, ts, te) = match patch {
                FacePatch::Band { z_min, z_max, theta_start, theta_end } => {
                    (z_min, z_max, theta_start, theta_end)
                }
                _ => {
                    return Err(StepError::MalformedIges {
                        line: 0,
                        reason: "cone face requires band patch".to_owned(),
                    });
                }
            };
            let r0 = base_radius + (top_radius - base_radius) * (z_min / height);
            let r1 = base_radius + (top_radius - base_radius) * (z_max / height);
            nurbs_ruled_revolved(base_origin, axis, (r0, r1), (z_min, z_max), (ts, te), outward)
        }
    }
}

fn emit_128_surface(
    dir_out: &mut String,
    param_out: &mut String,
    d_seq: &mut usize,
    p_seq: &mut usize,
    srf: &NurbsSurface128,
    label: &str,
) -> Result<usize, StepError> {
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let prop1 = u8::from(srf.closed_u);
    let prop3 = u8::from(srf.polynomial);
    let mut data = format!(
        "128,{},{},{},{},{prop1},0,{prop3},0,0",
        srf.k1, srf.k2, srf.m1, srf.m2
    );
    for &k in &srf.knots_u {
        data.push(',');
        data.push_str(&format_real_iges(k, "iges.srf.ku")?);
    }
    for &k in &srf.knots_v {
        data.push(',');
        data.push_str(&format_real_iges(k, "iges.srf.kv")?);
    }
    for &w in &srf.weights {
        data.push(',');
        data.push_str(&format_real_iges(w, "iges.srf.w")?);
    }
    for &p in &srf.cps {
        data.push(',');
        data.push_str(&format_real_iges(p.x, "iges.srf.x")?);
        data.push(',');
        data.push_str(&format_real_iges(p.y, "iges.srf.y")?);
        data.push(',');
        data.push_str(&format_real_iges(p.z, "iges.srf.z")?);
    }
    data.push_str(",0.0,1.0,0.0,1.0;");
    let (p_start, p_lines) = push_param_records(param_out, p_seq, de_ptr, &data)?;
    push_directory_entry(dir_out, d_seq, 128, p_start, p_lines, 0, label)
}

fn emit_402_group(
    dir_out: &mut String,
    param_out: &mut String,
    d_seq: &mut usize,
    p_seq: &mut usize,
    members: &[usize],
    label: &str,
) -> Result<usize, StepError> {
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let mut data = format!("402,{}", members.len());
    for m in members {
        data.push(',');
        data.push_str(&m.to_string());
    }
    data.push(';');
    let (p_start, p_lines) = push_param_records(param_out, p_seq, de_ptr, &data)?;
    push_directory_entry(dir_out, d_seq, 402, p_start, p_lines, 7, label)
}

pub fn emit_iges(name: &str, arena: &BrepArena, solid_id: SolidId) -> Result<String, StepError> {
    if name.trim().is_empty() || !name.is_ascii() {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: "name must be non-empty ASCII".to_owned(),
        });
    }
    let solid = arena.solid(solid_id)?;
    let faces = arena.active_faces(solid_id)?;

    let mut start_out = String::new();
    let start_full = format!("Arc IGES 5.3 export by {GENERATOR} for {name}");
    let start_line = start_full.get(..start_full.len().min(72)).unwrap_or(start_full.as_str());
    push_iges_line(&mut start_out, start_line, 'S', 1)?;
    let s_count = 1_usize;

    let mut global_out = String::new();
    let g_line = format!(
        "1H,,1H;,{}H{name},{}H{name}.igs,{}H{GENERATOR},{}H{GENERATOR},32,38,6,308,15,{}H{name},",
        name.len(),
        name.len().saturating_add(4),
        GENERATOR.len(),
        GENERATOR.len(),
        name.len(),
    );
    let g_lines = if g_line.len() <= 72 {
        push_iges_line(&mut global_out, &g_line, 'G', 1)?;
        1_usize
    } else {
        let mut rem = g_line.as_str();
        let mut seq = 0_usize;
        while !rem.is_empty() {
            let take = rem.len().min(72);
            let chunk = rem.get(..take).unwrap_or(rem);
            rem = rem.get(take..).unwrap_or("");
            seq = seq.saturating_add(1);
            push_iges_line(&mut global_out, chunk, 'G', seq)?;
        }
        seq
    };
    let g_tail = "1.0,6,1HM,1,0.01,15H20260101.000000,0.0001,1000.0,3Harc,3Harc,11,0;";
    let g_count = g_lines.saturating_add(1);
    push_iges_line(&mut global_out, g_tail, 'G', g_count)?;

    let mut dir_out = String::new();
    let mut param_out = String::new();
    let mut d_seq = 0_usize;
    let mut p_seq = 0_usize;
    let mut group_members = Vec::new();

    for (idx, corner) in solid.aabb.corners().iter().copied().enumerate() {
        let ptr = emit_116_point(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, corner, &format!("PT{idx}"))?;
        group_members.push(ptr);
    }

    let mut seen_edges = Vec::new();
    for face in &faces {
        for &eid in &face.boundary_edges {
            if !seen_edges.contains(&eid) {
                seen_edges.push(eid);
            }
        }
        let srf = surface_to_nurbs_128(face.surface, face.patch)?;
        let ptr = emit_128_surface(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, &srf, "SRF")?;
        group_members.push(ptr);
    }

    for eid in seen_edges {
        let edge = arena.edge(eid)?;
        match edge.curve {
            EdgeCurve::Line => {
                let a = arena.vertex(edge.start)?.position;
                let b = arena.vertex(edge.end)?.position;
                let ptr = emit_110_line(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, a, b, "LIN")?;
                group_members.push(ptr);
            }
            EdgeCurve::CircleArc { center, axis, radius, theta_start, theta_end } => {
                let (u, v) = Vec3::orthonormal_basis(axis)?;
                let sweep = theta_end - theta_start;
                let mid = if sweep.abs() < 1e-9 || sweep.abs() >= 2.0 * PI - 1e-9 {
                    theta_start + PI
                } else {
                    0.5 * (theta_start + theta_end)
                };
                let p0 = center + u.scale(radius * theta_start.cos()) + v.scale(radius * theta_start.sin());
                let p1 = center + u.scale(radius * mid.cos()) + v.scale(radius * mid.sin());
                let ptr = emit_110_line(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, p0, p1, "ARC")?;
                group_members.push(ptr);
            }
        }
    }

    let _grp_ptr = emit_402_group(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, &group_members, "GRP")?;

    let mut term_out = String::new();
    let t_payload = format!("S{s_count:>7}G{g_count:>7}D{d_seq:>7}P{p_seq:>7}");
    push_iges_line(&mut term_out, &t_payload, 'T', 1)?;

    let mut full = String::with_capacity(
        start_out.len() + global_out.len() + dir_out.len() + param_out.len() + term_out.len(),
    );
    full.push_str(&start_out);
    full.push_str(&global_out);
    full.push_str(&dir_out);
    full.push_str(&param_out);
    full.push_str(&term_out);
    Ok(full)
}
