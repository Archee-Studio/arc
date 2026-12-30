mod mcad_common;
use mcad_common as common;

use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};

use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_cad::mcad::{
    build_spin_track, encode_glb, encode_glb_scene, validate_glb, AnimChannelKind, AnimClip,
    AnimTrack, GlbNodePart, PbrMaterial, SurfaceFinish,
};
use arc_kernel::mesh::{tessellate_solid, TessOptions, TriMesh};
use common::{approx, extract_chunks, read_f32_le, read_u32_le, JsonVal};

fn view_offset_and_count(doc: &JsonVal, acc_idx: usize) -> Result<(usize, usize), String> {
    let acc = doc.get("accessors")?.as_arr()?.get(acc_idx).ok_or("missing accessor")?;
    let view = doc
        .get("bufferViews")?
        .as_arr()?
        .get(acc.get("bufferView")?.as_usize()?)
        .ok_or("missing bufferView")?;
    Ok((view.get("byteOffset")?.as_usize()?, acc.get("count")?.as_usize()?))
}

fn read_vec3_buf(doc: &JsonVal, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, String> {
    let (base, count) = view_offset_and_count(doc, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base + i * 12;
        out.push([read_f32_le(bin, off)?, read_f32_le(bin, off + 4)?, read_f32_le(bin, off + 8)?]);
    }
    Ok(out)
}

fn read_vec4_buf(doc: &JsonVal, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 4]>, String> {
    let (base, count) = view_offset_and_count(doc, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base + i * 16;
        out.push([
            read_f32_le(bin, off)?,
            read_f32_le(bin, off + 4)?,
            read_f32_le(bin, off + 8)?,
            read_f32_le(bin, off + 12)?,
        ]);
    }
    Ok(out)
}

fn read_u32_buf(doc: &JsonVal, bin: &[u8], acc_idx: usize) -> Result<Vec<u32>, String> {
    let (base, count) = view_offset_and_count(doc, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(read_u32_le(bin, base + i * 4)?);
    }
    Ok(out)
}

fn json_vec3(val: &JsonVal) -> Result<[f64; 3], String> {
    let a = val.as_arr()?;
    let (Some(x), Some(y), Some(z)) = (a.first(), a.get(1), a.get(2)) else {
        return Err("expected vec3".to_owned());
    };
    Ok([x.as_num()?, y.as_num()?, z.as_num()?])
}

fn json_vec4(val: &JsonVal) -> Result<[f64; 4], String> {
    let a = val.as_arr()?;
    let (Some(x), Some(y), Some(z), Some(w)) = (a.first(), a.get(1), a.get(2), a.get(3)) else {
        return Err("expected vec4".to_owned());
    };
    Ok([x.as_num()?, y.as_num()?, z.as_num()?, w.as_num()?])
}

fn check_v3(got: [f64; 3], want: [f64; 3], tol: f64, label: &str) -> Result<(), String> {
    if approx(got[0], want[0], tol) && approx(got[1], want[1], tol) && approx(got[2], want[2], tol) {
        Ok(())
    } else {
        Err(format!("{label}: expected {want:?}, got {got:?}"))
    }
}

fn check_v4(got: [f64; 4], want: [f64; 4], tol: f64, label: &str) -> Result<(), String> {
    if approx(got[0], want[0], tol)
        && approx(got[1], want[1], tol)
        && approx(got[2], want[2], tol)
        && approx(got[3], want[3], tol)
    {
        Ok(())
    } else {
        Err(format!("{label}: expected {want:?}, got {got:?}"))
    }
}

fn f32_to_f64_v3(v: [f32; 3]) -> [f64; 3] {
    [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
}

fn rotate_by_quat(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

fn make_part<'a>(
    name: &str,
    mesh: &'a TriMesh,
    topo_id: TopoId,
    translation: [f32; 3],
    rotation_xyzw: [f32; 4],
    scale: [f32; 3],
) -> GlbNodePart<'a> {
    GlbNodePart {
        name: name.to_owned(),
        mesh,
        material: PbrMaterial::from_engineering_name("C45", Some(SurfaceFinish::Machined)),
        translation,
        rotation_xyzw,
        scale,
        topo_id,
        source_file: None,
        source_line: None,
    }
}

fn make_top_face_triangle() -> Result<(TriMesh, TopoId), String> {
    let mut mesh = TriMesh::default();
    let topo = TopoId::derive("turbopump.flange", "face.top", "z_plus").map_err(|e| e.to_string())?;
    let v0 = mesh.push_vertex(Vec3::new(0.0, 0.0, 1.0)).map_err(|e| e.to_string())?;
    let v1 = mesh.push_vertex(Vec3::new(1.0, 0.0, 1.0)).map_err(|e| e.to_string())?;
    let v2 = mesh.push_vertex(Vec3::new(0.0, 1.0, 1.0)).map_err(|e| e.to_string())?;
    mesh.push_triangle([v0, v1, v2], topo).map_err(|e| e.to_string())?;
    Ok((mesh, topo))
}

#[test]
fn point_converts_from_cad_zup_to_gltf_yup_in_scene_and_single_mesh() -> Result<(), String> {
    let mut mesh = TriMesh::default();
    let topo = TopoId::derive("injector.bracket", "face.datum", "p123").map_err(|e| e.to_string())?;
    let v0 = mesh.push_vertex(Vec3::new(1.0, 2.0, 3.0)).map_err(|e| e.to_string())?;
    let v1 = mesh.push_vertex(Vec3::new(2.0, 0.0, 3.0)).map_err(|e| e.to_string())?;
    let v2 = mesh.push_vertex(Vec3::new(1.0, 3.0, 3.0)).map_err(|e| e.to_string())?;
    mesh.push_triangle([v0, v1, v2], topo).map_err(|e| e.to_string())?;

    let part = make_part("injector_bracket", &mesh, topo, [0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let scene_glb = encode_glb_scene(&[part], &[]).map_err(|e| e.to_string())?;
    let (scene_doc, scene_bin) = extract_chunks(&scene_glb)?;
    let scene_pts = read_vec3_buf(&scene_doc, scene_bin, 0)?;
    check_v3(f32_to_f64_v3(*scene_pts.first().ok_or("v0")?), [1.0, 3.0, -2.0], 1e-6, "scene v0")?;
    let v1_out = scene_pts.get(1).ok_or("v1")?;
    if v1_out[2].to_bits() != 0 {
        return Err(format!("expected +0.0 for -0.0, got {:#x}", v1_out[2].to_bits()));
    }
    let acc0 = scene_doc.get("accessors")?.as_arr()?.first().ok_or("acc0")?;
    check_v3(json_vec3(acc0.get("min")?)?, [1.0, 3.0, -3.0], 1e-6, "scene min")?;
    check_v3(json_vec3(acc0.get("max")?)?, [2.0, 3.0, 0.0], 1e-6, "scene max")?;

    let single_glb = encode_glb("injector_bracket", &mesh).map_err(|e| e.to_string())?;
    let (single_doc, single_bin) = extract_chunks(&single_glb)?;
    let single_pts = read_vec3_buf(&single_doc, single_bin, 0)?;
    check_v3(f32_to_f64_v3(*single_pts.first().ok_or("sv0")?), [1.0, 3.0, -2.0], 1e-6, "single v0")?;
    let s_acc0 = single_doc.get("accessors")?.as_arr()?.first().ok_or("s_acc0")?;
    check_v3(json_vec3(s_acc0.get("min")?)?, [1.0, 3.0, -3.0], 1e-6, "single min")?;
    check_v3(json_vec3(s_acc0.get("max")?)?, [2.0, 3.0, 0.0], 1e-6, "single max")?;
    Ok(())
}

#[test]
fn top_face_normal_and_ccw_winding_are_preserved_in_yup() -> Result<(), String> {
    let (mesh, topo) = make_top_face_triangle()?;
    let part = make_part("turbopump_flange", &mesh, topo, [0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let glb = encode_glb_scene(&[part], &[]).map_err(|e| e.to_string())?;
    let (doc, bin) = extract_chunks(&glb)?;

    let positions = read_vec3_buf(&doc, bin, 0)?;
    let normals = read_vec3_buf(&doc, bin, 1)?;
    let indices = read_u32_buf(&doc, bin, 2)?;
    if indices != [0, 1, 2] {
        return Err(format!("expected CCW indices [0, 1, 2], got {indices:?}"));
    }
    for (vi, &n) in normals.iter().enumerate() {
        check_v3(f32_to_f64_v3(n), [0.0, 1.0, 0.0], 1e-6, &format!("normal {vi}"))?;
    }

    let (Some(p0), Some(p1), Some(p2)) = (positions.first(), positions.get(1), positions.get(2))
    else {
        return Err("missing vertices".to_owned());
    };
    let e1 = [f64::from(p1[0] - p0[0]), f64::from(p1[1] - p0[1]), f64::from(p1[2] - p0[2])];
    let e2 = [f64::from(p2[0] - p0[0]), f64::from(p2[1] - p0[1]), f64::from(p2[2] - p0[2])];
    let cross = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    check_v3(cross, [0.0, 1.0, 0.0], 1e-6, "recomputed Y-up CCW cross")?;

    let mut arena = BrepArena::new();
    let cyl = arena
        .make_cylinder("injector.pintle_body", 0.02, 0.10, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let cyl_topo = arena.solid(cyl).map_err(|e| e.to_string())?.topo.id;
    let cyl_mesh = tessellate_solid(&arena, cyl, TessOptions::default()).map_err(|e| e.to_string())?;
    let cyl_part = make_part("pintle_body", &cyl_mesh, cyl_topo, [0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let cyl_glb = encode_glb_scene(&[cyl_part], &[]).map_err(|e| e.to_string())?;
    let (cyl_doc, cyl_bin) = extract_chunks(&cyl_glb)?;
    let cyl_pos = read_vec3_buf(&cyl_doc, cyl_bin, 0)?;
    let cyl_idx = read_u32_buf(&cyl_doc, cyl_bin, 2)?;
    let mut vol6 = 0.0_f64;
    for tri in cyl_idx.as_chunks::<3>().0 {
        let i0 = usize::try_from(tri[0]).map_err(|e| e.to_string())?;
        let i1 = usize::try_from(tri[1]).map_err(|e| e.to_string())?;
        let i2 = usize::try_from(tri[2]).map_err(|e| e.to_string())?;
        let (Some(a), Some(b), Some(c)) = (cyl_pos.get(i0), cyl_pos.get(i1), cyl_pos.get(i2))
        else {
            return Err("cylinder index out of bounds".to_owned());
        };
        let cx = f64::from(b[1]) * f64::from(c[2]) - f64::from(b[2]) * f64::from(c[1]);
        let cy = f64::from(b[2]) * f64::from(c[0]) - f64::from(b[0]) * f64::from(c[2]);
        let cz = f64::from(b[0]) * f64::from(c[1]) - f64::from(b[1]) * f64::from(c[0]);
        vol6 += f64::from(a[0]) * cx + f64::from(a[1]) * cy + f64::from(a[2]) * cz;
    }
    let expected_vol = cyl_mesh.signed_volume().map_err(|e| e.to_string())?;
    if !approx(vol6 / 6.0, expected_vol, 1e-6) {
        return Err(format!("Y-up signed volume {} != CAD volume {expected_vol}", vol6 / 6.0));
    }
    Ok(())
}

#[test]
fn node_transforms_and_quaternion_conjugation_match_yup_basis() -> Result<(), String> {
    let (mesh, topo) = make_top_face_triangle()?;
    let (s45, c45) = std::f32::consts::FRAC_PI_4.sin_cos();
    let part = make_part("rotor_shaft", &mesh, topo, [1.0, 2.0, 3.0], [0.0, 0.0, s45, c45], [2.0, 3.0, 5.0]);
    let glb = encode_glb_scene(&[part], &[]).map_err(|e| e.to_string())?;
    let (doc, _bin) = extract_chunks(&glb)?;
    let node = doc.get("nodes")?.as_arr()?.first().ok_or("missing node")?;
    let rot = json_vec4(node.get("rotation")?)?;

    check_v3(json_vec3(node.get("translation")?)?, [1.0, 3.0, -2.0], 1e-6, "node translation")?;
    check_v3(json_vec3(node.get("scale")?)?, [2.0, 5.0, 3.0], 1e-6, "node scale")?;
    let (s45_64, c45_64) = (FRAC_PI_2 * 0.5).sin_cos();
    check_v4(rot, [0.0, s45_64, 0.0, c45_64], 1e-6, "90deg +Z -> +Y quat")?;
    check_v3(rotate_by_quat(rot, [1.0, 0.0, 0.0]), [0.0, 0.0, -1.0], 1e-6, "q_yup * (1,0,0)")?;

    let axis_len = 14.0_f64.sqrt();
    let (s30, c30) = FRAC_PI_6.sin_cos();
    let q_zup = [s30 / axis_len, 2.0 * s30 / axis_len, 3.0 * s30 / axis_len, c30];
    let q_f32 = [
        format!("{:.7}", q_zup[0]).parse::<f32>().map_err(|e| e.to_string())?,
        format!("{:.7}", q_zup[1]).parse::<f32>().map_err(|e| e.to_string())?,
        format!("{:.7}", q_zup[2]).parse::<f32>().map_err(|e| e.to_string())?,
        format!("{:.7}", q_zup[3]).parse::<f32>().map_err(|e| e.to_string())?,
    ];
    let g_part = make_part("gimbal_yoke", &mesh, topo, [0.0; 3], q_f32, [1.0; 3]);
    let g_glb = encode_glb_scene(&[g_part], &[]).map_err(|e| e.to_string())?;
    let (g_doc, _g_bin) = extract_chunks(&g_glb)?;
    let g_rot = json_vec4(g_doc.get("nodes")?.as_arr()?.first().ok_or("node")?.get("rotation")?)?;
    let p_zup = [4.0, 5.0, 6.0];
    let rot_zup = rotate_by_quat(q_zup, p_zup);
    check_v3(
        rotate_by_quat(g_rot, [p_zup[0], p_zup[2], -p_zup[1]]),
        [rot_zup[0], rot_zup[2], -rot_zup[1]],
        1e-5,
        "general quaternion conjugation",
    )?;
    Ok(())
}

#[test]
fn animation_tracks_convert_to_yup_and_validate() -> Result<(), String> {
    let (mesh, topo) = make_top_face_triangle()?;
    let part = make_part("actuator_arm", &mesh, topo, [0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let clip = AnimClip {
        name: "full_trs".to_owned(),
        tracks: vec![
            AnimTrack {
                node_index: 0,
                kind: AnimChannelKind::Translation,
                times_s: vec![0.0, 1.0],
                values: vec![0.0, 0.0, 0.0, 1.0, 2.0, 3.0],
            },
            build_spin_track(0, [0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2, 1.0, 1),
            AnimTrack {
                node_index: 0,
                kind: AnimChannelKind::Scale,
                times_s: vec![0.0, 1.0],
                values: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            },
        ],
    };

    let glb = encode_glb_scene(&[part], &[clip]).map_err(|e| e.to_string())?;
    let _summary = validate_glb(&glb).map_err(|e| e.to_string())?;
    let (doc, bin) = extract_chunks(&glb)?;
    let anim = doc.get("animations")?.as_arr()?.first().ok_or("anim")?;
    if anim.get("name")?.as_str()? != "full_trs" {
        return Err("unexpected animation name".to_owned());
    }
    let samplers = anim.get("samplers")?.as_arr()?;

    let tr = read_vec3_buf(&doc, bin, samplers.first().ok_or("s0")?.get("output")?.as_usize()?)?;
    check_v3(f32_to_f64_v3(*tr.get(1).ok_or("tr1")?), [1.0, 3.0, -2.0], 1e-6, "anim translation")?;

    let rot = read_vec4_buf(&doc, bin, samplers.get(1).ok_or("s1")?.get("output")?.as_usize()?)?;
    let q1 = rot.get(1).ok_or("rot1")?;
    let (s45, c45) = (FRAC_PI_2 * 0.5).sin_cos();
    check_v4(
        [f64::from(q1[0]), f64::from(q1[1]), f64::from(q1[2]), f64::from(q1[3])],
        [0.0, s45, 0.0, c45],
        1e-6,
        "anim rotation",
    )?;

    let sc = read_vec3_buf(&doc, bin, samplers.get(2).ok_or("s2")?.get("output")?.as_usize()?)?;
    check_v3(f32_to_f64_v3(*sc.first().ok_or("sc0")?), [1.0, 3.0, 2.0], 1e-6, "anim scale 0")?;
    check_v3(f32_to_f64_v3(*sc.get(1).ok_or("sc1")?), [4.0, 6.0, 5.0], 1e-6, "anim scale 1")?;
    Ok(())
}
