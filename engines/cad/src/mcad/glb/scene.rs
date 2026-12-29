use arc_kernel::geom::TopoId;
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::GltfError;
use crate::mcad::glb::anim::{
    check_unit_quat, convert_track_values_yup, f64_to_f32_clamped, validate_clip, zup_to_yup_vec3,
    AnimClip,
};
use crate::mcad::glb::codec::{
    validate_glb, GLB_CHUNK_BIN, GLB_CHUNK_HEADER_SIZE, GLB_CHUNK_JSON, GLB_HEADER_SIZE,
    GLB_MAGIC, GLB_VERSION,
};
use crate::mcad::glb::scene_json::build_scene_json;
use crate::mcad::material::PbrMaterial;
use crate::mcad::num::{f64_to_f32_finite, normalize_f32, validate_name};

const COMPONENT_FLOAT: u32 = 5126;
const COMPONENT_UINT: u32 = 5125;
const TARGET_ARRAY: u32 = 34962;
const TARGET_INDEX: u32 = 34963;
pub(crate) const MODE_TRIANGLES: u32 = 4;

#[derive(Debug, Clone)]
pub struct GlbNodePart<'a> {
    pub name: String,
    pub mesh: &'a TriMesh,
    pub material: PbrMaterial,
    pub translation: [f32; 3],
    pub rotation_xyzw: [f32; 4],
    pub scale: [f32; 3],
    pub topo_id: TopoId,
    pub source_file: Option<String>,
    pub source_line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GlbExtraVal {
    Float(f64),
    Int(i64),
    Bool(bool),
    Str(String),
}

#[derive(Debug, Clone)]
pub struct RichGlbNodePart<'a> {
    pub base: GlbNodePart<'a>,
    pub vertex_stress: Option<&'a [f32]>,
    pub vertex_quality: Option<&'a [f32]>,
    pub extras: Vec<(String, GlbExtraVal)>,
}

pub(crate) struct ViewMeta {
    pub(crate) offset: usize,
    pub(crate) length: usize,
    pub(crate) target: Option<u32>,
}

pub(crate) struct AccessorMeta {
    pub(crate) view: usize,
    pub(crate) component_type: u32,
    pub(crate) count: usize,
    pub(crate) kind: &'static str,
    pub(crate) bounds: Option<(Vec<f32>, Vec<f32>)>,
}

#[derive(Default)]
pub(crate) struct BinBuf {
    pub(crate) bin: Vec<u8>,
    pub(crate) views: Vec<ViewMeta>,
    pub(crate) accessors: Vec<AccessorMeta>,
}

#[derive(Clone, Copy)]
struct ViewSpec {
    stride: usize,
    kind: &'static str,
    with_bounds: bool,
    target: Option<u32>,
}

pub(crate) struct MeshAcc {
    pub(crate) pos: usize,
    pub(crate) nrm: usize,
    pub(crate) idx: usize,
    pub(crate) stress: Option<usize>,
    pub(crate) quality: Option<usize>,
}

pub(crate) struct TrackAcc {
    pub(crate) node: usize,
    pub(crate) path: &'static str,
    pub(crate) input: usize,
    pub(crate) output: usize,
}

pub(crate) struct ClipMeta<'a> {
    pub(crate) name: &'a str,
    pub(crate) tracks: Vec<TrackAcc>,
}

