use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_geom::{TopoId, Vec3};
use arc_mesh::TriMesh;

use crate::error::StepError;
use crate::num::{format_real_plain, mesh_blake3_geometry_digest, parse_finite_f64};
use crate::{CODEC_VERSION, GENERATOR};

#[derive(Debug, Clone)]
pub struct ThreeMfModel {
    pub unit: String,
    pub metadata: BTreeMap<String, String>,
    pub mesh: TriMesh,
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn unescape_xml(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn extract_attr(tag_body: &str, attr_name: &str) -> Option<String> {
    let needle = format!("{attr_name}=\"");
    let mut offset = 0_usize;
    while let Some(rel) = tag_body.get(offset..)?.find(&needle) {
        let match_pos = offset.checked_add(rel)?;
        let boundary_ok = match match_pos.checked_sub(1) {
            None => true,
            Some(prev_idx) => tag_body
                .as_bytes()
                .get(prev_idx)
                .is_some_and(u8::is_ascii_whitespace),
        };
        if boundary_ok {
            let start = match_pos.checked_add(needle.len())?;
            let rest = tag_body.get(start..)?;
            let end = rest.find('"')?;
            return Some(unescape_xml(rest.get(..end)?));
        }
        offset = match_pos.checked_add(1)?;
    }
    None
}

pub fn emit_3mf_model(name: &str, mesh: &TriMesh) -> Result<String, StepError> {
    if name.trim().is_empty() || name.chars().any(char::is_control) {
        return Err(StepError::MalformedThreeMf { reason: "empty or control-char model name".to_owned() });
    }
    mesh.validate_buffers()?;
    if mesh.vertex_count() == 0 || mesh.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry);
    }
    let digest = mesh_blake3_geometry_digest(mesh)?;
    let esc_name = escape_xml(name);

