use std::fmt::Write as _;

use arc_cad::mcad::{
    GltfDocument, StepReadResult, UsdDocument, looks_usda, looks_usdc, read_gltf_with_resolver,
    read_step, read_usd,
};
use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::{TriMesh, validate_watertight};
use arc_sys::format::ending;
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::read_bytes;
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, revision_of, toon_kv};

const DEGEN_AREA2_EPS: f64 = 1e-18;

#[must_use]
pub fn is_asset_path(path: &str) -> bool {
    matches!(
        ending(path).to_ascii_lowercase().as_str(),
        "glb" | "gltf" | "step" | "stp" | "p21" | "usd" | "usda" | "usdc"
    )
}

#[must_use]
pub fn is_gltf_path(path: &str) -> bool {
    matches!(ending(path).to_ascii_lowercase().as_str(), "glb" | "gltf")
}

pub(crate) fn is_usd_path(path: &str) -> bool {
    matches!(
        ending(path).to_ascii_lowercase().as_str(),
        "usd" | "usda" | "usdc"
    )
}

pub(crate) fn is_step_path(path: &str) -> bool {
    matches!(ending(path).to_ascii_lowercase().as_str(), "step" | "stp" | "p21")
}

fn parent_dir_rel(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => ".",
    }
}

fn normalize_rel_join(base_dir: &str, rel_uri: &str) -> Result<String, String> {
    if rel_uri.starts_with('/') || rel_uri.starts_with('\\') {
        return Err(format!("absolute buffer uri rejected: `{rel_uri}`"));
    }
    let combined = if base_dir == "." || base_dir.is_empty() {
        rel_uri.to_owned()
    } else {
        format!("{base_dir}/{rel_uri}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in combined.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("buffer uri escapes workspace: `{rel_uri}`"));
                }
            }
            name => parts.push(name),
        }
    }
    Ok(parts.join("/"))
}

pub(crate) fn load_gltf(fs: &dyn Fs, file: &str, bytes: &[u8]) -> Result<GltfDocument, DriveError> {
    let base_dir = parent_dir_rel(file);
    read_gltf_with_resolver(bytes, &|uri| {
        let rel = normalize_rel_join(base_dir, uri)?;
        fs.read(&rel).map_err(|err| err.to_string())
    })
    .map_err(|err| DriveError::Refused(format!("{file}: {err}")))
}

pub(crate) fn load_step(file: &str, bytes: &[u8]) -> Result<StepReadResult, DriveError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|err| DriveError::Io(format!("invalid UTF-8 in `{file}`: {err}")))?;
    read_step(text).map_err(|err| DriveError::Refused(format!("{file}: {err}")))
}

pub(crate) fn load_usd(file: &str, bytes: &[u8]) -> Result<UsdDocument, DriveError> {
    read_usd(bytes).map_err(|err| DriveError::Refused(format!("{file}: {err}")))
}

fn bbox_json(bounds: Option<Aabb3>) -> String {
    match bounds {
        Some(bb) => format!(
            "{{\"min\":[{:.6},{:.6},{:.6}],\"max\":[{:.6},{:.6},{:.6}]}}",
            bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z
        ),
        None => "null".to_owned(),
    }
}

fn bbox_text(bounds: Option<Aabb3>) -> String {
    match bounds {
        Some(bb) => format!(
            "min=({:.4},{:.4},{:.4}) max=({:.4},{:.4},{:.4})",
            bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z
        ),
        None => "none".to_owned(),
    }
}

fn count_degenerate_tris(mesh: &TriMesh) -> usize {
    let mut bad = 0_usize;
    for ti in 0..mesh.triangle_count() {
        let Ok(([a, b, c], _)) = mesh.triangle(ti) else {
            bad = bad.saturating_add(1);
            continue;
        };
        let Some(&tri) = mesh.indices.get(ti) else {
            bad = bad.saturating_add(1);
            continue;
        };
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
            bad = bad.saturating_add(1);
            continue;
        }
        let area2 = (b - a).cross(c - a).norm();
        if !area2.is_finite() || area2 <= DEGEN_AREA2_EPS {
            bad = bad.saturating_add(1);
        }
    }
    bad
}

struct MeshStats {
    open_edges: usize,
    non_manifold_edges: usize,
    inconsistent_edges: usize,
    degenerate_tris: usize,
    triangles: usize,
    vertices: usize,
    volume: f64,
    bounds: Option<Aabb3>,
}

