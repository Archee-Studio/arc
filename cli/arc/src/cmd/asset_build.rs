use arc_cad::mcad::{
    GlbNodePart, PbrMaterial, StepReadResult, UsdDocument, UsdMeshPart, UsdStageMeta, UsdUpAxis,
    emit_3mf_model, encode_glb_scene, encode_glb_to_gltf_embedded, encode_gltf_as_glb, encode_obj,
    encode_stl_binary, encode_usda_scene, looks_usda, looks_usdc,
};
use arc_kernel::geom::TopoId;
use arc_kernel::mesh::TriMesh;
use arc_sys::format::ending;
use arc_sys::fs::Fs;

use crate::args::{BuildArgs, GlobalOpts};
use crate::cmd::asset::{is_gltf_path, is_step_path, is_usd_path, load_gltf, load_step, load_usd};
use crate::error::DriveError;
use crate::files::{join_path, read_bytes, validate_out_path};
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, toon_kv};

const METRES: f64 = 1e-3;

fn join_meshes<'a>(meshes: impl Iterator<Item = &'a TriMesh>) -> Result<TriMesh, DriveError> {
    let mut out = TriMesh::default();
    for mesh in meshes {
        if mesh.triangle_count() == 0 {
            continue;
        }
        let base = u32::try_from(out.vertex_count())
            .map_err(|err| DriveError::Refused(format!("vertex count overflow: {err}")))?;
        out.xs.extend_from_slice(&mesh.xs);
        out.ys.extend_from_slice(&mesh.ys);
        out.zs.extend_from_slice(&mesh.zs);
        for &tri in &mesh.indices {
            let moved = [
                base.checked_add(tri[0])
                    .ok_or_else(|| DriveError::Refused("index overflow".to_owned()))?,
                base.checked_add(tri[1])
                    .ok_or_else(|| DriveError::Refused("index overflow".to_owned()))?,
                base.checked_add(tri[2])
                    .ok_or_else(|| DriveError::Refused("index overflow".to_owned()))?,
            ];
            out.indices.push(moved);
        }
        out.topo_tags.extend_from_slice(&mesh.topo_tags);
    }
    if out.triangle_count() == 0 {
        return Err(DriveError::Refused("input has no triangles to export".to_owned()));
    }
    Ok(out)
}

fn scale_mesh(mesh: &TriMesh, factor: f64) -> TriMesh {
    TriMesh {
        xs: mesh.xs.iter().map(|v| v * factor).collect(),
        ys: mesh.ys.iter().map(|v| v * factor).collect(),
        zs: mesh.zs.iter().map(|v| v * factor).collect(),
        indices: mesh.indices.clone(),
        topo_tags: mesh.topo_tags.clone(),
    }
}

fn step_to_glb(step: &StepReadResult) -> Result<Vec<u8>, DriveError> {
    let mut scaled = Vec::with_capacity(step.parts.len());
    for (idx, part) in step.parts.iter().enumerate() {
        if part.mesh.triangle_count() == 0 {
            continue;
        }
        let raw_name = if part.name.is_empty() {
            format!("solid_{idx}")
        } else {
            part.name.clone()
        };
        let clean: String = raw_name.chars().filter(|c| !c.is_control()).collect();
        let name = if clean.is_empty() {
            format!("solid_{idx}")
        } else {
            clean
        };
        let topo = TopoId::derive("arc.step.glb", "solid", &format!("{idx}"))
            .map_err(|err| DriveError::Refused(err.to_string()))?;
        scaled.push((name, scale_mesh(&part.mesh, METRES), topo));
    }
    if scaled.is_empty() {
        return Err(DriveError::Refused("STEP input has no solid triangles to export".to_owned()));
    }
    let mat = PbrMaterial::from_engineering_name("not stated", None);
    let nodes: Vec<GlbNodePart<'_>> = scaled
        .iter()
        .map(|(name, mesh, topo)| GlbNodePart {
            name: name.clone(),
            mesh,
            material: mat.clone(),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: *topo,
            source_file: None,
            source_line: None,
        })
        .collect();
    encode_glb_scene(&nodes, &[]).map_err(|err| DriveError::Refused(err.to_string()))
}

fn sanitize_obj_name(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if s.is_empty() { "mesh".to_owned() } else { s }
}

fn file_stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.rsplit_once('.').map_or(base, |(s, _)| s).to_owned()
}

fn usd_mesh_to_zup_scaled(mesh: &TriMesh, up_axis: UsdUpAxis, scale: f64) -> TriMesh {
    let mut xs = Vec::with_capacity(mesh.xs.len());
    let mut ys = Vec::with_capacity(mesh.ys.len());
    let mut zs = Vec::with_capacity(mesh.zs.len());
    for ((&x, &y), &z) in mesh.xs.iter().zip(mesh.ys.iter()).zip(mesh.zs.iter()) {
        let (ux, uy, uz) = match up_axis {
            UsdUpAxis::Y => (x, -z, y),
            UsdUpAxis::Z => (x, y, z),
        };
        xs.push(ux * scale);
        ys.push(uy * scale);
        zs.push(uz * scale);
    }
    TriMesh {
        xs,
        ys,
        zs,
        indices: mesh.indices.clone(),
        topo_tags: mesh.topo_tags.clone(),
    }
}

