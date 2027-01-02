use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{TessOptions, TriMesh, validate_watertight};

use crate::mcad::usd::{
    UsdMeshPart, UsdStageMeta, UsdUpAxis, encode_usda, encode_usda_scene, looks_usda, looks_usdc,
    parse_usda, parse_usdc_header, read_usd,
};

fn box_mesh(sx: f64, sy: f64, sz: f64) -> Result<TriMesh, String> {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_box("manifold.block", Vec3::new(sx, sy, sz), Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    tessellate(&arena, solid)
}

fn tessellate(arena: &BrepArena, solid: arc_kernel::geom::SolidId) -> Result<TriMesh, String> {
    arc_kernel::mesh::tessellate_solid(arena, solid, TessOptions::default())
        .map_err(|e| e.to_string())
}

fn encode_lz4_literals_only(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0_u8];
    let mut len = raw.len();
    if len < 15 {
        let token = u8::try_from(len << 4).unwrap_or(0);
        out.push(token);
    } else {
        out.push(0xf0);
        len -= 15;
        while len >= 255 {
            out.push(255);
            len -= 255;
        }
        out.push(u8::try_from(len).unwrap_or(0));
    }
    out.extend_from_slice(raw);
    out
}

fn encode_usd_ints_raw(vals: &[i32]) -> Vec<u8> {
    let mut raw = Vec::new();
    raw.extend_from_slice(&0_i32.to_le_bytes());
    let num_code_bytes = vals.len().saturating_add(3) / 4;
    let codes_start = raw.len();
    raw.resize(codes_start + num_code_bytes, 0);
    let mut prev = 0_i32;
    for (i, &v) in vals.iter().enumerate() {
        let delta = v.wrapping_sub(prev);
        prev = v;
        if let Some(byte) = raw.get_mut(codes_start + i / 4) {
            *byte |= 0b11_u8 << ((i % 4) * 2);
        }
        raw.extend_from_slice(&delta.to_le_bytes());
    }
    encode_lz4_literals_only(&raw)
}

fn push_section(buf: &mut Vec<u8>, name: &str, data: &[u8]) -> (String, u64, u64) {
    let start = u64::try_from(buf.len()).unwrap_or(0);
    buf.extend_from_slice(data);
    let size = u64::try_from(data.len()).unwrap_or(0);
    (name.to_owned(), start, size)
}

fn make_usdc_value_rep(type_enum: u8, inlined: bool, is_array: bool, payload: u64) -> u64 {
    let mut rep = payload & 0x0000_FFFF_FFFF_FFFF;
    rep |= u64::from(type_enum) << 48;
    if inlined {
        rep |= 1_u64 << 62;
    }
    if is_array {
        rep |= 1_u64 << 63;
    }
    rep
}

fn len_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

