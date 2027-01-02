use arc_kernel::geom::TopoId;
use arc_kernel::mesh::TriMesh;

use crate::mcad::glb::xform::{
    IDENTITY_MAT4, det3, mul_mat3, mul_mat4, mul_mat4_point, normal_matrix, normalize_f32_vec3,
};
use crate::mcad::usd::{
    UsdDocument, UsdError, UsdMesh, UsdNode, UsdStageMeta, UsdUpAxis, compose_usd_xform,
    finalize_stats,
};

#[derive(Default)]
struct RawPrim {
    kind: String,
    name: String,
    path: String,
    parent: Option<usize>,
    points: Vec<[f64; 3]>,
    face_vertex_counts: Vec<usize>,
    face_vertex_indices: Vec<usize>,
    normals: Option<Vec<[f32; 3]>>,
    display_color: Option<[f32; 3]>,
    matrix: Option<[f64; 16]>,
    translate: [f64; 3],
    rotate_xyz: [f64; 3],
    scale: [f64; 3],
    xform_order: Vec<String>,
    has_scale: bool,
    children: Vec<usize>,
}

impl RawPrim {
    fn new(kind: String, name: String, path: String, parent: Option<usize>) -> Self {
        Self {
            kind,
            name,
            path,
            parent,
            scale: [1.0, 1.0, 1.0],
            ..Self::default()
        }
    }

    fn local_matrix(&self) -> [f64; 16] {
        if self.xform_order.is_empty() {
            if let Some(m) = self.matrix {
                return m;
            }
            return compose_usd_xform(self.translate, self.rotate_xyz, self.scale);
        }
        let mut out = IDENTITY_MAT4;
        for op in &self.xform_order {
            let next = match op.as_str() {
                "xformOp:transform" => self.matrix.unwrap_or(IDENTITY_MAT4),
                "xformOp:translate" => compose_usd_xform(self.translate, [0.0; 3], [1.0; 3]),
                "xformOp:rotateXYZ" => compose_usd_xform([0.0; 3], self.rotate_xyz, [1.0; 3]),
                "xformOp:scale" => compose_usd_xform(
                    [0.0; 3],
                    [0.0; 3],
                    if self.has_scale { self.scale } else { [1.0; 3] },
                ),
                _ => IDENTITY_MAT4,
            };
            out = mul_mat4(&out, &next);
        }
        out
    }
}

fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for (idx, line) in src.lines().enumerate() {
        let trimmed = line.trim_start();
        if idx == 0 && trimmed.starts_with("#usda") {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut in_quote = false;
        let mut quote_char = '"';
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            if in_quote {
                if ch == '\\' {
                    escaped = true;
                } else if ch == quote_char {
                    in_quote = false;
                }
                out.push(ch);
                continue;
            }
            if ch == '"' || ch == '\'' {
                in_quote = true;
                quote_char = ch;
                out.push(ch);
            } else if ch == '#' {
                break;
            } else {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

fn skip_ws(src: &str, mut pos: usize) -> usize {
    let bytes = src.as_bytes();
    while let Some(&b) = bytes.get(pos) {
        if b.is_ascii_whitespace() {
            pos = pos.saturating_add(1);
        } else {
            break;
        }
    }
    pos
}

fn read_quoted(src: &str, pos: usize) -> Option<(String, usize)> {
    let bytes = src.as_bytes();
    let &q = bytes.get(pos)?;
    if q != b'"' && q != b'\'' {
        return None;
    }
    let mut cur = pos.saturating_add(1);
    let mut out = String::new();
    let mut escaped = false;
    while let Some(&b) = bytes.get(cur) {
        cur = cur.saturating_add(1);
        if escaped {
            out.push(char::from(b));
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            continue;
        }
        if b == q {
            return Some((out, cur));
        }
        out.push(char::from(b));
    }
    None
}

fn find_matching(src: &str, open_pos: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = src.as_bytes();
    if bytes.get(open_pos) != Some(&open) {
        return None;
    }
    let mut depth = 0_usize;
    let mut pos = open_pos;
    let mut in_quote: Option<u8> = None;
    let mut escaped = false;
    while let Some(&b) = bytes.get(pos) {
        if escaped {
            escaped = false;
            pos = pos.saturating_add(1);
            continue;
        }
        if let Some(q) = in_quote {
            if b == b'\\' {
                escaped = true;
            } else if b == q {
                in_quote = None;
            }
            pos = pos.saturating_add(1);
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_quote = Some(b);
        } else if b == open {
            depth = depth.saturating_add(1);
        } else if b == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(pos);
            }
        }
        pos = pos.saturating_add(1);
    }
    None
}

fn parse_f64_list(raw: &str) -> Result<Vec<f64>, UsdError> {
    let mut out = Vec::new();
    let mut token = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+' | 'e' | 'E') {
            token.push(ch);
        } else if !token.is_empty() {
            let v = token
                .parse::<f64>()
                .map_err(|err| UsdError::Invalid { reason: format!("invalid number `{token}`: {err}") })?;
            if !v.is_finite() {
                return Err(UsdError::NonFinite { context: "usda numeric value" });
            }
            out.push(v);
            token.clear();
        }
    }
    if !token.is_empty() {
        let v = token
            .parse::<f64>()
            .map_err(|err| UsdError::Invalid { reason: format!("invalid number `{token}`: {err}") })?;
        if !v.is_finite() {
            return Err(UsdError::NonFinite { context: "usda numeric value" });
        }
        out.push(v);
    }
    Ok(out)
}