fn check_meshes<'a>(meshes: impl Iterator<Item = &'a TriMesh>, total_verts: usize) -> MeshStats {
    let (mut open_edges, mut non_manifold_edges, mut inconsistent_edges) = (0_usize, 0_usize, 0_usize);
    let (mut degenerate_tris, mut triangles, mut volume) = (0_usize, 0_usize, 0.0_f64);
    let (mut bmin, mut bmax): (Option<Vec3>, Option<Vec3>) = (None, None);
    for mesh in meshes {
        if mesh.triangle_count() == 0 {
            continue;
        }
        triangles = triangles.saturating_add(mesh.triangle_count());
        degenerate_tris = degenerate_tris.saturating_add(count_degenerate_tris(mesh));
        if let Ok(wt) = validate_watertight(mesh) {
            open_edges = open_edges.saturating_add(wt.boundary_edges);
            non_manifold_edges = non_manifold_edges.saturating_add(wt.non_manifold_edges);
            inconsistent_edges = inconsistent_edges.saturating_add(wt.inconsistent_orientation_edges);
        }
        if let Ok(v) = mesh.signed_volume() {
            volume += v;
        }
        if let Ok(bb) = mesh.aabb() {
            bmin = Some(bmin.map_or(bb.min, |cur| cur.min_components(bb.min)));
            bmax = Some(bmax.map_or(bb.max, |cur| cur.max_components(bb.max)));
        }
    }
    let bounds = match (bmin, bmax) {
        (Some(mn), Some(mx)) => Aabb3::try_new(mn, mx).ok(),
        _ => None,
    };
    MeshStats {
        open_edges,
        non_manifold_edges,
        inconsistent_edges,
        degenerate_tris,
        triangles,
        vertices: total_verts,
        volume,
        bounds,
    }
}