fn build_tetra_usdc() -> Vec<u8> {
    let mut buf = vec![0_u8; 88];
    if let Some(magic) = buf.get_mut(..8) {
        magic.copy_from_slice(b"PXR-USDC");
    }
    if let Some(ver) = buf.get_mut(8..11) {
        ver.copy_from_slice(&[0, 8, 0]);
    }

    let pts_off = u64::try_from(buf.len()).unwrap_or(0);
    buf.extend_from_slice(&4_u64.to_le_bytes());
    let pts: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ];
    for p in pts {
        for c in p {
            buf.extend_from_slice(&c.to_le_bytes());
        }
    }

    let cnts_off = u64::try_from(buf.len()).unwrap_or(0);
    buf.extend_from_slice(&4_u64.to_le_bytes());
    for _ in 0..4 {
        buf.extend_from_slice(&3_i32.to_le_bytes());
    }

    let idxs_off = u64::try_from(buf.len()).unwrap_or(0);
    let idxs: [i32; 12] = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];
    buf.extend_from_slice(&len_u64(idxs.len()).to_le_bytes());
    for ix in idxs {
        buf.extend_from_slice(&ix.to_le_bytes());
    }

    let tokens = [
        "",
        "metersPerUnit",
        "upAxis",
        "Z",
        "defaultPrim",
        "ValveBody",
        "typeName",
        "Mesh",
        "default",
        "points",
        "faceVertexCounts",
        "faceVertexIndices",
    ];
    let mut tok_raw = Vec::new();
    for t in tokens {
        tok_raw.extend_from_slice(t.as_bytes());
        tok_raw.push(0);
    }
    let tok_comp = encode_lz4_literals_only(&tok_raw);
    let mut tok_sec = Vec::new();
    tok_sec.extend_from_slice(&len_u64(tokens.len()).to_le_bytes());
    tok_sec.extend_from_slice(&len_u64(tok_raw.len()).to_le_bytes());
    tok_sec.extend_from_slice(&len_u64(tok_comp.len()).to_le_bytes());
    tok_sec.extend_from_slice(&tok_comp);

    let field_tokens = [1_i32, 2, 4, 6, 8, 8, 8];
    let field_reps = [
        make_usdc_value_rep(8, true, false, u64::from(0.001_f32.to_bits())),
        make_usdc_value_rep(11, true, false, 3),
        make_usdc_value_rep(11, true, false, 5),
        make_usdc_value_rep(11, true, false, 7),
        make_usdc_value_rep(24, false, true, pts_off),
        make_usdc_value_rep(3, false, true, cnts_off),
        make_usdc_value_rep(3, false, true, idxs_off),
    ];
    let ft_comp = encode_usd_ints_raw(&field_tokens);
    let mut reps_raw = Vec::new();
    for r in field_reps {
        reps_raw.extend_from_slice(&r.to_le_bytes());
    }
    let reps_comp = encode_lz4_literals_only(&reps_raw);
    let mut fields_sec = Vec::new();
    fields_sec.extend_from_slice(&len_u64(field_tokens.len()).to_le_bytes());
    fields_sec.extend_from_slice(&len_u64(ft_comp.len()).to_le_bytes());
    fields_sec.extend_from_slice(&ft_comp);
    fields_sec.extend_from_slice(&len_u64(reps_comp.len()).to_le_bytes());
    fields_sec.extend_from_slice(&reps_comp);

    let fs_vals = [0_i32, 1, 2, -1, 3, -1, 4, -1, 5, -1, 6, -1];
    let fs_comp = encode_usd_ints_raw(&fs_vals);
    let mut fs_sec = Vec::new();
    fs_sec.extend_from_slice(&len_u64(fs_vals.len()).to_le_bytes());
    fs_sec.extend_from_slice(&len_u64(fs_comp.len()).to_le_bytes());
    fs_sec.extend_from_slice(&fs_comp);

    let p_idxs = [0_i32, 1, 2, 3, 4];
    let p_toks = [0_i32, 5, -9, -10, -11];
    let pi_comp = encode_usd_ints_raw(&p_idxs);
    let pt_comp = encode_usd_ints_raw(&p_toks);
    let mut paths_sec = Vec::new();
    paths_sec.extend_from_slice(&5_u64.to_le_bytes());
    paths_sec.extend_from_slice(&5_u64.to_le_bytes());
    paths_sec.extend_from_slice(&len_u64(pi_comp.len()).to_le_bytes());
    paths_sec.extend_from_slice(&pi_comp);
    paths_sec.extend_from_slice(&len_u64(pt_comp.len()).to_le_bytes());
    paths_sec.extend_from_slice(&pt_comp);

    let s_paths = [0_i32, 1, 2, 3, 4];
    let s_fs = [0_i32, 4, 6, 8, 10];
    let s_types = [6_i32, 6, 1, 1, 1];
    let sp_comp = encode_usd_ints_raw(&s_paths);
    let sf_comp = encode_usd_ints_raw(&s_fs);
    let st_comp = encode_usd_ints_raw(&s_types);
    let mut specs_sec = Vec::new();
    specs_sec.extend_from_slice(&5_u64.to_le_bytes());
    specs_sec.extend_from_slice(&len_u64(sp_comp.len()).to_le_bytes());
    specs_sec.extend_from_slice(&sp_comp);
    specs_sec.extend_from_slice(&len_u64(sf_comp.len()).to_le_bytes());
    specs_sec.extend_from_slice(&sf_comp);
    specs_sec.extend_from_slice(&len_u64(st_comp.len()).to_le_bytes());
    specs_sec.extend_from_slice(&st_comp);

    let secs = [
        push_section(&mut buf, "TOKENS", &tok_sec),
        push_section(&mut buf, "FIELDS", &fields_sec),
        push_section(&mut buf, "FIELDSETS", &fs_sec),
        push_section(&mut buf, "PATHS", &paths_sec),
        push_section(&mut buf, "SPECS", &specs_sec),
    ];

    let toc_offset = u64::try_from(buf.len()).unwrap_or(0);
    buf.extend_from_slice(&len_u64(secs.len()).to_le_bytes());
    for (name, start, size) in secs {
        let mut nb = [0_u8; 16];
        for (dst, src) in nb.iter_mut().zip(name.bytes()) {
            *dst = src;
        }
        buf.extend_from_slice(&nb);
        buf.extend_from_slice(&start.to_le_bytes());
        buf.extend_from_slice(&size.to_le_bytes());
    }
    if let Some(slot) = buf.get_mut(16..24) {
        slot.copy_from_slice(&toc_offset.to_le_bytes());
    }
    buf
}