fn parse_usize_list(raw: &str) -> Result<Vec<usize>, UsdError> {
    let mut out = Vec::new();
    let mut token = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_digit() || ch == '-' {
            token.push(ch);
        } else if !token.is_empty() {
            let v = token
                .parse::<usize>()
                .map_err(|err| UsdError::Invalid { reason: format!("invalid index `{token}`: {err}") })?;
            out.push(v);
            token.clear();
        }
    }
    if !token.is_empty() {
        let v = token
            .parse::<usize>()
            .map_err(|err| UsdError::Invalid { reason: format!("invalid index `{token}`: {err}") })?;
        out.push(v);
    }
    Ok(out)
}

fn parse_vec3_list(raw: &str) -> Result<Vec<[f64; 3]>, UsdError> {
    let vals = parse_f64_list(raw)?;
    if vals.len() % 3 != 0 {
        return Err(UsdError::Invalid {
            reason: format!("expected tuple list divisible by 3, got {} values", vals.len()),
        });
    }
    let mut out = Vec::with_capacity(vals.len() / 3);
    for chunk in vals.as_chunks::<3>().0 {
        out.push(*chunk);
    }
    Ok(out)
}

fn parse_string_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0_usize;
    let bytes = raw.as_bytes();
    while pos < bytes.len() {
        if let Some((val, next)) = read_quoted(raw, pos) {
            out.push(val);
            pos = next;
        } else {
            pos = pos.saturating_add(1);
        }
    }
    out
}

fn parse_meta(raw: &str, meta: &mut UsdStageMeta) {
    for line in raw.lines() {
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let key = lhs.trim();
        let val = rhs.trim().trim_end_matches(',');
        match key {
            "defaultPrim" => {
                let clean = val.trim_matches('"').trim_matches('\'');
                if !clean.is_empty() {
                    meta.default_prim = clean.to_owned();
                }
            }
            "metersPerUnit" => {
                if let Ok(v) = val.parse::<f64>()
                    && v.is_finite()
                    && v > 0.0
                {
                    meta.meters_per_unit = v;
                }
            }
            "upAxis" => {
                if let Some(axis) = UsdUpAxis::parse(val) {
                    meta.up_axis = axis;
                }
            }
            _ => {}
        }
    }
}

