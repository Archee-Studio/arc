use std::collections::HashMap;
use std::fmt::Write;

use arc_compiler::air::SectionKind;

use crate::mcad::error::GltfError;
use crate::mcad::glb::anim::{zup_to_yup_quat, zup_to_yup_scale, zup_to_yup_vec3};
use crate::mcad::glb::scene::{
    BinBuf, ClipMeta, GlbExtraVal, MeshAcc, RichGlbNodePart, MODE_TRIANGLES,
};
use crate::mcad::material::{PbrMaterial, SurfaceFinish};
use crate::mcad::num::{escape_json_string, normalize_f32, normalize_f64_zero};
use crate::mcad::{air_format_string, GENERATOR};

#[derive(Hash, PartialEq, Eq)]
struct MatKey<'a> {
    name: &'a str,
    base_color: [u32; 4],
    metallic: u32,
    roughness: u32,
    emissive: [u32; 3],
    double_sided: bool,
    finish: SurfaceFinish,
}

fn mat_key(m: &PbrMaterial) -> MatKey<'_> {
    MatKey {
        name: &m.name,
        base_color: [
            normalize_f32(m.base_color[0]).to_bits(),
            normalize_f32(m.base_color[1]).to_bits(),
            normalize_f32(m.base_color[2]).to_bits(),
            normalize_f32(m.base_color[3]).to_bits(),
        ],
        metallic: normalize_f32(m.metallic).to_bits(),
        roughness: normalize_f32(m.roughness).to_bits(),
        emissive: [
            normalize_f32(m.emissive[0]).to_bits(),
            normalize_f32(m.emissive[1]).to_bits(),
            normalize_f32(m.emissive[2]).to_bits(),
        ],
        double_sided: m.double_sided,
        finish: m.finish,
    }
}

fn dedup_materials<'a>(parts: &'a [RichGlbNodePart<'_>]) -> (Vec<&'a PbrMaterial>, Vec<usize>) {
    let mut map: HashMap<MatKey<'a>, usize> = HashMap::new();
    let mut unique = Vec::new();
    let mut indices = Vec::with_capacity(parts.len());
    for p in parts {
        let key = mat_key(&p.base.material);
        let idx = match map.get(&key).copied() {
            Some(existing) => existing,
            None => {
                let next = unique.len();
                unique.push(&p.base.material);
                let _ = map.insert(key, next);
                next
            }
        };
        indices.push(idx);
    }
    (unique, indices)
}

struct GroupNode {
    name: String,
    children: Vec<usize>,
}

fn build_dot_hierarchy(parts: &[RichGlbNodePart<'_>]) -> (Vec<usize>, Vec<GroupNode>) {
    let n = parts.len();
    if n <= 1 {
        return ((0..n).collect(), Vec::new());
    }
    let mut prefix_counts: HashMap<&str, usize> = HashMap::new();
    for p in parts {
        if let Some((prefix, _)) = p.base.name.rsplit_once('.') {
            *prefix_counts.entry(prefix).or_insert(0) += 1;
        }
    }
    let has_shared = prefix_counts.values().any(|&c| c > 1);
    if !has_shared {
        return ((0..n).collect(), Vec::new());
    }
    let leaf_names: HashMap<&str, usize> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.base.name.as_str(), i))
        .collect();
    let mut groups: Vec<GroupNode> = Vec::new();
    let mut group_idx_by_name: HashMap<String, usize> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut has_parent = vec![false; n];
    for (i, p) in parts.iter().enumerate() {
        let Some((prefix, _)) = p.base.name.rsplit_once('.') else {
            continue;
        };
        if leaf_names.contains_key(prefix) {
            continue;
        }
        let mut child_node = i;
        let mut cur_prefix = prefix;
        if let Some(slot) = has_parent.get_mut(i) {
            *slot = true;
        }
        loop {
            let g_pos = if let Some(&pos) = group_idx_by_name.get(cur_prefix) {
                pos
            } else {
                let pos = groups.len();
                groups.push(GroupNode {
                    name: cur_prefix.to_owned(),
                    children: Vec::new(),
                });
                let _ = group_idx_by_name.insert(cur_prefix.to_owned(), pos);
                pos
            };
            let g_node_idx = n + g_pos;
            if let Some(g) = groups.get_mut(g_pos)
                && !g.children.contains(&child_node)
            {
                g.children.push(child_node);
            }
            if let Some((upper, _)) = cur_prefix.rsplit_once('.')
                && !leaf_names.contains_key(upper)
            {
                child_node = g_node_idx;
                cur_prefix = upper;
            } else {
                if !roots.contains(&g_node_idx) {
                    roots.push(g_node_idx);
                }
                break;
            }
        }
    }
    for (i, &parented) in has_parent.iter().enumerate() {
        if !parented {
            roots.push(i);
        }
    }
    (roots, groups)
}

pub(crate) fn build_scene_json(
    parts: &[RichGlbNodePart<'_>],
    mesh_accs: &[MeshAcc],
    clips: &[ClipMeta<'_>],
    buf: &BinBuf,
    bin_raw_len: usize,
) -> Result<String, GltfError> {
    let (unique_mats, mat_indices) = dedup_materials(parts);
    let (roots, groups) = build_dot_hierarchy(parts);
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
    for (i, &r) in roots.iter().enumerate() {
        sep(&mut out, i);
        fmt(&mut out, format_args!("{r}"))?;
    }
    out.push_str("]}],\"nodes\":[");
    for (i, p) in parts.iter().enumerate() {
        sep(&mut out, i);
        write_node(&mut out, i, p)?;
    }
    for (gi, g) in groups.iter().enumerate() {
        sep(&mut out, parts.len() + gi);
        out.push_str("{\"name\":");
        escape_json_string(&g.name, &mut out)?;
        out.push_str(",\"children\":[");
        for (ci, &child) in g.children.iter().enumerate() {
            sep(&mut out, ci);
            fmt(&mut out, format_args!("{child}"))?;
        }
        out.push_str("]}");
    }
    out.push_str("],\"materials\":[");
    for (i, m) in unique_mats.iter().enumerate() {
        sep(&mut out, i);
        write_mat(&mut out, m)?;
    }
    out.push_str("],\"meshes\":[");
    for (i, ((p, a), &mi)) in parts.iter().zip(mesh_accs).zip(&mat_indices).enumerate() {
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
                "}},\"indices\":{},\"material\":{mi},\"mode\":{MODE_TRIANGLES}}}]}}",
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