pub fn cmd_show_asset(
    fs: &dyn Fs,
    file: &str,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let bytes = read_bytes(fs, file)?;
    let revision = revision_of(&bytes);
    if is_gltf_path(file) || bytes.starts_with(b"glTF") {
        let fmt = if bytes.starts_with(b"glTF") { "glb" } else { "gltf" };
        let doc = load_gltf(fs, file, &bytes)?;
        let bb = bbox_json(doc.bounds);
        if global.format == OutputFormat::Json {
            let ext_used = json_str_list(&doc.extensions_used);
            let ext_req = json_str_list(&doc.extensions_required);
            let body = format!(
                "{{\"file\":{},\"format\":{},\"version\":{},\"nodes\":{},\"meshes\":{},\"primitives\":{},\"triangles\":{},\"vertices\":{},\"materials\":{},\"textures\":{},\"animations\":{},\"skins\":{},\"cameras\":{},\"bbox\":{bb},\"volume\":{:.6},\"extensions_used\":[{ext_used}],\"extensions_required\":[{ext_req}]}}",
                json_escape(file),
                json_escape(fmt),
                json_escape(&doc.version),
                doc.nodes.len(),
                doc.mesh_count,
                doc.primitives.len(),
                doc.total_triangles,
                doc.total_vertices,
                doc.materials.len(),
                doc.textures_count,
                doc.animations_count,
                doc.skins_count,
                doc.cameras_count,
                doc.total_volume,
            );
            let extra = format!(
                "\"file\":{},\"format\":{},\"nodes\":{},\"meshes\":{},\"triangles\":{},\"vertices\":{},\"materials\":{},\"bbox\":{bb},\"volume\":{:.6}",
                json_escape(file),
                json_escape(fmt),
                doc.nodes.len(),
                doc.mesh_count,
                doc.total_triangles,
                doc.total_vertices,
                doc.materials.len(),
                doc.total_volume,
            );
            return Ok(CliOutput::ok(envelope_json(true, "show", Some(&revision), &body, &[], &[], &extra)));
        }
        if global.format == OutputFormat::Toon {
            return Ok(CliOutput::ok(toon_kv(&[
                ("verb", "show".to_owned()),
                ("format", fmt.to_owned()),
                ("file", file.to_owned()),
                ("revision", revision),
                ("nodes", doc.nodes.len().to_string()),
                ("meshes", doc.mesh_count.to_string()),
                ("triangles", doc.total_triangles.to_string()),
                ("vertices", doc.total_vertices.to_string()),
                ("materials", doc.materials.len().to_string()),
                ("volume", format!("{:.6}", doc.total_volume)),
            ])));
        }
        return Ok(CliOutput::ok(format!(
            "{file} ({fmt}, {revision})\n  nodes: {}, meshes: {}, primitives: {}\n  triangles: {}, vertices: {}, materials: {}\n  bbox: {}\n  volume: {:.6}\n",
            doc.nodes.len(),
            doc.mesh_count,
            doc.primitives.len(),
            doc.total_triangles,
            doc.total_vertices,
            doc.materials.len(),
            bbox_text(doc.bounds),
            doc.total_volume,
        )));
    }
    if is_usd_path(file) || looks_usda(&bytes) || looks_usdc(&bytes) {
        let doc = load_usd(file, &bytes)?;
        let bb = bbox_json(doc.bounds);
        if global.format == OutputFormat::Json {
            let body = format!(
                "{{\"file\":{},\"format\":{},\"version\":{},\"up_axis\":{},\"meters_per_unit\":{},\"nodes\":{},\"meshes\":{},\"triangles\":{},\"vertices\":{},\"bbox\":{bb},\"volume\":{:.6}}}",
                json_escape(file),
                json_escape(doc.format),
                json_escape(&doc.version),
                json_escape(doc.meta.up_axis.as_str()),
                doc.meta.meters_per_unit,
                doc.nodes.len(),
                doc.meshes.len(),
                doc.total_triangles,
                doc.total_vertices,
                doc.total_volume,
            );
            let extra = format!(
                "\"file\":{},\"format\":{},\"nodes\":{},\"meshes\":{},\"triangles\":{},\"vertices\":{},\"bbox\":{bb},\"volume\":{:.6}",
                json_escape(file),
                json_escape(doc.format),
                doc.nodes.len(),
                doc.meshes.len(),
                doc.total_triangles,
                doc.total_vertices,
                doc.total_volume,
            );
            return Ok(CliOutput::ok(envelope_json(true, "show", Some(&revision), &body, &[], &[], &extra)));
        }
        if global.format == OutputFormat::Toon {
            return Ok(CliOutput::ok(toon_kv(&[
                ("verb", "show".to_owned()),
                ("format", doc.format.to_owned()),
                ("file", file.to_owned()),
                ("revision", revision),
                ("up_axis", doc.meta.up_axis.as_str().to_owned()),
                ("meters_per_unit", doc.meta.meters_per_unit.to_string()),
                ("nodes", doc.nodes.len().to_string()),
                ("meshes", doc.meshes.len().to_string()),
                ("triangles", doc.total_triangles.to_string()),
                ("vertices", doc.total_vertices.to_string()),
                ("volume", format!("{:.6}", doc.total_volume)),
            ])));
        }
        return Ok(CliOutput::ok(format!(
            "{file} ({}, {revision})\n  upAxis: {}, metersPerUnit: {}\n  nodes: {}, meshes: {}\n  triangles: {}, vertices: {}\n  bbox: {}\n  volume: {:.6}\n",
            doc.format,
            doc.meta.up_axis.as_str(),
            doc.meta.meters_per_unit,
            doc.nodes.len(),
            doc.meshes.len(),
            doc.total_triangles,
            doc.total_vertices,
            bbox_text(doc.bounds),
            doc.total_volume,
        )));
    }
    let step = load_step(file, &bytes)?;
    let triangles: usize = step.parts.iter().map(|p| p.mesh.triangle_count()).sum();
    let vertices: usize = step.parts.iter().map(|p| p.mesh.vertex_count()).sum();
    let bb = bbox_json(step.bounds);
    if global.format == OutputFormat::Json {
        let body = format!(
            "{{\"file\":{},\"format\":\"step\",\"schema\":{},\"solids\":{},\"meshes\":{},\"triangles\":{},\"vertices\":{},\"materials\":0,\"bbox\":{bb},\"volume\":{:.6}}}",
            json_escape(file),
            json_escape(&step.schema),
            step.parts.len(),
            step.parts.len(),
            triangles,
            vertices,
            step.total_volume,
        );
        let extra = format!(
            "\"file\":{},\"format\":\"step\",\"solids\":{},\"triangles\":{},\"vertices\":{},\"materials\":0,\"bbox\":{bb},\"volume\":{:.6}",
            json_escape(file),
            step.parts.len(),
            triangles,
            vertices,
            step.total_volume,
        );
        return Ok(CliOutput::ok(envelope_json(true, "show", Some(&revision), &body, &[], &[], &extra)));
    }
    if global.format == OutputFormat::Toon {
        return Ok(CliOutput::ok(toon_kv(&[
            ("verb", "show".to_owned()),
            ("format", "step".to_owned()),
            ("file", file.to_owned()),
            ("revision", revision),
            ("solids", step.parts.len().to_string()),
            ("triangles", triangles.to_string()),
            ("vertices", vertices.to_string()),
            ("volume", format!("{:.6}", step.total_volume)),
        ])));
    }
    Ok(CliOutput::ok(format!(
        "{file} (step, {revision})\n  schema: {}\n  solids: {}, triangles: {}, vertices: {}\n  bbox: {}\n  volume: {:.6}\n",
        step.schema,
        step.parts.len(),
        triangles,
        vertices,
        bbox_text(step.bounds),
        step.total_volume,
    )))
}

