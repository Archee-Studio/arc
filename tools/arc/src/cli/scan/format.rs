use std::fmt::Write as _;
use std::path::Path;

use arc_scan::{
    DeviationReport, HoleReport, MeshHealth, RayHit, ScanAxis, ScanCloud, SliceReport, Triangle,
    parse_scan_file,
};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct ProbePayload {
    pub(super) file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) slice: Option<SliceReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ray: Option<Vec<RayHit>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) planes: Option<Vec<arc_scan::DetectedPlane>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) holes: Option<HoleReport>,
}

pub(super) fn parse_axis(raw: &str) -> Result<ScanAxis, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x" => Ok(ScanAxis::X),
        "y" => Ok(ScanAxis::Y),
        "z" => Ok(ScanAxis::Z),
        other => Err(format!("invalid axis `{other}` (expected x, y, or z)\n")),
    }
}

pub(super) fn parse_slice_spec(raw: &str) -> Result<(ScanAxis, f64), String> {
    let (ax_str, val_str) = raw
        .split_once('=')
        .ok_or_else(|| format!("invalid --slice `{raw}` (expected AXIS=MM, e.g. z=10)\n"))?;
    let axis = parse_axis(ax_str)?;
    let coord: f64 = val_str
        .trim()
        .parse()
        .map_err(|err| format!("invalid --slice coordinate `{val_str}`: {err}\n"))?;
    Ok((axis, coord))
}

fn parse_vec3_csv(raw: &str, label: &str) -> Result<[f64; 3], String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    let (Some(&sx), Some(&sy), Some(&sz)) = (parts.first(), parts.get(1), parts.get(2)) else {
        return Err(format!("invalid {label} `{raw}` (expected x,y,z)\n"));
    };
    let x: f64 = sx
        .parse()
        .map_err(|err| format!("invalid {label} x `{sx}`: {err}\n"))?;
    let y: f64 = sy
        .parse()
        .map_err(|err| format!("invalid {label} y `{sy}`: {err}\n"))?;
    let z: f64 = sz
        .parse()
        .map_err(|err| format!("invalid {label} z `{sz}`: {err}\n"))?;
    Ok([x, y, z])
}

pub(super) fn parse_ray_spec(raw: &str) -> Result<([f64; 3], [f64; 3]), String> {
    let (orig_str, dir_str) = raw.split_once(':').ok_or_else(|| {
        format!("invalid --ray `{raw}` (expected OX,OY,OZ:DX,DY,DZ, e.g. 0,0,0:0,0,1)\n")
    })?;
    Ok((
        parse_vec3_csv(orig_str, "ray origin")?,
        parse_vec3_csv(dir_str, "ray direction")?,
    ))
}

pub(super) fn load_mesh_tris(file: &str) -> Result<Vec<Triangle>, String> {
    let (_fmt, cloud) =
        parse_scan_file(Path::new(file)).map_err(|err| format!("{file}: {err}\n"))?;
    match cloud {
        ScanCloud::Mesh(tris) => Ok(tris),
        ScanCloud::Points(_) => Err(format!(
            "{file}: operation requires a triangle mesh (.stl, .obj, or mesh .ply)\n"
        )),
    }
}

