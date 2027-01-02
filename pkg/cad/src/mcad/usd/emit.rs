use std::collections::BTreeSet;
use std::fmt::Write as _;

use arc_kernel::mesh::TriMesh;

use crate::mcad::material::PbrMaterial;
use crate::mcad::mesh_io::solids::{NamedSkin, Stated, skin_to_trimesh};
use crate::mcad::usd::{
    UsdError, UsdMeshPart, UsdStageMeta, make_unique_name, sanitize_prim_name,
};

const UNSTATED: &str = "not stated";

fn fmt_f64(value: f64, context: &'static str) -> Result<String, UsdError> {
    if !value.is_finite() {
        return Err(UsdError::NonFinite { context });
    }
    let clean = if value == 0.0 { 0.0 } else { value };
    let mut s = format!("{clean:.6}");
    if s.contains('.') {
        while s.ends_with('0') {
            let _ = s.pop();
        }
        if s.ends_with('.') {
            let _ = s.pop();
        }
    }
    if s == "-0" {
        return Ok("0".to_owned());
    }
    Ok(s)
}

fn fmt_f32(value: f32, context: &'static str) -> Result<String, UsdError> {
    fmt_f64(f64::from(value), context)
}

fn is_zero_vec3(v: [f64; 3]) -> bool {
    v.iter().all(|c| c.abs() <= 1e-12)
}

fn is_one_vec3(v: [f64; 3]) -> bool {
    v.iter().all(|c| (c - 1.0).abs() <= 1e-12)
}

fn write_xform_ops(out: &mut String, part: &UsdMeshPart<'_>) -> Result<(), UsdError> {
    if let Some(m) = part.transform {
        let mut cells = Vec::with_capacity(16);
        for v in m {
            cells.push(fmt_f64(v, "xformOp:transform")?);
        }
        let r0 = cells.get(0..4).unwrap_or(&[]).join(", ");
        let r1 = cells.get(4..8).unwrap_or(&[]).join(", ");
        let r2 = cells.get(8..12).unwrap_or(&[]).join(", ");
        let r3 = cells.get(12..16).unwrap_or(&[]).join(", ");
        writeln!(
            out,
            "        matrix4d xformOp:transform = ( ({r0}), ({r1}), ({r2}), ({r3}) )"
        )
        .map_err(|err| UsdError::Format(err.to_string()))?;
        writeln!(out, "        uniform token[] xformOpOrder = [\"xformOp:transform\"]")
            .map_err(|err| UsdError::Format(err.to_string()))?;
        return Ok(());
    }
    let mut order: Vec<&'static str> = Vec::new();
    if !is_zero_vec3(part.translation) {
        let (x, y, z) = (
            fmt_f64(part.translation[0], "xformOp:translate.x")?,
            fmt_f64(part.translation[1], "xformOp:translate.y")?,
            fmt_f64(part.translation[2], "xformOp:translate.z")?,
        );
        writeln!(out, "        double3 xformOp:translate = ({x}, {y}, {z})")
            .map_err(|err| UsdError::Format(err.to_string()))?;
        order.push("\"xformOp:translate\"");
    }
    if !is_zero_vec3(part.rotation_xyz_deg) {
        let (x, y, z) = (
            fmt_f64(part.rotation_xyz_deg[0], "xformOp:rotateXYZ.x")?,
            fmt_f64(part.rotation_xyz_deg[1], "xformOp:rotateXYZ.y")?,
            fmt_f64(part.rotation_xyz_deg[2], "xformOp:rotateXYZ.z")?,
        );
        writeln!(out, "        float3 xformOp:rotateXYZ = ({x}, {y}, {z})")
            .map_err(|err| UsdError::Format(err.to_string()))?;
        order.push("\"xformOp:rotateXYZ\"");
    }
    if !is_one_vec3(part.scale) {
        let (x, y, z) = (
            fmt_f64(part.scale[0], "xformOp:scale.x")?,
            fmt_f64(part.scale[1], "xformOp:scale.y")?,
            fmt_f64(part.scale[2], "xformOp:scale.z")?,
        );
        writeln!(out, "        float3 xformOp:scale = ({x}, {y}, {z})")
            .map_err(|err| UsdError::Format(err.to_string()))?;
        order.push("\"xformOp:scale\"");
    }
    if !order.is_empty() {
        writeln!(
            out,
            "        uniform token[] xformOpOrder = [{}]",
            order.join(", ")
        )
        .map_err(|err| UsdError::Format(err.to_string()))?;
    }
    Ok(())
}