fn usd_to_glb(doc: &UsdDocument) -> Result<Vec<u8>, DriveError> {
    let scale = doc.meta.meters_per_unit;
    let mut prepared = Vec::with_capacity(doc.meshes.len());
    for (idx, item) in doc.meshes.iter().enumerate() {
        if item.mesh.triangle_count() == 0 {
            continue;
        }
        let mesh = usd_mesh_to_zup_scaled(&item.mesh, doc.meta.up_axis, scale);
        let topo = TopoId::derive("arc.usd.glb", "mesh", &format!("{idx}"))
            .map_err(|err| DriveError::Refused(err.to_string()))?;
        let mut mat = PbrMaterial::from_engineering_name("not stated", None);
        if let Some([r, g, b]) = item.display_color {
            mat.base_color = [r, g, b, 1.0];
        }
        prepared.push((item.name.clone(), mesh, mat, topo));
    }
    if prepared.is_empty() {
        return Err(DriveError::Refused("USD input has no triangles to export".to_owned()));
    }
    let nodes: Vec<GlbNodePart<'_>> = prepared
        .iter()
        .map(|(name, mesh, mat, topo)| GlbNodePart {
            name: name.clone(),
            mesh,
            material: mat.clone(),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: *topo,
            source_file: None,
            source_line: None,
        })
        .collect();
    encode_glb_scene(&nodes, &[]).map_err(|err| DriveError::Refused(err.to_string()))
}

fn make_usd_part<'a>(
    name: String,
    mesh: &'a TriMesh,
    display_color: Option<[f32; 3]>,
    normals: Option<&'a [[f32; 3]]>,
) -> UsdMeshPart<'a> {
    UsdMeshPart {
        name,
        mesh,
        translation: [0.0; 3],
        rotation_xyz_deg: [0.0; 3],
        scale: [1.0; 3],
        transform: None,
        display_color,
        normals,
    }
}

fn encode_parts_as_usda(
    stem: &str,
    meters_per_unit: f64,
    up_axis: UsdUpAxis,
    parts: Vec<UsdMeshPart<'_>>,
) -> Result<Vec<u8>, DriveError> {
    let usd_parts: Vec<UsdMeshPart<'_>> = parts
        .into_iter()
        .filter(|p| p.mesh.triangle_count() > 0)
        .collect();
    let meta = UsdStageMeta {
        default_prim: stem.to_owned(),
        meters_per_unit,
        up_axis,
    };
    encode_usda_scene(&meta, &usd_parts)
        .map_err(|err| DriveError::Refused(err.to_string()))
        .map(String::into_bytes)
}

fn encode_mesh_target<'a>(
    target: &str,
    stem: &str,
    meshes: impl Iterator<Item = &'a TriMesh>,
    to_glb: impl FnOnce() -> Result<Vec<u8>, DriveError>,
    to_usda: impl FnOnce() -> Result<Vec<u8>, DriveError>,
) -> Result<Vec<u8>, DriveError> {
    match target {
        "glb" => to_glb(),
        "gltf" => {
            let glb = to_glb()?;
            encode_glb_to_gltf_embedded(&glb)
                .map_err(|err| DriveError::Refused(err.to_string()))
                .map(String::into_bytes)
        }
        "usda" | "usd" => to_usda(),
        "stl" => {
            let joined = join_meshes(meshes)?;
            encode_stl_binary(stem, &joined).map_err(|err| DriveError::Refused(err.to_string()))
        }
        "obj" => {
            let joined = join_meshes(meshes)?;
            encode_obj(&sanitize_obj_name(stem), &joined)
                .map_err(|err| DriveError::Refused(err.to_string()))
                .map(String::into_bytes)
        }
        "3mf" => {
            let joined = join_meshes(meshes)?;
            emit_3mf_model(stem, &joined)
                .map_err(|err| DriveError::Refused(err.to_string()))
                .map(String::into_bytes)
        }
        other => Err(DriveError::Usage(format!("unsupported target format `{other}`"))),
    }
}