#[test]
fn usda_roundtrip_preserves_geometry_and_watertightness() -> Result<(), String> {
    let mesh = box_mesh(120.0, 80.0, 40.0)?;
    let usda = encode_usda("manifold_block", &mesh).map_err(|e| e.to_string())?;
    if !looks_usda(usda.as_bytes()) {
        return Err("emitted usda failed magic detection".to_owned());
    }
    let doc = parse_usda(&usda).map_err(|e| e.to_string())?;
    if doc.meta.up_axis != UsdUpAxis::Z || (doc.meta.meters_per_unit - 0.001).abs() > 1e-9 {
        return Err(format!("unexpected stage meta: {:?}", doc.meta));
    }
    if doc.total_triangles != mesh.triangle_count() || doc.total_vertices != mesh.vertex_count() {
        return Err("triangle or vertex count mismatch after roundtrip".to_owned());
    }
    let Some(first) = doc.meshes.first() else {
        return Err("no mesh decoded".to_owned());
    };
    let wt = validate_watertight(&first.mesh).map_err(|e| e.to_string())?;
    if !wt.is_watertight {
        return Err(format!("roundtripped mesh not watertight: {wt:?}"));
    }
    if (first.mesh.signed_volume().map_err(|e| e.to_string())? - mesh.signed_volume().map_err(|e| e.to_string())?).abs() > 1e-3 {
        return Err("signed volume mismatch after roundtrip".to_owned());
    }
    Ok(())
}