fn write_mesh_body(out: &mut String, part: &UsdMeshPart<'_>) -> Result<(), UsdError> {
    let mesh = part.mesh;
    mesh.validate_buffers()?;
    let tri_count = mesh.triangle_count();
    let vert_count = mesh.vertex_count();
    if tri_count == 0 || vert_count == 0 {
        return Err(UsdError::EmptyGeometry);
    }
    write_xform_ops(out, part)?;
    writeln!(out, "        uniform token subdivisionScheme = \"none\"")
        .map_err(|err| UsdError::Format(err.to_string()))?;

    out.push_str("        int[] faceVertexCounts = [");
    for ti in 0..tri_count {
        if ti > 0 {
            out.push_str(", ");
        }
        out.push('3');
    }
    out.push_str("]\n");

    out.push_str("        int[] faceVertexIndices = [");
    for (ti, tri) in mesh.indices.iter().enumerate() {
        for &idx in tri {
            let idx_usize = usize::try_from(idx)
                .ok()
                .ok_or(UsdError::Overflow { context: "faceVertexIndex" })?;
            if idx_usize >= vert_count {
                return Err(UsdError::Invalid {
                    reason: format!("face vertex index {idx} out of bounds for {vert_count} points"),
                });
            }
        }
        if ti > 0 {
            out.push_str(", ");
        }
        write!(out, "{}, {}, {}", tri[0], tri[1], tri[2])
            .map_err(|err| UsdError::Format(err.to_string()))?;
    }
    out.push_str("]\n");

    out.push_str("        point3f[] points = [");
    for vi in 0..vert_count {
        let vi_u32 = u32::try_from(vi)
            .ok()
            .ok_or(UsdError::Overflow { context: "vertex index" })?;
        let p = mesh.vertex(vi_u32)?;
        if vi > 0 {
            out.push_str(", ");
        }
        let x = fmt_f64(p.x, "points.x")?;
        let y = fmt_f64(p.y, "points.y")?;
        let z = fmt_f64(p.z, "points.z")?;
        write!(out, "({x}, {y}, {z})").map_err(|err| UsdError::Format(err.to_string()))?;
    }
    out.push_str("]\n");

    if let Some(norms) = part.normals
        && norms.len() == vert_count
    {
        out.push_str("        normal3f[] normals = [");
        for (ni, n) in norms.iter().enumerate() {
            if ni > 0 {
                out.push_str(", ");
            }
            let x = fmt_f32(n[0], "normals.x")?;
            let y = fmt_f32(n[1], "normals.y")?;
            let z = fmt_f32(n[2], "normals.z")?;
            write!(out, "({x}, {y}, {z})").map_err(|err| UsdError::Format(err.to_string()))?;
        }
        out.push_str("] (\n            interpolation = \"vertex\"\n        )\n");
    }

    if let Some([r, g, b]) = part.display_color {
        let rs = fmt_f32(r.clamp(0.0, 1.0), "displayColor.r")?;
        let gs = fmt_f32(g.clamp(0.0, 1.0), "displayColor.g")?;
        let bs = fmt_f32(b.clamp(0.0, 1.0), "displayColor.b")?;
        writeln!(
            out,
            "        color3f[] primvars:displayColor = [({rs}, {gs}, {bs})] (\n            interpolation = \"constant\"\n        )"
        )
        .map_err(|err| UsdError::Format(err.to_string()))?;
    }
    Ok(())
}