pub fn encode_glb_scene(parts: &[GlbNodePart<'_>], clips: &[AnimClip]) -> Result<Vec<u8>, GltfError> {
    let rich: Vec<RichGlbNodePart<'_>> = parts
        .iter()
        .cloned()
        .map(|base| RichGlbNodePart {
            base,
            vertex_stress: None,
            vertex_quality: None,
            extras: Vec::new(),
        })
        .collect();
    encode_glb_rich_scene(&rich, clips)
}

pub fn encode_glb_rich_scene(
    parts: &[RichGlbNodePart<'_>],
    clips: &[AnimClip],
) -> Result<Vec<u8>, GltfError> {
    if parts.is_empty() {
        return Err(GltfError::EmptyMesh);
    }
    validate_inputs(parts, clips)?;

    let mut buf = BinBuf::default();
    let mut mesh_accs: Vec<MeshAcc> = Vec::with_capacity(parts.len());

    let scalar_attr = ViewSpec {
        stride: 1,
        kind: "SCALAR",
        with_bounds: true,
        target: Some(TARGET_ARRAY),
    };
    for part in parts {
        let (pos, nrm, idx) = write_mesh_buffers(part.base.mesh, &mut buf)?;
        let stress = match part.vertex_stress {
            Some(vals) => Some(write_f32_view(vals, scalar_attr, &mut buf)?),
            None => None,
        };
        let quality = match part.vertex_quality {
            Some(vals) => Some(write_f32_view(vals, scalar_attr, &mut buf)?),
            None => None,
        };
        mesh_accs.push(MeshAcc { pos, nrm, idx, stress, quality });
    }

    let mut clip_metas: Vec<ClipMeta<'_>> = Vec::with_capacity(clips.len());
    for clip in clips {
        let mut tracks = Vec::with_capacity(clip.tracks.len());
        for track in &clip.tracks {
            let input = write_f32_view(
                &track.times_s,
                ViewSpec { stride: 1, kind: "SCALAR", with_bounds: true, target: None },
                &mut buf,
            )?;
            let yup_values = convert_track_values_yup(track.kind, &track.values);
            let gltf_type = track.kind.gltf_type();
            let output = write_f32_view(
                &yup_values,
                ViewSpec {
                    stride: track.kind.stride(),
                    kind: gltf_type,
                    with_bounds: false,
                    target: (gltf_type != "SCALAR").then_some(TARGET_ARRAY),
                },
                &mut buf,
            )?;
            tracks.push(TrackAcc { node: track.node_index, path: track.kind.path(), input, output });
        }
        clip_metas.push(ClipMeta { name: &clip.name, tracks });
    }

    let bin_raw_len = buf.bin.len();
    let bin_padded_len = align4(bin_raw_len)?;
    buf.bin.resize(bin_padded_len, 0_u8);

    let json = build_scene_json(parts, &mesh_accs, &clip_metas, &buf, bin_raw_len)?;
    let mut json_bytes = json.into_bytes();
    let json_padded_len = align4(json_bytes.len())?;
    json_bytes.resize(json_padded_len, b' ');

    let total_len = GLB_HEADER_SIZE
        .checked_add(GLB_CHUNK_HEADER_SIZE)
        .and_then(|v| v.checked_add(json_padded_len))
        .and_then(|v| v.checked_add(GLB_CHUNK_HEADER_SIZE))
        .and_then(|v| v.checked_add(bin_padded_len))
        .ok_or(GltfError::IntegerOverflow { field: "glb total byte length" })?;

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC);
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&to_u32(total_len, "glb total length")?.to_le_bytes());
    out.extend_from_slice(&to_u32(json_padded_len, "glb json length")?.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&to_u32(bin_padded_len, "glb bin length")?.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&buf.bin);
    let _summary = validate_glb(&out)?;
    Ok(out)
}

fn validate_scalar_attr(
    values: &[f32],
    vertex_count: usize,
    attr: &'static str,
) -> Result<(), GltfError> {
    if values.len() != vertex_count {
        return Err(GltfError::Format(format!(
            "{attr} length {} does not match vertex count {vertex_count}",
            values.len()
        )));
    }
    for &v in values {
        if !v.is_finite() {
            return Err(GltfError::NonFiniteCoordinate { value: f64::from(v) });
        }
    }
    Ok(())
}