pub(super) fn format_probe_text(payload: &ProbePayload) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "probe: {}", payload.file);
    if let Some(sl) = &payload.slice {
        let _w = writeln!(
            out,
            "slice {}={:.2} mm: {} loops, u=[{:.2}, {:.2}], v=[{:.2}, {:.2}], area={:.2} mm^2",
            sl.axis.as_str(),
            sl.coord_mm,
            sl.loop_count,
            sl.u_bounds[0],
            sl.u_bounds[1],
            sl.v_bounds[0],
            sl.v_bounds[1],
            sl.area_mm2
        );
        if let Some(c) = sl.outer_circle {
            let _w = writeln!(
                out,
                "  outer circle: center=({:.2}, {:.2}), d={:.2} mm, circularity={:.3}",
                c.cx, c.cy, c.diameter_mm, c.circularity
            );
        }
        if let Some(c) = sl.inner_circle {
            let _w = writeln!(
                out,
                "  inner circle: center=({:.2}, {:.2}), d={:.2} mm, circularity={:.3}",
                c.cx, c.cy, c.diameter_mm, c.circularity
            );
        }
    }
    if let Some(hits) = &payload.ray {
        let _w = writeln!(out, "ray hits: {}", hits.len());
        for (i, hit) in hits.iter().enumerate() {
            let _w = writeln!(
                out,
                "  {}. t={:.3} mm at ({:.2}, {:.2}, {:.2}) tri#{}",
                i + 1,
                hit.distance_mm,
                hit.point[0],
                hit.point[1],
                hit.point[2],
                hit.triangle_index
            );
        }
        if let (Some(a), Some(b)) = (hits.first(), hits.get(1)) {
            let _w = writeln!(
                out,
                "  wall thickness (hit2 - hit1): {:.3} mm",
                b.distance_mm - a.distance_mm
            );
        }
    }
    if let Some(planes) = &payload.planes {
        let _w = writeln!(out, "planes: {} dominant faces", planes.len());
        for (i, pl) in planes.iter().enumerate().take(8) {
            let _w = writeln!(
                out,
                "  #{}: n=({:.2}, {:.2}, {:.2}), d={:.2} mm, area={:.2} mm^2 ({} tris)",
                i,
                pl.normal[0],
                pl.normal[1],
                pl.normal[2],
                pl.offset_mm,
                pl.area_mm2,
                pl.triangle_count
            );
        }
    }
    if let Some(hr) = &payload.holes {
        let _w = writeln!(
            out,
            "holes along {} axis: {} holes, {} patterns, {} counterbores",
            hr.axis.as_str(),
            hr.holes.len(),
            hr.patterns.len(),
            hr.counterbores.len()
        );
        for (i, h) in hr.holes.iter().enumerate() {
            let _w = writeln!(
                out,
                "  #{}: center=({:.2}, {:.2}) mm, d={:.2} mm",
                i + 1,
                h.x_mm,
                h.y_mm,
                h.diameter_mm
            );
        }
    }
    out
}

pub(super) fn format_diff_text(rep: &DeviationReport, svg_path: Option<&str>) -> String {
    let mut out = String::new();
    let status = if rep.passed { "pass" } else { "fail" };
    let _w = writeln!(
        out,
        "deviation ({status}): rms={:.3} mm, p50={:.3} mm, p95={:.3} mm, p99={:.3} mm, max={:.3} mm",
        rep.rms_mm, rep.p50_mm, rep.p95_mm, rep.p99_mm, rep.max_mm
    );
    let _w = writeln!(
        out,
        "within {:.2} mm: {:.1}% ({} samples)",
        rep.tol_mm, rep.within_tol_pct, rep.sample_count
    );
    if let Some(path) = svg_path {
        let _w = writeln!(out, "heatmap: {path}");
    }
    out
}

pub(super) fn format_health_text(file: &str, h: &MeshHealth) -> String {
    let mut out = String::new();
    let state = if h.watertight {
        "watertight"
    } else {
        "open/non-manifold"
    };
    let _w = writeln!(
        out,
        "health ({file}): {state}, {} triangles, {} shells",
        h.triangle_count, h.connected_shells
    );
    let _w = writeln!(
        out,
        "edges: {} open boundary, {} non-manifold, {} degenerate triangles",
        h.open_boundary_edges, h.non_manifold_edges, h.degenerate_triangles
    );
    for (idx, b) in h.shell_bounds.iter().enumerate() {
        let sz = b.size();
        let _w = writeln!(
            out,
            "  shell {}: {:.2} x {:.2} x {:.2} mm",
            idx + 1,
            sz[0],
            sz[1],
            sz[2]
        );
    }
    out
}
