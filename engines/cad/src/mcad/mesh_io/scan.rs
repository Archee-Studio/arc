use std::fmt::Write as _;

use arc_kernel::geom::{Aabb3, TopoId, Vec3};
use arc_kernel::mesh::{validate_watertight, TriMesh, WatertightReport};

use crate::mcad::error::StepError;
use crate::mcad::num::{format_real_plain, parse_finite_f64};

#[derive(Debug, Clone)]
pub struct PlyInspection {
    pub vertex_count: usize,
    pub face_count: usize,
    pub mesh: TriMesh,
    pub bounds: Aabb3,
    pub watertight: WatertightReport,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XyzStats {
    pub point_count: usize,
    pub centroid: Vec3,
    pub bounds: Aabb3,
    pub mean_distance: f64,
    pub std_dev_distance: f64,
    pub outlier_count: usize,
}

pub fn emit_ply_ascii(mesh: &TriMesh) -> Result<String, StepError> {
    mesh.validate_buffers()?;
    if mesh.vertex_count() == 0 || mesh.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry);
    }
    let mut out = String::new();
    writeln!(out, "ply").map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "format ascii 1.0")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "element vertex {}", mesh.vertex_count())
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "property double x")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "property double y")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "property double z")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "element face {}", mesh.triangle_count())
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "property list uchar uint vertex_indices")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    writeln!(out, "end_header")
        .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;

    for vi in 0..mesh.vertex_count() {
        let vi_u32 = u32::try_from(vi)
            .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
        let p = mesh.vertex(vi_u32)?;
        let x = format_real_plain(p.x, "ply.x")?;
        let y = format_real_plain(p.y, "ply.y")?;
        let z = format_real_plain(p.z, "ply.z")?;
        writeln!(out, "{x} {y} {z}")
            .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    }
    for tri in &mesh.indices {
        writeln!(out, "3 {} {} {}", tri[0], tri[1], tri[2])
            .map_err(|err| StepError::MalformedPly { reason: err.to_string() })?;
    }
    Ok(out)
}

pub fn lift_ply_ascii(input: &str) -> Result<PlyInspection, StepError> {
    let mut lines = input.lines();
    let magic = lines
        .next()
        .map(str::trim)
        .ok_or_else(|| StepError::MalformedPly { reason: "empty PLY input".to_owned() })?;
    if magic != "ply" {
        return Err(StepError::MalformedPly { reason: format!("invalid magic '{magic}'") });
    }

    let mut saw_ascii = false;
    let mut saw_end = false;
    let mut vertex_count: Option<usize> = None;
    let mut face_count: Option<usize> = None;
    for raw in &mut lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("comment ") {
            continue;
        }
        if line == "format ascii 1.0" {
            saw_ascii = true;
        } else if let Some(rest) = line.strip_prefix("element vertex ") {
            let n = rest.trim().parse::<usize>().map_err(|err| StepError::MalformedPly {
                reason: format!("invalid vertex count '{rest}': {err}"),
            })?;
            vertex_count = Some(n);
        } else if let Some(rest) = line.strip_prefix("element face ") {
            let n = rest.trim().parse::<usize>().map_err(|err| StepError::MalformedPly {
                reason: format!("invalid face count '{rest}': {err}"),
            })?;
            face_count = Some(n);
        } else if line == "end_header" {
            saw_end = true;
            break;
        } else if line.starts_with("format ") {
            return Err(StepError::MalformedPly { reason: format!("unsupported format '{line}'") });
        }
    }

    if !saw_ascii {
        return Err(StepError::MalformedPly { reason: "missing 'format ascii 1.0'".to_owned() });
    }
    if !saw_end {
        return Err(StepError::MalformedPly { reason: "missing 'end_header'".to_owned() });
    }
    let v_count = vertex_count
        .ok_or_else(|| StepError::MalformedPly { reason: "missing 'element vertex'".to_owned() })?;
    let f_count = face_count
        .ok_or_else(|| StepError::MalformedPly { reason: "missing 'element face'".to_owned() })?;
    if v_count == 0 || f_count == 0 {
        return Err(StepError::EmptyGeometry);
    }
    let _v_u32 = u32::try_from(v_count)
        .map_err(|err| StepError::MalformedPly { reason: format!("vertex count overflow: {err}") })?;
    let _f_u32 = u32::try_from(f_count)
        .map_err(|err| StepError::MalformedPly { reason: format!("face count overflow: {err}") })?;

    let mut mesh = TriMesh::default();
    for vi in 0..v_count {
        let raw = lines
            .next()
            .ok_or_else(|| StepError::MalformedPly { reason: format!("missing vertex {vi}") })?;
        let cols: Vec<&str> = raw.split_whitespace().collect();
        if cols.len() < 3 {
            return Err(StepError::MalformedPly {
                reason: format!("vertex {vi} has {} columns, expected >= 3", cols.len()),
            });
        }
        let x = parse_finite_f64(cols.first().copied().unwrap_or(""), "ply.v.x")?;
        let y = parse_finite_f64(cols.get(1).copied().unwrap_or(""), "ply.v.y")?;
        let z = parse_finite_f64(cols.get(2).copied().unwrap_or(""), "ply.v.z")?;
        let _ = mesh.push_vertex(Vec3::new(x, y, z))?;
    }

    for fi in 0..f_count {
        let raw = lines
            .next()
            .ok_or_else(|| StepError::MalformedPly { reason: format!("missing face {fi}") })?;
        let cols: Vec<&str> = raw.split_whitespace().collect();
        let count_tok = cols.first().copied().unwrap_or("");
        let n_verts = count_tok.parse::<usize>().map_err(|err| StepError::MalformedPly {
            reason: format!("invalid face arity '{count_tok}' at face {fi}: {err}"),
        })?;
        if n_verts < 3 {
            return Err(StepError::MalformedPly {
                reason: format!("face {fi} has {n_verts} vertices, expected >= 3"),
            });
        }
        if cols.len() < n_verts.saturating_add(1) {
            return Err(StepError::MalformedPly {
                reason: format!("face {fi} truncated: expected {n_verts} indices"),
            });
        }
        let mut face_idx = Vec::with_capacity(n_verts);
        for k in 0..n_verts {
            let tok = cols.get(k.saturating_add(1)).copied().unwrap_or("");
            let idx = tok.parse::<u32>().map_err(|err| StepError::MalformedPly {
                reason: format!("invalid face index '{tok}' at face {fi}: {err}"),
            })?;
            face_idx.push(idx);
        }
        let tag = TopoId::derive("arc.ply.lift.0.1.0", "ply.face", &format!("{fi}"))?;
        let i0 = *face_idx.first().ok_or(StepError::EmptyGeometry)?;
        for k in 1..n_verts.saturating_sub(1) {
            let i1 = *face_idx.get(k).ok_or(StepError::EmptyGeometry)?;
            let i2 = *face_idx.get(k.saturating_add(1)).ok_or(StepError::EmptyGeometry)?;
            mesh.push_triangle([i0, i1, i2], tag)?;
        }
    }

    let bounds = mesh.aabb()?;
    let watertight = validate_watertight(&mesh)?;
    Ok(PlyInspection {
        vertex_count: mesh.vertex_count(),
        face_count: mesh.triangle_count(),
        mesh,
        bounds,
        watertight,
    })
}

