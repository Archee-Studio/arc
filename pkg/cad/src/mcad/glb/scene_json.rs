use std::fmt::Write;

use arc_compiler::air::SectionKind;

use crate::mcad::error::GltfError;
use crate::mcad::glb::anim::{zup_to_yup_quat, zup_to_yup_scale, zup_to_yup_vec3};
use crate::mcad::glb::scene::{
    BinBuf, ClipMeta, GlbExtraVal, MeshAcc, RichGlbNodePart, MODE_TRIANGLES,
};
use crate::mcad::material::PbrMaterial;
use crate::mcad::num::{escape_json_string, normalize_f32, normalize_f64_zero};
use crate::mcad::{air_format_string, GENERATOR};

pub(crate) fn build_scene_json(
    parts: &[RichGlbNodePart<'_>],
    mesh_accs: &[MeshAcc],
    clips: &[ClipMeta<'_>],
    buf: &BinBuf,
    bin_raw_len: usize,
) -> Result<String, GltfError> {
    let mut out = String::new();
    let air_ver = air_format_string();
    let section_kind = SectionKind::MeshBlob.as_u16();
    out.push_str("{\"asset\":{\"version\":\"2.0\",\"generator\":");
    escape_json_string(GENERATOR, &mut out)?;
    out.push_str(",\"extras\":{\"airFormat\":");
    escape_json_string(&air_ver, &mut out)?;
    fmt(
        &mut out,
        format_args!(",\"airSectionKind\":{section_kind}}}}},\"scene\":0,\"scenes\":[{{\"nodes\":["),
    )?;
    for i in 0..parts.len() {
        sep(&mut out, i);
        fmt(&mut out, format_args!("{i}"))?;
    }
    out.push_str("]}],\"nodes\":[");
    for (i, p) in parts.iter().enumerate() {
        sep(&mut out, i);
        write_node(&mut out, i, p)?;
    }
    out.push_str("],\"materials\":[");
    for (i, p) in parts.iter().enumerate() {
        sep(&mut out, i);
        write_mat(&mut out, &p.base.material)?;
    }
    out.push_str("],\"meshes\":[");
    for (i, (p, a)) in parts.iter().zip(mesh_accs).enumerate() {
        sep(&mut out, i);
        out.push_str("{\"name\":");
        escape_json_string(&p.base.name, &mut out)?;
        fmt(
            &mut out,
            format_args!(
                ",\"primitives\":[{{\"attributes\":{{\"POSITION\":{},\"NORMAL\":{}",
                a.pos, a.nrm
            ),
        )?;
        if let Some(s) = a.stress {
            fmt(&mut out, format_args!(",\"_ARC_STRESS\":{s}"))?;
        }
        if let Some(q) = a.quality {
            fmt(&mut out, format_args!(",\"_ARC_QUALITY\":{q}"))?;
        }
        fmt(
            &mut out,
            format_args!(
                "}},\"indices\":{},\"material\":{i},\"mode\":{MODE_TRIANGLES}}}]}}",
                a.idx
            ),
        )?;
    }
    out.push(']');
    if !clips.is_empty() {
        out.push_str(",\"animations\":[");
        for (i, c) in clips.iter().enumerate() {
            sep(&mut out, i);
            write_clip(&mut out, c)?;
        }
        out.push(']');
    }
    out.push_str(",\"accessors\":[");
    for (i, a) in buf.accessors.iter().enumerate() {
        sep(&mut out, i);
        fmt(
            &mut out,
            format_args!(
                "{{\"bufferView\":{},\"componentType\":{},\"count\":{},\"type\":\"{}\"",
                a.view, a.component_type, a.count, a.kind
            ),
        )?;
        if let Some((ref mn, ref mx)) = a.bounds {
            out.push_str(",\"min\":");
            write_f32_arr(&mut out, mn)?;
            out.push_str(",\"max\":");
            write_f32_arr(&mut out, mx)?;
        }
        out.push('}');
    }
    out.push_str("],\"bufferViews\":[");
    for (i, v) in buf.views.iter().enumerate() {
        sep(&mut out, i);
        fmt(
            &mut out,
            format_args!(
                "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}",
                v.offset, v.length
            ),
        )?;
        if let Some(t) = v.target {
            fmt(&mut out, format_args!(",\"target\":{t}"))?;
        }
        out.push('}');
    }
    fmt(&mut out, format_args!("],\"buffers\":[{{\"byteLength\":{bin_raw_len}}}]}}"))?;
    Ok(out)
}

fn write_node(out: &mut String, idx: usize, part: &RichGlbNodePart<'_>) -> Result<(), GltfError> {
    let p = &part.base;
    let tr = zup_to_yup_vec3(p.translation);
    let rot = zup_to_yup_quat(p.rotation_xyzw);
    let sc = zup_to_yup_scale(p.scale);
    out.push_str("{\"name\":");
    escape_json_string(&p.name, out)?;
    fmt(out, format_args!(",\"mesh\":{idx},\"translation\":"))?;
    write_f32_arr(out, &tr)?;
    out.push_str(",\"rotation\":");
    write_f32_arr(out, &rot)?;
    out.push_str(",\"scale\":");
    write_f32_arr(out, &sc)?;
    out.push_str(",\"extras\":{\"topo_id\":");
    escape_json_string(&p.topo_id.to_hex(), out)?;
    if let Some(ref src) = p.source_file {
        out.push_str(",\"source_file\":");
        escape_json_string(src, out)?;
    }
    if let Some(line) = p.source_line {
        fmt(out, format_args!(",\"source_line\":{line}"))?;
    }
    write_extras(out, &part.extras)?;
    out.push_str("}}");
    Ok(())
}

fn write_extras(out: &mut String, extras: &[(String, GlbExtraVal)]) -> Result<(), GltfError> {
    for (key, val) in extras {
        match val {
            GlbExtraVal::Float(v) => {
                if !v.is_finite() {
                    continue;
                }
                out.push(',');
                escape_json_string(key, out)?;
                fmt(out, format_args!(":{}", normalize_f64_zero(*v)))?;
            }
            GlbExtraVal::Int(v) => {
                out.push(',');
                escape_json_string(key, out)?;
                fmt(out, format_args!(":{v}"))?;
            }
            GlbExtraVal::Bool(v) => {
                out.push(',');
                escape_json_string(key, out)?;
                fmt(out, format_args!(":{v}"))?;
            }
            GlbExtraVal::Str(s) => {
                out.push(',');
                escape_json_string(key, out)?;
                out.push(':');
                escape_json_string(s, out)?;
            }
        }
    }
    Ok(())
}

fn write_mat(out: &mut String, m: &PbrMaterial) -> Result<(), GltfError> {
    out.push_str("{\"name\":");
    escape_json_string(&m.name, out)?;
    out.push_str(",\"pbrMetallicRoughness\":{\"baseColorFactor\":");
    write_f32_arr(out, &m.base_color)?;
    fmt(
        out,
        format_args!(
            ",\"metallicFactor\":{},\"roughnessFactor\":{}}}",
            normalize_f32(m.metallic),
            normalize_f32(m.roughness)
        ),
    )?;
    if m.base_color[3] < 1.0 {
        out.push_str(",\"alphaMode\":\"BLEND\"");
    }
    out.push_str(",\"emissiveFactor\":");
    write_f32_arr(out, &m.emissive)?;
    fmt(out, format_args!(",\"doubleSided\":{},\"extras\":{{\"finish\":", m.double_sided))?;
    escape_json_string(m.finish.as_str(), out)?;
    out.push_str("}}");
    Ok(())
}

fn write_clip(out: &mut String, c: &ClipMeta<'_>) -> Result<(), GltfError> {
    out.push_str("{\"name\":");
    escape_json_string(c.name, out)?;
    out.push_str(",\"samplers\":[");
    for (i, t) in c.tracks.iter().enumerate() {
        sep(out, i);
        fmt(
            out,
            format_args!(
                "{{\"input\":{},\"interpolation\":\"LINEAR\",\"output\":{}}}",
                t.input, t.output
            ),
        )?;
    }
    out.push_str("],\"channels\":[");
    for (i, t) in c.tracks.iter().enumerate() {
        sep(out, i);
        fmt(
            out,
            format_args!(
                "{{\"sampler\":{i},\"target\":{{\"node\":{},\"path\":\"{}\"}}}}",
                t.node, t.path
            ),
        )?;
    }
    out.push_str("]}");
    Ok(())
}

fn write_f32_arr(out: &mut String, vals: &[f32]) -> Result<(), GltfError> {
    out.push('[');
    for (i, &v) in vals.iter().enumerate() {
        sep(out, i);
        fmt(out, format_args!("{}", normalize_f32(v)))?;
    }
    out.push(']');
    Ok(())
}

fn fmt(out: &mut String, args: std::fmt::Arguments<'_>) -> Result<(), GltfError> {
    out.write_fmt(args).map_err(|err| GltfError::Format(err.to_string()))
}

fn sep(out: &mut String, idx: usize) {
    if idx > 0 {
        out.push(',');
    }
}