pub fn encode_usda(name: &str, mesh: &TriMesh) -> Result<String, UsdError> {
    let prim_name = sanitize_prim_name(name, "Part");
    let meta = UsdStageMeta {
        default_prim: "World".to_owned(),
        meters_per_unit: 0.001,
        up_axis: crate::mcad::usd::UsdUpAxis::Z,
    };
    let part = UsdMeshPart {
        name: prim_name,
        mesh,
        translation: [0.0; 3],
        rotation_xyz_deg: [0.0; 3],
        scale: [1.0; 3],
        transform: None,
        display_color: Some([0.62, 0.65, 0.70]),
        normals: None,
    };
    encode_usda_scene(&meta, &[part])
}

pub fn encode_usda_scene(
    meta: &UsdStageMeta,
    parts: &[UsdMeshPart<'_>],
) -> Result<String, UsdError> {
    if parts.is_empty() {
        return Err(UsdError::EmptyGeometry);
    }
    if !meta.meters_per_unit.is_finite() || meta.meters_per_unit <= 0.0 {
        return Err(UsdError::Invalid {
            reason: "metersPerUnit must be finite and positive".to_owned(),
        });
    }
    let root = sanitize_prim_name(&meta.default_prim, "World");
    let mpu = fmt_f64(meta.meters_per_unit, "metersPerUnit")?;
    let mut out = String::new();
    writeln!(out, "#usda 1.0").map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, "(").map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, "    defaultPrim = \"{root}\"").map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, "    metersPerUnit = {mpu}").map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, "    upAxis = \"{}\"", meta.up_axis.as_str())
        .map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, ")").map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out).map_err(|err| UsdError::Format(err.to_string()))?;
    writeln!(out, "def Xform \"{root}\" {{").map_err(|err| UsdError::Format(err.to_string()))?;

    let mut used = BTreeSet::new();
    for (idx, part) in parts.iter().enumerate() {
        let base = sanitize_prim_name(&part.name, &format!("Mesh_{idx}"));
        let prim_name = make_unique_name(&base, &mut used);
        writeln!(out, "    def Mesh \"{prim_name}\" {{")
            .map_err(|err| UsdError::Format(err.to_string()))?;
        write_mesh_body(&mut out, part)?;
        writeln!(out, "    }}").map_err(|err| UsdError::Format(err.to_string()))?;
    }

    writeln!(out, "}}").map_err(|err| UsdError::Format(err.to_string()))?;
    Ok(out)
}

pub fn encode_usda_solids(
    name: &str,
    parts: &[NamedSkin],
    material: Stated<'_>,
) -> Result<String, UsdError> {
    if parts.is_empty() {
        return Err(UsdError::EmptyGeometry);
    }
    let mut meshes: Vec<(String, TriMesh, [f32; 3])> = Vec::with_capacity(parts.len());
    for (path, skin) in parts {
        let mesh = skin_to_trimesh(path, skin, 1.0)
            .map_err(|err| UsdError::Invalid { reason: err.to_string() })?;
        if mesh.triangle_count() == 0 {
            continue;
        }
        let mat = PbrMaterial::from_engineering_name(
            material(path).as_deref().unwrap_or(UNSTATED),
            None,
        );
        let [r, g, b, _] = mat.base_color;
        meshes.push((path.clone(), mesh, [r, g, b]));
    }
    if meshes.is_empty() {
        return Err(UsdError::EmptyGeometry);
    }
    let usd_parts: Vec<UsdMeshPart<'_>> = meshes
        .iter()
        .map(|(path, mesh, color)| UsdMeshPart {
            name: path.clone(),
            mesh,
            translation: [0.0; 3],
            rotation_xyz_deg: [0.0; 3],
            scale: [1.0; 3],
            transform: None,
            display_color: Some(*color),
            normals: None,
        })
        .collect();
    let meta = UsdStageMeta {
        default_prim: sanitize_prim_name(name, "World"),
        meters_per_unit: 0.001,
        up_axis: crate::mcad::usd::UsdUpAxis::Z,
    };
    encode_usda_scene(&meta, &usd_parts)
}