fn apply_assignment(prim: &mut RawPrim, name: &str, value: &str) -> Result<(), UsdError> {
    match name {
        "points" => {
            prim.points = parse_vec3_list(value)?;
        }
        "faceVertexCounts" => {
            prim.face_vertex_counts = parse_usize_list(value)?;
        }
        "faceVertexIndices" => {
            prim.face_vertex_indices = parse_usize_list(value)?;
        }
        "normals" => {
            let list = parse_vec3_list(value)?;
            let mut norms = Vec::with_capacity(list.len());
            for v in list {
                let n = normalize_f32_vec3(arc_kernel::geom::Vec3::new(v[0], v[1], v[2]));
                norms.push(n);
            }
            prim.normals = Some(norms);
        }
        "primvars:displayColor" => {
            let list = parse_vec3_list(value)?;
            if let Some(&[fx, fy, fz]) = list.first() {
                let r = crate::mcad::num::f64_to_f32_finite(fx.clamp(0.0, 1.0))
                    .ok()
                    .ok_or(UsdError::NonFinite { context: "displayColor.r" })?;
                let g = crate::mcad::num::f64_to_f32_finite(fy.clamp(0.0, 1.0))
                    .ok()
                    .ok_or(UsdError::NonFinite { context: "displayColor.g" })?;
                let b = crate::mcad::num::f64_to_f32_finite(fz.clamp(0.0, 1.0))
                    .ok()
                    .ok_or(UsdError::NonFinite { context: "displayColor.b" })?;
                prim.display_color = Some([r, g, b]);
            }
        }
        "xformOp:translate" => {
            let vals = parse_f64_list(value)?;
            if let [x, y, z] = vals.as_slice() {
                prim.translate = [*x, *y, *z];
            }
        }
        "xformOp:rotateXYZ" => {
            let vals = parse_f64_list(value)?;
            if let [x, y, z] = vals.as_slice() {
                prim.rotate_xyz = [*x, *y, *z];
            }
        }
        "xformOp:scale" => {
            let vals = parse_f64_list(value)?;
            if let [x, y, z] = vals.as_slice() {
                prim.scale = [*x, *y, *z];
                prim.has_scale = true;
            }
        }
        "xformOp:transform" => {
            let vals = parse_f64_list(value)?;
            if vals.len() == 16 {
                let mut m = [0.0_f64; 16];
                m.copy_from_slice(&vals);
                prim.matrix = Some(m);
            }
        }
        "xformOpOrder" => {
            prim.xform_order = parse_string_list(value);
        }
        _ => {}
    }
    Ok(())
}

fn read_value_expr(src: &str, mut pos: usize) -> (String, usize) {
    pos = skip_ws(src, pos);
    let bytes = src.as_bytes();
    let Some(&first) = bytes.get(pos) else {
        return (String::new(), pos);
    };
    if first == b'['
        && let Some(end) = find_matching(src, pos, b'[', b']')
    {
        return (src.get(pos..=end).unwrap_or("").to_owned(), end.saturating_add(1));
    }
    if first == b'('
        && let Some(end) = find_matching(src, pos, b'(', b')')
    {
        return (src.get(pos..=end).unwrap_or("").to_owned(), end.saturating_add(1));
    }
    if (first == b'"' || first == b'\'')
        && let Some((q, next)) = read_quoted(src, pos)
    {
        return (q, next);
    }
    let start = pos;
    while let Some(&b) = bytes.get(pos) {
        if b == b'\n' || b == b'(' || b == b'}' {
            break;
        }
        pos = pos.saturating_add(1);
    }
    (src.get(start..pos).unwrap_or("").trim().to_owned(), pos)
}