fn validate_inputs(parts: &[RichGlbNodePart<'_>], clips: &[AnimClip]) -> Result<(), GltfError> {
    for part in parts {
        let base = &part.base;
        validate_name(&base.name)?;
        base.mesh.validate_buffers()?;
        if base.mesh.triangle_count() == 0 {
            return Err(GltfError::EmptyMesh);
        }
        base.material.validate()?;
        if let Some(ref src) = base.source_file {
            validate_name(src)?;
        }
        for v in base.translation.into_iter().chain(base.scale) {
            if !v.is_finite() {
                return Err(GltfError::NonFiniteCoordinate { value: f64::from(v) });
            }
        }
        check_unit_quat(base.rotation_xyzw, &base.name, "node rotation must be unit quaternion")?;
        let vc = base.mesh.vertex_count();
        if let Some(stress) = part.vertex_stress {
            validate_scalar_attr(stress, vc, "_ARC_STRESS")?;
        }
        if let Some(quality) = part.vertex_quality {
            validate_scalar_attr(quality, vc, "_ARC_QUALITY")?;
        }
    }
    for clip in clips {
        validate_clip(clip, parts.len())?;
    }
    Ok(())
}

fn write_mesh_buffers(mesh: &TriMesh, buf: &mut BinBuf) -> Result<(usize, usize, usize), GltfError> {
    let (vc, tc) = (mesh.vertex_count(), mesh.triangle_count());
    let idx_count = tc.checked_mul(3).ok_or(GltfError::IntegerOverflow { field: "glb index count" })?;
    let mut pos = Vec::with_capacity(vc.saturating_mul(3));
    let mut nacc = vec![[0.0_f64; 3]; vc];
    for vi in 0..vc {
        let p = mesh.vertex(to_u32(vi, "glb vertex index")?)?;
        let yup = zup_to_yup_vec3([
            f64_to_f32_finite(p.x)?,
            f64_to_f32_finite(p.y)?,
            f64_to_f32_finite(p.z)?,
        ]);
        pos.extend_from_slice(&yup);
    }
    let mut ibytes = Vec::with_capacity(idx_count.saturating_mul(4));
    for ti in 0..tc {
        let Some(&tri) = mesh.indices.get(ti) else { return Err(GltfError::EmptyMesh); };
        let mut pts = [[0.0_f64; 3]; 3];
        for (slot, &vi) in tri.iter().enumerate() {
            if usize::try_from(vi).ok().ok_or(GltfError::IntegerOverflow { field: "glb index" })? >= vc {
                return Err(GltfError::IndexOutOfBounds { index: vi, vertex_count: vc });
            }
            let p = mesh.vertex(vi)?;
            if let Some(dst) = pts.get_mut(slot) { *dst = [p.x, p.z, -p.y]; }
            ibytes.extend_from_slice(&vi.to_le_bytes());
        }
        let e1 = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
        let e2 = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        for &vi in &tri {
            if let Ok(k) = usize::try_from(vi) && let Some(a) = nacc.get_mut(k) {
                a[0] += n[0]; a[1] += n[1]; a[2] += n[2];
            }
        }
    }
    let mut nrms = Vec::with_capacity(vc.saturating_mul(3));
    for a in nacc {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if l > 0.0 && l.is_finite() {
            nrms.extend_from_slice(&[f64_to_f32_clamped(a[0] / l), f64_to_f32_clamped(a[1] / l), f64_to_f32_clamped(a[2] / l)]);
        } else {
            nrms.extend_from_slice(&[0.0, 1.0, 0.0]);
        }
    }
    let pos_acc = write_f32_view(
        &pos,
        ViewSpec { stride: 3, kind: "VEC3", with_bounds: true, target: Some(TARGET_ARRAY) },
        buf,
    )?;
    let nrm_acc = write_f32_view(
        &nrms,
        ViewSpec { stride: 3, kind: "VEC3", with_bounds: false, target: Some(TARGET_ARRAY) },
        buf,
    )?;
    let idx_view = buf.views.len();
    let idx_start = buf.bin.len();
    buf.bin.extend_from_slice(&ibytes);
    buf.views.push(ViewMeta { offset: idx_start, length: ibytes.len(), target: Some(TARGET_INDEX) });
    let idx_acc = buf.accessors.len();
    buf.accessors.push(AccessorMeta {
        view: idx_view,
        component_type: COMPONENT_UINT,
        count: idx_count,
        kind: "SCALAR",
        bounds: None,
    });
    Ok((pos_acc, nrm_acc, idx_acc))
}

fn write_f32_view(values: &[f32], spec: ViewSpec, buf: &mut BinBuf) -> Result<usize, GltfError> {
    let offset = buf.bin.len();
    for &v in values {
        buf.bin.extend_from_slice(&normalize_f32(v).to_le_bytes());
    }
    let length = buf
        .bin
        .len()
        .checked_sub(offset)
        .ok_or(GltfError::IntegerOverflow { field: "buffer view length" })?;
    let view = buf.views.len();
    buf.views.push(ViewMeta { offset, length, target: spec.target });
    let count = values
        .len()
        .checked_div(spec.stride)
        .ok_or(GltfError::IntegerOverflow { field: "accessor stride" })?;
    let bounds = if spec.with_bounds && count > 0 {
        let mut mins = vec![0.0_f32; spec.stride];
        let mut maxs = vec![0.0_f32; spec.stride];
        for i in 0..count {
            for c in 0..spec.stride {
                if let (Some(&val), Some(mn), Some(mx)) =
                    (values.get(i * spec.stride + c), mins.get_mut(c), maxs.get_mut(c))
                {
                    let n = normalize_f32(val);
                    if i == 0 {
                        *mn = n;
                        *mx = n;
                    } else {
                        *mn = mn.min(n);
                        *mx = mx.max(n);
                    }
                }
            }
        }
        Some((mins, maxs))
    } else {
        None
    };
    let acc_idx = buf.accessors.len();
    buf.accessors.push(AccessorMeta {
        view,
        component_type: COMPONENT_FLOAT,
        count,
        kind: spec.kind,
        bounds,
    });
    Ok(acc_idx)
}

fn align4(value: usize) -> Result<usize, GltfError> {
    let rem = value % 4;
    if rem == 0 {
        Ok(value)
    } else {
        value.checked_add(4 - rem).ok_or(GltfError::IntegerOverflow { field: "align4" })
    }
}

fn to_u32(val: usize, field: &'static str) -> Result<u32, GltfError> {
    u32::try_from(val).ok().ok_or(GltfError::IntegerOverflow { field })
}