pub fn emit_xyz(points: &[Vec3]) -> Result<String, StepError> {
    if points.is_empty() {
        return Err(StepError::EmptyGeometry);
    }
    let mut out = String::new();
    for p in points {
        let x = format_real_plain(p.x, "xyz.x")?;
        let y = format_real_plain(p.y, "xyz.y")?;
        let z = format_real_plain(p.z, "xyz.z")?;
        writeln!(out, "{x} {y} {z}")
            .map_err(|err| StepError::MalformedXyz { line: 0, reason: err.to_string() })?;
    }
    Ok(out)
}

pub fn parse_xyz(input: &str, outlier_sigma: f64) -> Result<(Vec<Vec3>, XyzStats), StepError> {
    if !outlier_sigma.is_finite() || outlier_sigma <= 0.0 {
        return Err(StepError::InvalidParameter { name: "outlier_sigma", value: outlier_sigma });
    }
    let mut points = Vec::new();
    for (idx, raw) in input.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            return Err(StepError::MalformedXyz {
                line: line_no,
                reason: format!("expected 3 coordinates, got {}", cols.len()),
            });
        }
        let x = parse_finite_f64(cols.first().copied().unwrap_or(""), "xyz.x")?;
        let y = parse_finite_f64(cols.get(1).copied().unwrap_or(""), "xyz.y")?;
        let z = parse_finite_f64(cols.get(2).copied().unwrap_or(""), "xyz.z")?;
        points.push(Vec3::new(x, y, z));
    }
    if points.is_empty() {
        return Err(StepError::EmptyGeometry);
    }
    let bounds = Aabb3::from_points(&points)?;
    let n_u32 = u32::try_from(points.len())
        .map_err(|err| StepError::MalformedXyz { line: 0, reason: err.to_string() })?;
    let n_f64 = f64::from(n_u32);
    let mut sum = Vec3::ZERO;
    for p in &points {
        sum = sum + *p;
    }
    let centroid = sum.scale(1.0 / n_f64);

    let mut dists = Vec::with_capacity(points.len());
    let mut dist_sum = 0.0_f64;
    for p in &points {
        let d = p.distance(centroid);
        dists.push(d);
        dist_sum += d;
    }
    let mean_distance = dist_sum / n_f64;
    let mut var_sum = 0.0_f64;
    for &d in &dists {
        let delta = d - mean_distance;
        var_sum += delta * delta;
    }
    let std_dev_distance = (var_sum / n_f64).sqrt();
    let threshold = mean_distance + outlier_sigma * std_dev_distance;
    let mut outlier_count = 0_usize;
    for &d in &dists {
        if d > threshold {
            outlier_count = outlier_count.saturating_add(1);
        }
    }

    let stats = XyzStats {
        point_count: points.len(),
        centroid,
        bounds,
        mean_distance,
        std_dev_distance,
        outlier_count,
    };
    Ok((points, stats))
}