fn parse_prim_body(
    src: &str,
    body_start: usize,
    body_end: usize,
    prim_idx: usize,
    prims: &mut Vec<RawPrim>,
) -> Result<(), UsdError> {
    let mut pos = body_start;
    let bytes = src.as_bytes();
    while pos < body_end {
        pos = skip_ws(src, pos);
        if pos >= body_end {
            break;
        }
        let rest = src.get(pos..body_end).unwrap_or("");
        if rest.starts_with("def ") || rest.starts_with("over ") || rest.starts_with("class ") {
            let mut cur = pos;
            while let Some(&b) = bytes.get(cur) {
                if b.is_ascii_whitespace() {
                    break;
                }
                cur = cur.saturating_add(1);
            }
            cur = skip_ws(src, cur);
            let mut kind = String::new();
            let mut name = String::new();
            if bytes.get(cur) == Some(&b'"') || bytes.get(cur) == Some(&b'\'') {
                let Some((parsed_name, next)) = read_quoted(src, cur) else {
                    return Err(UsdError::Invalid { reason: "unterminated prim name".to_owned() });
                };
                name = parsed_name;
                cur = next;
            } else {
                let kind_start = cur;
                while let Some(&b) = bytes.get(cur) {
                    if b.is_ascii_whitespace() || b == b'"' || b == b'\'' || b == b'{' || b == b'(' {
                        break;
                    }
                    cur = cur.saturating_add(1);
                }
                kind = src.get(kind_start..cur).unwrap_or("").to_owned();
                cur = skip_ws(src, cur);
                if let Some((parsed_name, next)) = read_quoted(src, cur) {
                    name = parsed_name;
                    cur = next;
                }
            }
            cur = skip_ws(src, cur);
            if bytes.get(cur) == Some(&b'(') {
                let Some(meta_end) = find_matching(src, cur, b'(', b')') else {
                    return Err(UsdError::Invalid { reason: "unterminated prim metadata".to_owned() });
                };
                cur = skip_ws(src, meta_end.saturating_add(1));
            }
            if bytes.get(cur) != Some(&b'{') {
                pos = cur;
                continue;
            }
            let Some(child_end) = find_matching(src, cur, b'{', b'}') else {
                return Err(UsdError::Invalid { reason: format!("unterminated block for prim `{name}`") });
            };
            let parent_path = prims.get(prim_idx).map_or("", |p| p.path.as_str());
            let path = if parent_path == "/" || parent_path.is_empty() {
                format!("/{name}")
            } else {
                format!("{parent_path}/{name}")
            };
            let child_idx = prims.len();
            prims.push(RawPrim::new(kind, name, path, Some(prim_idx)));
            if let Some(parent) = prims.get_mut(prim_idx) {
                parent.children.push(child_idx);
            }
            parse_prim_body(src, cur.saturating_add(1), child_end, child_idx, prims)?;
            pos = child_end.saturating_add(1);
            continue;
        }
        let line_start = pos;
        let mut eq_pos = None;
        while pos < body_end {
            let Some(&b) = bytes.get(pos) else {
                break;
            };
            if b == b'=' {
                eq_pos = Some(pos);
                break;
            }
            if b == b'\n' {
                break;
            }
            if b == b'('
                && let Some(end) = find_matching(src, pos, b'(', b')')
            {
                pos = end.saturating_add(1);
                continue;
            }
            pos = pos.saturating_add(1);
        }
        let Some(eq) = eq_pos else {
            pos = pos.saturating_add(1);
            continue;
        };
        let lhs = src.get(line_start..eq).unwrap_or("").trim();
        let attr_name = lhs.split_whitespace().last().unwrap_or("");
        let (val, mut next) = read_value_expr(src, eq.saturating_add(1));
        next = skip_ws(src, next);
        if bytes.get(next) == Some(&b'(')
            && let Some(meta_end) = find_matching(src, next, b'(', b')')
        {
            next = meta_end.saturating_add(1);
        }
        if !attr_name.is_empty()
            && let Some(prim) = prims.get_mut(prim_idx)
        {
            apply_assignment(prim, attr_name, &val)?;
        }
        pos = next;
    }
    Ok(())
}

fn build_mesh_from_prim(
    prim: &RawPrim,
    world: &[f64; 16],
) -> Result<Option<UsdMesh>, UsdError> {
    if prim.points.is_empty() || prim.face_vertex_counts.is_empty() || prim.face_vertex_indices.is_empty() {
        return Ok(None);
    }
    let det = det3(world);
    let flip = det < 0.0;
    let nmat = normal_matrix(world, det);
    let mut xs = Vec::with_capacity(prim.points.len());
    let mut ys = Vec::with_capacity(prim.points.len());
    let mut zs = Vec::with_capacity(prim.points.len());
    for p in &prim.points {
        let wp = mul_mat4_point(world, *p);
        if !wp[0].is_finite() || !wp[1].is_finite() || !wp[2].is_finite() {
            return Err(UsdError::NonFinite { context: "transformed mesh vertex" });
        }
        xs.push(wp[0]);
        ys.push(wp[1]);
        zs.push(wp[2]);
    }
    let topo = TopoId::derive("arc.usd.mesh", "prim", &prim.path)
        .map_err(|err| UsdError::Invalid { reason: err.to_string() })?;
    let mut indices = Vec::new();
    let mut topo_tags = Vec::new();
    let mut cursor = 0_usize;
    let vcount = prim.points.len();
    for &fv in &prim.face_vertex_counts {
        if fv < 3 {
            cursor = cursor.saturating_add(fv);
            continue;
        }
        let end = cursor.checked_add(fv).ok_or(UsdError::Overflow { context: "faceVertexIndices cursor" })?;
        let Some(slice) = prim.face_vertex_indices.get(cursor..end) else {
            return Err(UsdError::Invalid {
                reason: format!("faceVertexIndices truncated in prim `{}`", prim.path),
            });
        };
        let Some(&i0) = slice.first() else {
            cursor = end;
            continue;
        };
        if i0 >= vcount {
            return Err(UsdError::Invalid {
                reason: format!("face index {i0} out of bounds for {} points", vcount),
            });
        }
        for k in 1..fv - 1 {
            let (Some(&i1), Some(&i2)) = (slice.get(k), slice.get(k + 1)) else {
                break;
            };
            if i1 >= vcount || i2 >= vcount {
                return Err(UsdError::Invalid {
                    reason: format!("face index out of bounds for {} points", vcount),
                });
            }
            if i0 == i1 || i1 == i2 || i2 == i0 {
                continue;
            }
            let (a, b, c) = if flip { (i0, i2, i1) } else { (i0, i1, i2) };
            let tri = [
                u32::try_from(a).ok().ok_or(UsdError::Overflow { context: "triangle index" })?,
                u32::try_from(b).ok().ok_or(UsdError::Overflow { context: "triangle index" })?,
                u32::try_from(c).ok().ok_or(UsdError::Overflow { context: "triangle index" })?,
            ];
            indices.push(tri);
            topo_tags.push(topo);
        }
        cursor = end;
    }
    if indices.is_empty() {
        return Ok(None);
    }
    let mesh = TriMesh { xs, ys, zs, indices, topo_tags };
    let normals = prim.normals.as_ref().map(|ns| {
        ns.iter()
            .map(|n| {
                let tv = mul_mat3(&nmat, [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]);
                normalize_f32_vec3(arc_kernel::geom::Vec3::new(tv[0], tv[1], tv[2]))
            })
            .collect()
    });
    Ok(Some(UsdMesh {
        name: prim.name.clone(),
        path: prim.path.clone(),
        mesh,
        normals,
        display_color: prim.display_color,
        world_matrix: *world,
    }))
}