#[test]
fn usda_parses_nested_robotics_fixture_with_quads_and_xform() -> Result<(), String> {
    let fixture = r#"#usda 1.0
(
    defaultPrim = "PumpCell"
    metersPerUnit = 1.0
    upAxis = "Y"
)

def Xform "PumpCell" {
    double3 xformOp:translate = (2, 0, 0)
    uniform token[] xformOpOrder = ["xformOp:translate"]

    def Xform "BaseFrame" {
        double3 xformOp:translate = (0, 1, 0)
        float3 xformOp:scale = (2, 2, 2)
        uniform token[] xformOpOrder = ["xformOp:translate", "xformOp:scale"]

        def Mesh "HousingPlate" (
            doc = "Centrifugal pump mounting plate"
        ) {
            int[] faceVertexCounts = [4, 4, 4, 4, 4, 4]
            int[] faceVertexIndices = [
                0, 1, 2, 3,
                4, 7, 6, 5,
                0, 4, 5, 1,
                1, 5, 6, 2,
                2, 6, 7, 3,
                3, 7, 4, 0
            ]
            point3f[] points = [
                (0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0),
                (0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)
            ]
            color3f[] primvars:displayColor = [(0.2, 0.45, 0.8)] (
                interpolation = "constant"
            )
        }
    }
}
"#;
    let doc = parse_usda(fixture).map_err(|e| e.to_string())?;
    if doc.meta.up_axis != UsdUpAxis::Y || (doc.meta.meters_per_unit - 1.0).abs() > 1e-9 {
        return Err(format!("unexpected robotics stage meta: {:?}", doc.meta));
    }
    if doc.total_triangles != 12 || doc.total_vertices != 8 {
        return Err(format!(
            "expected 12 tris and 8 verts from quad cube, got {} tris / {} verts",
            doc.total_triangles, doc.total_vertices
        ));
    }
    let Some(m) = doc.meshes.first() else {
        return Err("missing HousingPlate mesh".to_owned());
    };
    let bb = m.mesh.aabb().map_err(|e| e.to_string())?;
    if (bb.min.x - 2.0).abs() > 1e-6 || (bb.min.y - 1.0).abs() > 1e-6 || (bb.max.x - 4.0).abs() > 1e-6 {
        return Err(format!("unexpected transformed bbox: {bb:?}"));
    }
    if m.display_color.is_none() {
        return Err("displayColor was not parsed".to_owned());
    }
    Ok(())
}

#[test]
fn usda_scene_roundtrips_xform_and_color() -> Result<(), String> {
    let mesh = box_mesh(10.0, 10.0, 10.0)?;
    let meta = UsdStageMeta {
        default_prim: "BearingAssembly".to_owned(),
        meters_per_unit: 0.001,
        up_axis: UsdUpAxis::Z,
    };
    let part = UsdMeshPart {
        name: "OuterRace".to_owned(),
        mesh: &mesh,
        translation: [15.0, -5.0, 3.0],
        rotation_xyz_deg: [0.0, 0.0, 90.0],
        scale: [1.0, 1.0, 1.0],
        transform: None,
        display_color: Some([0.75, 0.78, 0.82]),
        normals: None,
    };
    let usda = encode_usda_scene(&meta, &[part]).map_err(|e| e.to_string())?;
    let doc = parse_usda(&usda).map_err(|e| e.to_string())?;
    let Some(m) = doc.meshes.first() else {
        return Err("missing OuterRace mesh".to_owned());
    };
    let bb = m.mesh.aabb().map_err(|e| e.to_string())?;
    if (bb.min.x - 10.0).abs() > 1e-3 || (bb.max.y - 0.0).abs() > 1e-3 {
        return Err(format!("unexpected rotated bbox: {bb:?}"));
    }
    Ok(())
}

#[test]
fn usdc_crate_header_and_mesh_decode() -> Result<(), String> {
    let bytes = build_tetra_usdc();
    if !looks_usdc(&bytes) {
        return Err("looks_usdc rejected valid PXR-USDC header".to_owned());
    }
    let header = parse_usdc_header(&bytes).map_err(|e| e.to_string())?;
    if header.version != [0, 8, 0] || header.sections.len() != 5 {
        return Err(format!("unexpected usdc header: {header:?}"));
    }
    let doc = read_usd(&bytes).map_err(|e| e.to_string())?;
    if doc.format != "usdc" || doc.meta.default_prim != "ValveBody" {
        return Err(format!("unexpected usdc doc metadata: {} {}", doc.format, doc.meta.default_prim));
    }
    if doc.total_triangles != 4 || doc.total_vertices != 4 {
        return Err(format!(
            "unexpected usdc geometry: {} tris / {} verts",
            doc.total_triangles, doc.total_vertices
        ));
    }
    Ok(())
}
