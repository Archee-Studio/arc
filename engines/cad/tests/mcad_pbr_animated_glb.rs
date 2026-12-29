mod mcad_common;
use mcad_common as common;

use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_cad::mcad::{
    build_cutaway_clip, build_explode_clip, build_spin_track, encode_glb_scene, AnimChannelKind,
    AnimClip, AnimTrack, GlbNodePart, GltfError, PbrMaterial, SurfaceFinish,
};
use arc_kernel::mesh::{tessellate_solid, TessOptions, TriMesh};
use common::{approx, extract_chunks, read_f32_le, JsonVal};

fn make_gearbox_meshes() -> Result<([TriMesh; 4], [TopoId; 4]), String> {
    let mut arena = BrepArena::new();
    let housing = arena
        .make_box("gearbox.housing", Vec3::new(0.18, 0.14, 0.12), Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let gear = arena
        .make_cylinder("gearbox.helical_gear", 0.045, 0.025, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let worm = arena
        .make_cylinder("gearbox.worm_wheel", 0.038, 0.022, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let seal = arena
        .make_tube("gearbox.lip_seal", 0.015, 0.028, 0.008, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;

    let topos = [
        arena.solid(housing).map_err(|e| e.to_string())?.topo.id,
        arena.solid(gear).map_err(|e| e.to_string())?.topo.id,
        arena.solid(worm).map_err(|e| e.to_string())?.topo.id,
        arena.solid(seal).map_err(|e| e.to_string())?.topo.id,
    ];
    let opts = TessOptions::default();
    let meshes = [
        tessellate_solid(&arena, housing, opts).map_err(|e| e.to_string())?,
        tessellate_solid(&arena, gear, opts).map_err(|e| e.to_string())?,
        tessellate_solid(&arena, worm, opts).map_err(|e| e.to_string())?,
        tessellate_solid(&arena, seal, opts).map_err(|e| e.to_string())?,
    ];
    Ok((meshes, topos))
}

fn node_part<'a>(
    name: &str,
    mesh: &'a TriMesh,
    mat: PbrMaterial,
    translation: [f32; 3],
    topo_id: TopoId,
    line: Option<u32>,
) -> GlbNodePart<'a> {
    GlbNodePart {
        name: name.to_owned(),
        mesh,
        material: mat,
        translation,
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
        topo_id,
        source_file: line.map(|_| "gearbox.arcl".to_owned()),
        source_line: line,
    }
}

fn verify_animations(
    anims: &[JsonVal],
    accessors: &[JsonVal],
    views: &[JsonVal],
    bin: &[u8],
    node_count: usize,
) -> Result<(), String> {
    let expected = ["motion", "explode", "cutaway"];
    if anims.len() != expected.len() {
        return Err(format!("expected 3 animations, got {}", anims.len()));
    }
    for (ai, &name) in expected.iter().enumerate() {
        let anim = anims.get(ai).ok_or("missing anim")?;
        if anim.get("name")?.as_str()? != name {
            return Err(format!("expected anim {name}"));
        }
        let samplers = anim.get("samplers")?.as_arr()?;
        let channels = anim.get("channels")?.as_arr()?;
        if samplers.is_empty() || samplers.len() != channels.len() {
            return Err(format!("anim {name} sampler/channel mismatch"));
        }
        for sampler in samplers {
            if sampler.get("interpolation")?.as_str()? != "LINEAR" {
                return Err(format!("anim {name} sampler not LINEAR"));
            }
            let in_acc = accessors.get(sampler.get("input")?.as_usize()?).ok_or("bad input")?;
            let out_acc = accessors.get(sampler.get("output")?.as_usize()?).ok_or("bad output")?;
            let _ = (in_acc.get("min")?, in_acc.get("max")?);
            if in_acc.get("type")?.as_str()? != "SCALAR" {
                return Err("input accessor must be SCALAR".to_owned());
            }
            let count = in_acc.get("count")?.as_usize()?;
            if out_acc.get("count")?.as_usize()? != count {
                return Err("sampler input/output count mismatch".to_owned());
            }
            let in_view = views.get(in_acc.get("bufferView")?.as_usize()?).ok_or("bad in view")?;
            let in_base = in_view.get("byteOffset")?.as_usize()?;
            let mut prev: Option<f32> = None;
            for k in 0..count {
                let t = read_f32_le(bin, in_base + k * 4)?;
                if t < 0.0 || !t.is_finite() || prev.is_some_and(|p| t <= p) {
                    return Err(format!("invalid keyframe time {t} in {name}"));
                }
                prev = Some(t);
            }
            if name == "motion" {
                if out_acc.get("type")?.as_str()? != "VEC4" {
                    return Err("motion output must be VEC4".to_owned());
                }
                let out_view = views.get(out_acc.get("bufferView")?.as_usize()?).ok_or("bad view")?;
                let base = out_view.get("byteOffset")?.as_usize()?;
                for k in 0..count {
                    let off = base + k * 16;
                    let qx = f64::from(read_f32_le(bin, off)?);
                    let qy = f64::from(read_f32_le(bin, off + 4)?);
                    let qz = f64::from(read_f32_le(bin, off + 8)?);
                    let qw = f64::from(read_f32_le(bin, off + 12)?);
                    if !approx((qx * qx + qy * qy + qz * qz + qw * qw).sqrt(), 1.0, 1e-4) {
                        return Err(format!("non-unit quat in motion sample {k}"));
                    }
                }
            }
        }
        for channel in channels {
            if channel.get("sampler")?.as_usize()? >= samplers.len() {
                return Err("channel sampler out of bounds".to_owned());
            }
            let target = channel.get("target")?;
            if target.get("node")?.as_usize()? >= node_count {
                return Err("channel target node out of bounds".to_owned());
            }
            let path = target.get("path")?.as_str()?;
            if !matches!(path, "translation" | "rotation" | "scale") {
                return Err(format!("unexpected channel path {path}"));
            }
        }
    }
    Ok(())
}

#[test]
fn gearbox_pbr_scene_emits_all_three_clips_and_reproduces_deterministically() -> Result<(), String> {
    let (meshes, topos) = make_gearbox_meshes()?;
    let parts = vec![
        node_part("housing", &meshes[0], PbrMaterial::from_engineering_name("GX15", None), [0.0, 0.0, 0.0], topos[0], Some(12)),
        node_part("helical_gear", &meshes[1], PbrMaterial::from_engineering_name("C45", Some(SurfaceFinish::Machined)), [0.0, 0.0, 0.02], topos[1], Some(28)),
        node_part("worm_wheel", &meshes[2], PbrMaterial::from_engineering_name("CuSn10P", None), [0.055, 0.0, 0.02], topos[2], Some(45)),
        node_part("lip_seal", &meshes[3], PbrMaterial::from_engineering_name("NBR", None), [0.0, 0.0, 0.06], topos[3], Some(61)),
    ];

    let motion = AnimClip {
        name: "motion".to_owned(),
        tracks: vec![
            build_spin_track(1, [0.0, 0.0, 1.0], std::f32::consts::TAU, 2.0, 16),
            build_spin_track(2, [0.0, 1.0, 0.0], std::f32::consts::PI, 2.0, 16),
        ],
    };
    let explode = build_explode_clip(
        &parts,
        &[[0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        &[0.12, 0.08, 0.09, 0.14],
        1.5,
    );
    let cutaway = build_cutaway_clip(&[0], [0.0, 0.18, 0.0], 1.0);
    let clips = vec![motion, explode, cutaway];

    let glb_a = encode_glb_scene(&parts, &clips).map_err(|e| e.to_string())?;
    let glb_b = encode_glb_scene(&parts, &clips).map_err(|e| e.to_string())?;
    if glb_a != glb_b {
        return Err("glb scene encoding is not deterministic".to_owned());
    }

    let (doc, bin) = extract_chunks(&glb_a)?;
    let materials = doc.get("materials")?.as_arr()?;
    if materials.len() != 4 {
        return Err(format!("expected 4 materials, got {}", materials.len()));
    }
    let expected_mats = [
        (0.55, 0.68, "as_cast"),
        (0.94, 0.22, "machined"),
        (0.92, 0.26, "machined"),
        (0.0, 0.85, "matte"),
    ];
    for (idx, (metal, rough, finish)) in expected_mats.iter().enumerate() {
        let mat = materials.get(idx).ok_or("missing material")?;
        let pbr = mat.get("pbrMetallicRoughness")?;
        if !approx(pbr.get("metallicFactor")?.as_num()?, *metal, 1e-4)
            || !approx(pbr.get("roughnessFactor")?.as_num()?, *rough, 1e-4)
        {
            return Err(format!("material {idx} pbr mismatch"));
        }
        let color = pbr.get("baseColorFactor")?.as_arr()?;
        if approx(color.first().ok_or("r")?.as_num()?, 0.5, 1e-3)
            && approx(color.get(1).ok_or("g")?.as_num()?, 0.5, 1e-3)
            && approx(color.get(2).ok_or("b")?.as_num()?, 0.5, 1e-3)
        {
            return Err(format!("material {idx} fell back to flat grey"));
        }
        if mat.get("extras")?.get("finish")?.as_str()? != *finish {
            return Err(format!("material {idx} finish mismatch"));
        }
    }

    let nodes = doc.get("nodes")?.as_arr()?;
    if nodes.len() != 4 {
        return Err(format!("expected 4 nodes, got {}", nodes.len()));
    }
    for (idx, &line) in [12_usize, 28, 45, 61].iter().enumerate() {
        let extras = nodes.get(idx).ok_or("missing node")?.get("extras")?;
        if extras.get("topo_id")?.as_str()? != topos.get(idx).ok_or("topo")?.to_hex()
            || extras.get("source_file")?.as_str()? != "gearbox.arcl"
            || extras.get("source_line")?.as_usize()? != line
        {
            return Err(format!("node {idx} extras mismatch"));
        }
    }

    let accessors = doc.get("accessors")?.as_arr()?;
    let views = doc.get("bufferViews")?.as_arr()?;
    let buf_len = doc.get("buffers")?.as_arr()?.first().ok_or("no buf")?.get("byteLength")?.as_usize()?;
    if buf_len > bin.len() {
        return Err("buffer byteLength exceeds bin chunk".to_owned());
    }
    for view in views {
        let off = view.get("byteOffset")?.as_usize()?;
        let len = view.get("byteLength")?.as_usize()?;
        if off % 4 != 0 || off + len > buf_len {
            return Err("invalid bufferView range or alignment".to_owned());
        }
    }
    for acc in accessors {
        if acc.get("bufferView")?.as_usize()? >= views.len() {
            return Err("accessor references missing bufferView".to_owned());
        }
    }

    let meshes_json = doc.get("meshes")?.as_arr()?;
    if meshes_json.len() != 4 {
        return Err("expected 4 meshes".to_owned());
    }
    for (mi, mesh) in meshes_json.iter().enumerate() {
        let prim = mesh.get("primitives")?.as_arr()?.first().ok_or("missing prim")?;
        let attrs = prim.get("attributes")?;
        if prim.get("material")?.as_usize()? != mi
            || attrs.get("POSITION")?.as_usize()? >= accessors.len()
            || attrs.get("NORMAL")?.as_usize()? >= accessors.len()
            || prim.get("indices")?.as_usize()? >= accessors.len()
        {
            return Err(format!("mesh {mi} primitive invalid"));
        }
    }

    verify_animations(doc.get("animations")?.as_arr()?, accessors, views, bin, nodes.len())
}

#[test]
fn engineering_material_presets_and_validation_work() -> Result<(), String> {
    let cases = [
        ("C45", None, SurfaceFinish::Machined),
        ("40Cr", None, SurfaceFinish::Machined),
        ("GX15", None, SurfaceFinish::AsCast),
        ("CuSn10P", None, SurfaceFinish::Machined),
        ("black_oxide", None, SurfaceFinish::BlackOxide),
        ("Ti-6Al-4V", Some(SurfaceFinish::HeatTint), SurfaceFinish::HeatTint),
        ("carbon", None, SurfaceFinish::Glossy),
        ("6061", None, SurfaceFinish::Anodized),
        ("7075", None, SurfaceFinish::Anodized),
        ("FR-4", None, SurfaceFinish::Matte),
        ("NBR", None, SurfaceFinish::Matte),
        ("silicone", None, SurfaceFinish::Matte),
    ];
    for (name, finish_override, expected_finish) in cases {
        let mat = PbrMaterial::from_engineering_name(name, finish_override);
        mat.validate().map_err(|e| e.to_string())?;
        if mat.finish != expected_finish {
            return Err(format!("{name}: expected {expected_finish:?}, got {:?}", mat.finish));
        }
    }
    let mut bad = PbrMaterial::from_engineering_name("C45", None);
    bad.roughness = 1.5;
    if !matches!(bad.validate(), Err(GltfError::InvalidMaterial { .. })) {
        return Err("expected out-of-range roughness rejection".to_owned());
    }
    bad.roughness = f32::NAN;
    if !matches!(bad.validate(), Err(GltfError::InvalidMaterial { .. })) {
        return Err("expected NaN roughness rejection".to_owned());
    }
    Ok(())
}

#[test]
fn scene_encoder_rejects_invalid_animations_and_empty_parts() -> Result<(), String> {
    if !matches!(encode_glb_scene(&[], &[]), Err(GltfError::EmptyMesh)) {
        return Err("expected EmptyMesh for empty parts".to_owned());
    }
    let (meshes, topos) = make_gearbox_meshes()?;
    let parts = vec![node_part("housing", &meshes[0], PbrMaterial::from_engineering_name("GX15", None), [0.0, 0.0, 0.0], topos[0], None)];
    let bad_clips = [
        AnimClip { name: "empty".to_owned(), tracks: vec![] },
        AnimClip {
            name: "bad_node".to_owned(),
            tracks: vec![AnimTrack { node_index: 3, kind: AnimChannelKind::Translation, times_s: vec![0.0, 1.0], values: vec![0.0; 6] }],
        },
        AnimClip {
            name: "bad_time".to_owned(),
            tracks: vec![AnimTrack { node_index: 0, kind: AnimChannelKind::Translation, times_s: vec![1.0, 1.0], values: vec![0.0; 6] }],
        },
        AnimClip {
            name: "bad_quat".to_owned(),
            tracks: vec![AnimTrack { node_index: 0, kind: AnimChannelKind::Rotation, times_s: vec![0.0, 1.0], values: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0] }],
        },
        AnimClip {
            name: "bad_stride".to_owned(),
            tracks: vec![AnimTrack { node_index: 0, kind: AnimChannelKind::Scale, times_s: vec![0.0, 1.0], values: vec![1.0; 4] }],
        },
    ];
    for clip in bad_clips {
        let name = clip.name.clone();
        if !matches!(encode_glb_scene(&parts, &[clip]), Err(GltfError::InvalidAnimation { .. })) {
            return Err(format!("expected InvalidAnimation for {name}"));
        }
    }
    Ok(())
}