fn collect_hierarchy(
    idx: usize,
    parent_world: &[f64; 16],
    prims: &[RawPrim],
    nodes: &mut Vec<UsdNode>,
    meshes: &mut Vec<UsdMesh>,
) -> Result<(), UsdError> {
    let Some(prim) = prims.get(idx) else {
        return Ok(());
    };
    let local = prim.local_matrix();
    let world = mul_mat4(parent_world, &local);
    if idx > 0 {
        nodes.push(UsdNode {
            path: prim.path.clone(),
            name: prim.name.clone(),
            kind: prim.kind.clone(),
            parent: prim.parent.and_then(|p| if p == 0 { None } else { Some(p.saturating_sub(1)) }),
            local_matrix: local,
            world_matrix: world,
        });
        if (prim.kind == "Mesh" || !prim.points.is_empty())
            && let Some(m) = build_mesh_from_prim(prim, &world)?
        {
            meshes.push(m);
        }
    }
    for &child in &prim.children {
        collect_hierarchy(child, &world, prims, nodes, meshes)?;
    }
    Ok(())
}

pub fn parse_usda(input: &str) -> Result<UsdDocument, UsdError> {
    let cleaned = strip_comments(input);
    let trimmed = cleaned.trim_start();
    if !trimmed.starts_with("#usda") {
        return Err(UsdError::Invalid {
            reason: "missing `#usda` header".to_owned(),
        });
    }
    let header_end = trimmed.find('\n').unwrap_or(trimmed.len());
    let header_line = trimmed.get(..header_end).unwrap_or("");
    let version = header_line
        .strip_prefix("#usda")
        .map_or("1.0", str::trim)
        .to_owned();
    let mut pos = skip_ws(trimmed, header_end);
    let mut meta = UsdStageMeta::default();
    if trimmed.as_bytes().get(pos) == Some(&b'(') {
        let Some(meta_end) = find_matching(trimmed, pos, b'(', b')') else {
            return Err(UsdError::Invalid { reason: "unterminated stage metadata block".to_owned() });
        };
        parse_meta(trimmed.get(pos.saturating_add(1)..meta_end).unwrap_or(""), &mut meta);
        pos = meta_end.saturating_add(1);
    }
    let mut prims = vec![RawPrim::new("Root".to_owned(), String::new(), "/".to_owned(), None)];
    parse_prim_body(trimmed, pos, trimmed.len(), 0, &mut prims)?;
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    collect_hierarchy(0, &IDENTITY_MAT4, &prims, &mut nodes, &mut meshes)?;
    if meshes.is_empty() {
        return Err(UsdError::EmptyGeometry);
    }
    let (bounds, total_triangles, total_vertices, total_volume) = finalize_stats(&meshes);
    Ok(UsdDocument {
        format: "usda",
        version,
        meta,
        nodes,
        meshes,
        bounds,
        total_triangles,
        total_vertices,
        total_volume,
    })
}