pub fn cmd_check_asset(
    fs: &dyn Fs,
    file: &str,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let bytes = read_bytes(fs, file)?;
    let revision = revision_of(&bytes);
    let (fmt, stats) = if is_gltf_path(file) || bytes.starts_with(b"glTF") {
        let fmt = if bytes.starts_with(b"glTF") { "glb" } else { "gltf" };
        let doc = load_gltf(fs, file, &bytes)?;
        let stats = check_meshes(doc.primitives.iter().map(|p| &p.mesh), doc.total_vertices);
        (fmt, stats)
    } else if is_usd_path(file) || looks_usda(&bytes) || looks_usdc(&bytes) {
        let doc = load_usd(file, &bytes)?;
        let stats = check_meshes(doc.meshes.iter().map(|m| &m.mesh), doc.total_vertices);
        (doc.format, stats)
    } else {
        let step = load_step(file, &bytes)?;
        let verts: usize = step.parts.iter().map(|p| p.mesh.vertex_count()).sum();
        let stats = check_meshes(step.parts.iter().map(|p| &p.mesh), verts);
        ("step", stats)
    };
    let watertight = stats.triangles > 0 && stats.open_edges == 0 && stats.non_manifold_edges == 0;
    let clean = watertight && stats.degenerate_tris == 0;
    let code = if clean { 0 } else { EXIT_FAIL };
    let bb = bbox_json(stats.bounds);
    let mut defects = Vec::new();
    if stats.triangles == 0 {
        defects.push("no triangles".to_owned());
    }
    if stats.open_edges > 0 {
        defects.push(format!("{} open edges", stats.open_edges));
    }
    if stats.non_manifold_edges > 0 {
        defects.push(format!("{} non-manifold edges", stats.non_manifold_edges));
    }
    if stats.degenerate_tris > 0 {
        defects.push(format!("{} degenerate triangles", stats.degenerate_tris));
    }
    if global.format == OutputFormat::Json {
        let body = format!(
            "{{\"file\":{},\"format\":{},\"watertight\":{watertight},\"clean\":{clean},\"open_edges\":{},\"non_manifold_edges\":{},\"inconsistent_orientation_edges\":{},\"degenerate_tris\":{},\"triangles\":{},\"vertices\":{},\"volume\":{:.6},\"bbox\":{bb}}}",
            json_escape(file),
            json_escape(fmt),
            stats.open_edges,
            stats.non_manifold_edges,
            stats.inconsistent_edges,
            stats.degenerate_tris,
            stats.triangles,
            stats.vertices,
            stats.volume,
        );
        let extra = format!(
            "\"file\":{},\"format\":{},\"watertight\":{watertight},\"open_edges\":{},\"non_manifold_edges\":{},\"degenerate_tris\":{},\"triangles\":{},\"vertices\":{},\"volume\":{:.6}",
            json_escape(file),
            json_escape(fmt),
            stats.open_edges,
            stats.non_manifold_edges,
            stats.degenerate_tris,
            stats.triangles,
            stats.vertices,
            stats.volume,
        );
        return Ok(CliOutput::fail(code, envelope_json(clean, "check", Some(&revision), &body, &[], &defects, &extra), String::new()));
    }
    if global.format == OutputFormat::Toon {
        let out = toon_kv(&[
            ("verb", "check".to_owned()),
            ("ok", clean.to_string()),
            ("format", fmt.to_owned()),
            ("watertight", watertight.to_string()),
            ("open_edges", stats.open_edges.to_string()),
            ("non_manifold_edges", stats.non_manifold_edges.to_string()),
            ("degenerate_tris", stats.degenerate_tris.to_string()),
            ("triangles", stats.triangles.to_string()),
            ("volume", format!("{:.6}", stats.volume)),
        ]);
        return Ok(CliOutput::fail(code, out, String::new()));
    }
    let status = if clean { "ok" } else { "fail" };
    let mut out = format!(
        "{status} {file} ({fmt}): watertight={watertight}, open={}, non_manifold={}, inconsistent={}, degen={}, tris={}, verts={}, vol={:.6}\n",
        stats.open_edges,
        stats.non_manifold_edges,
        stats.inconsistent_edges,
        stats.degenerate_tris,
        stats.triangles,
        stats.vertices,
        stats.volume,
    );
    if !clean && !defects.is_empty() {
        let _w = writeln!(&mut out, "  defects: {}", defects.join(", "));
    }
    Ok(CliOutput::fail(code, out, String::new()))
}

fn json_str_list(items: &[String]) -> String {
    items.iter().map(|s| json_escape(s)).collect::<Vec<_>>().join(",")
}