    let mut out = String::new();
    writeln!(out, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(
        out,
        "<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">"
    )
    .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <metadata name=\"Application\">{GENERATOR}</metadata>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <metadata name=\"ArcVersion\">{CODEC_VERSION}</metadata>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <metadata name=\"PartName\">{esc_name}</metadata>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <metadata name=\"GeometryDigest\">blake3:{digest}</metadata>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <resources>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "    <object id=\"1\" type=\"model\" name=\"{esc_name}\">")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "      <mesh>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "        <vertices>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    for vi in 0..mesh.vertex_count() {
        let vi_u32 = u32::try_from(vi)
            .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
        let p = mesh.vertex(vi_u32)?;
        let x = format_real_plain(p.x, "3mf.x")?;
        let y = format_real_plain(p.y, "3mf.y")?;
        let z = format_real_plain(p.z, "3mf.z")?;
        writeln!(out, "          <vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>")
            .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    }
    writeln!(out, "        </vertices>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "        <triangles>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    for tri in &mesh.indices {
        writeln!(
            out,
            "          <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            tri[0], tri[1], tri[2]
        )
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    }
    writeln!(out, "        </triangles>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "      </mesh>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "    </object>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  </resources>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  <build>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "    <item objectid=\"1\"/>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "  </build>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    writeln!(out, "</model>")
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    Ok(out)
}

pub fn parse_3mf_model(xml: &str) -> Result<ThreeMfModel, StepError> {
    if !xml.contains("</model>") {
        return Err(StepError::MalformedThreeMf { reason: "missing </model> closing tag".to_owned() });
    }
    let model_start = xml
        .find("<model")
        .ok_or_else(|| StepError::MalformedThreeMf { reason: "missing <model> tag".to_owned() })?;
    let model_rest = xml
        .get(model_start..)
        .ok_or_else(|| StepError::MalformedThreeMf { reason: "bad <model> slice".to_owned() })?;
    let model_gt = model_rest
        .find('>')
        .ok_or_else(|| StepError::MalformedThreeMf { reason: "unclosed <model> tag".to_owned() })?;
    let model_tag = model_rest
        .get(..model_gt)
        .ok_or_else(|| StepError::MalformedThreeMf { reason: "bad model tag".to_owned() })?;
    let unit = extract_attr(model_tag, "unit")
        .ok_or_else(|| StepError::MalformedThreeMf { reason: "missing unit attribute".to_owned() })?;

    let mut metadata = BTreeMap::new();
    let mut cursor = xml;
    while let Some(pos) = cursor.find("<metadata") {
        let rest = cursor.get(pos..).unwrap_or("");
        let gt = rest
            .find('>')
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "unclosed <metadata>".to_owned() })?;
        let open_tag = rest.get(..gt).unwrap_or("");
        let after = rest.get(gt.saturating_add(1)..).unwrap_or("");
        let close = after
            .find("</metadata>")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "missing </metadata>".to_owned() })?;
        let val = unescape_xml(after.get(..close).unwrap_or("").trim());
        if let Some(key) = extract_attr(open_tag, "name") {
            let _ = metadata.insert(key, val);
        }
        cursor = after.get(close.saturating_add("</metadata>".len())..).unwrap_or("");
    }

    let mut mesh = TriMesh::default();
    let mut v_cursor = xml;
    while let Some(pos) = v_cursor.find("<vertex ") {
        let rest = v_cursor.get(pos..).unwrap_or("");
        let end = rest
            .find("/>")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "unclosed <vertex/>".to_owned() })?;
        let tag = rest.get(..end).unwrap_or("");
        let x_s = extract_attr(tag, "x")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "vertex missing x".to_owned() })?;
        let y_s = extract_attr(tag, "y")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "vertex missing y".to_owned() })?;
        let z_s = extract_attr(tag, "z")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "vertex missing z".to_owned() })?;
        let x = parse_finite_f64(&x_s, "3mf.v.x")?;
        let y = parse_finite_f64(&y_s, "3mf.v.y")?;
        let z = parse_finite_f64(&z_s, "3mf.v.z")?;
        let _ = mesh.push_vertex(Vec3::new(x, y, z))?;
        v_cursor = rest.get(end.saturating_add(2)..).unwrap_or("");
    }

    let mut t_cursor = xml;
    let mut ti = 0_usize;
    while let Some(pos) = t_cursor.find("<triangle ") {
        let rest = t_cursor.get(pos..).unwrap_or("");
        let end = rest
            .find("/>")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "unclosed <triangle/>".to_owned() })?;
        let tag = rest.get(..end).unwrap_or("");
        let v1_s = extract_attr(tag, "v1")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "triangle missing v1".to_owned() })?;
        let v2_s = extract_attr(tag, "v2")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "triangle missing v2".to_owned() })?;
        let v3_s = extract_attr(tag, "v3")
            .ok_or_else(|| StepError::MalformedThreeMf { reason: "triangle missing v3".to_owned() })?;
        let v1 = v1_s.parse::<u32>().map_err(|err| StepError::MalformedThreeMf {
            reason: format!("bad v1 '{v1_s}': {err}"),
        })?;
        let v2 = v2_s.parse::<u32>().map_err(|err| StepError::MalformedThreeMf {
            reason: format!("bad v2 '{v2_s}': {err}"),
        })?;
        let v3 = v3_s.parse::<u32>().map_err(|err| StepError::MalformedThreeMf {
            reason: format!("bad v3 '{v3_s}': {err}"),
        })?;
        let topo = TopoId::derive("arc.3mf.lift.0.1.0", "3mf.tri", &format!("{ti}"))?;
        mesh.push_triangle([v1, v2, v3], topo)?;
        ti = ti.saturating_add(1);
        t_cursor = rest.get(end.saturating_add(2)..).unwrap_or("");
    }

    if mesh.vertex_count() == 0 || mesh.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry);
    }

    if let Some(declared) = metadata.get("GeometryDigest") {
        let actual = format!("blake3:{}", mesh_blake3_geometry_digest(&mesh)?);
        if &actual != declared {
            return Err(StepError::DigestMismatch {
                expected: declared.clone(),
                actual,
            });
        }
    }

    Ok(ThreeMfModel { unit, metadata, mesh })
}