pub fn cmd_build_asset(
    fs: &mut dyn Fs,
    input: &str,
    args: &BuildArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let raw_fmt = if let Some(first) = args.emit.first() {
        first.to_ascii_lowercase()
    } else if let Some(dest) = args.into.as_deref() {
        ending(dest).to_ascii_lowercase()
    } else if let Some(out) = args.out_dir.as_deref() {
        ending(out).to_ascii_lowercase()
    } else {
        return Err(DriveError::Usage(
            "specify target format with `--to glb|gltf|usda|stl|obj|3mf`".to_owned(),
        ));
    };
    let target = raw_fmt.as_str();
    if !matches!(target, "glb" | "gltf" | "usda" | "usd" | "stl" | "obj" | "3mf") {
        return Err(DriveError::Usage(format!(
            "direct conversion supports glb, gltf, usda, stl, obj, 3mf (got `{target}`)"
        )));
    }
    let stem = file_stem(input);
    let dest = if let Some(into) = args.into.as_deref() {
        into.to_owned()
    } else if let Some(out) = args.out_dir.as_deref() {
        if ending(out).eq_ignore_ascii_case(target) {
            out.to_owned()
        } else {
            join_path(out, &format!("{stem}.{target}"))
        }
    } else {
        join_path("target/arc", &format!("{stem}.{target}"))
    };
    validate_out_path(fs, &dest)?;

    let bytes = read_bytes(fs, input)?;
    let (out_bytes, triangles, vertices) = if is_gltf_path(input) || bytes.starts_with(b"glTF") {
        let doc = load_gltf(fs, input, &bytes)?;
        let encoded = encode_mesh_target(
            target,
            &stem,
            doc.primitives.iter().map(|p| &p.mesh),
            || encode_gltf_as_glb(&doc).map_err(|err| DriveError::Refused(err.to_string())),
            || {
                let parts = doc
                    .primitives
                    .iter()
                    .map(|p| {
                        let color = p
                            .material_index
                            .and_then(|mi| doc.materials.get(mi))
                            .map(|m| [m.base_color[0], m.base_color[1], m.base_color[2]]);
                        make_usd_part(p.name.clone(), &p.mesh, color, p.normals.as_deref())
                    })
                    .collect();
                encode_parts_as_usda(&stem, 1.0, UsdUpAxis::Z, parts)
            },
        )?;
        (encoded, doc.total_triangles, doc.total_vertices)
    } else if is_step_path(input) {
        let step = load_step(input, &bytes)?;
        let tris: usize = step.parts.iter().map(|p| p.mesh.triangle_count()).sum();
        let verts: usize = step.parts.iter().map(|p| p.mesh.vertex_count()).sum();
        let encoded = encode_mesh_target(
            target,
            &stem,
            step.parts.iter().map(|p| &p.mesh),
            || step_to_glb(&step),
            || {
                let parts = step
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(idx, p)| {
                        let name = if p.name.is_empty() {
                            format!("solid_{idx}")
                        } else {
                            p.name.clone()
                        };
                        make_usd_part(name, &p.mesh, Some([0.62, 0.65, 0.70]), None)
                    })
                    .collect();
                encode_parts_as_usda(&stem, METRES, UsdUpAxis::Z, parts)
            },
        )?;
        (encoded, tris, verts)
    } else if is_usd_path(input) || looks_usda(&bytes) || looks_usdc(&bytes) {
        let doc = load_usd(input, &bytes)?;
        let mm_scale = doc.meta.meters_per_unit * 1000.0;
        let scaled: Vec<TriMesh> = doc
            .meshes
            .iter()
            .map(|m| usd_mesh_to_zup_scaled(&m.mesh, doc.meta.up_axis, mm_scale))
            .collect();
        let encoded = encode_mesh_target(
            target,
            &stem,
            scaled.iter(),
            || usd_to_glb(&doc),
            || {
                let parts = doc
                    .meshes
                    .iter()
                    .map(|m| {
                        make_usd_part(m.name.clone(), &m.mesh, m.display_color, m.normals.as_deref())
                    })
                    .collect();
                encode_parts_as_usda(&stem, doc.meta.meters_per_unit, doc.meta.up_axis, parts)
            },
        )?;
        (encoded, doc.total_triangles, doc.total_vertices)
    } else {
        return Err(DriveError::Usage(format!(
            "unsupported asset input format for `{input}`"
        )));
    };

    fs.write_atomic(&dest, &out_bytes)?;
    let digest = blake3::hash(&out_bytes).to_hex().to_string();
    let short = digest.get(..12).unwrap_or(&digest);
    if global.format == OutputFormat::Json {
        let data = format!(
            "{{\"format\":{},\"path\":{},\"bytes\":{},\"blake3\":{},\"triangles\":{triangles},\"vertices\":{vertices}}}",
            json_escape(target),
            json_escape(&dest),
            out_bytes.len(),
            json_escape(&digest),
        );
        let extra = format!(
            "\"format\":{},\"path\":{},\"bytes\":{},\"blake3\":{},\"triangles\":{triangles},\"vertices\":{vertices}",
            json_escape(target),
            json_escape(&dest),
            out_bytes.len(),
            json_escape(&digest),
        );
        return Ok(CliOutput::ok(envelope_json(
            true,
            "build",
            None,
            &data,
            &[],
            &[],
            &extra,
        )));
    }
    if global.format == OutputFormat::Toon {
        return Ok(CliOutput::ok(toon_kv(&[
            ("verb", "build".to_owned()),
            ("format", target.to_owned()),
            ("path", dest),
            ("bytes", out_bytes.len().to_string()),
            ("triangles", triangles.to_string()),
            ("vertices", vertices.to_string()),
        ])));
    }
    Ok(CliOutput::ok(format!(
        "wrote `{dest}` ({target}, {} bytes, blake3:{short}, tris={triangles}, verts={vertices})\n",
        out_bytes.len()
    )))
}
