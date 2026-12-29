use std::f64::consts::PI;

use arc_kernel::geom::{BrepArena, EdgeCurve, SolidId, Surface, Vec3};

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
        let take = remaining.len().min(chunk_limit);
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

fn emit_128_surface(
    dir_out: &mut String,
    param_out: &mut String,
    d_seq: &mut usize,
    p_seq: &mut usize,
    origin: Vec3,
    axis: Vec3,
    label: &str,
) -> Result<usize, StepError> {
    let x = format_real_iges(origin.x, "iges.srf.x")?;
    let y = format_real_iges(origin.y, "iges.srf.y")?;
    let z = format_real_iges(origin.z, "iges.srf.z")?;
    let ax = format_real_iges(axis.x, "iges.srf.ax")?;
    let ay = format_real_iges(axis.y, "iges.srf.ay")?;
    let az = format_real_iges(axis.z, "iges.srf.az")?;
    let de_ptr = d_seq
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "iges.dir_seq" })?;
    let data = format!("128,1,1,1,1,0,0,1,0,0,0.,0.,1.,1.,{x},{y},{z},{ax},{ay},{az};");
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
        "1H,,1H;,{}H{name},{}H{name}.igs,{}H{GENERATOR},{}H{GENERATOR},32,38,6,308,15,",
        name.len(),
        name.len().saturating_add(4),
        GENERATOR.len(),
        GENERATOR.len(),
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
    let g_tail = "1.0,2,2HMM,1,0.01,15H20260101.000000,0.0001,1000.0,3Harc,3Harc,11,0;";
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
        let (origin, axis) = match face.surface {
            Surface::Plane { origin, normal, .. } => (origin, normal),
            Surface::Cylinder { origin, axis, .. } => (origin, axis),
            Surface::Cone { base_origin, axis, .. } => (base_origin, axis),
        };
        let ptr = emit_128_surface(&mut dir_out, &mut param_out, &mut d_seq, &mut p_seq, origin, axis, "SRF")?;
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
