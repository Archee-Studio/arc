use super::{ScanError, Triangle};

const MAX_TRIANGLES: usize = 2_000_000;
const BINARY_HEADER_BYTES: usize = 84;
const BINARY_TRIANGLE_BYTES: usize = 50;

pub(super) fn finite_v3(v: [f64; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

pub(super) fn compute_normal(v: [[f64; 3]; 3]) -> [f64; 3] {
    let e1 = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let e2 = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let nx = e1[1] * e2[2] - e1[2] * e2[1];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    let nz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    if len > 1e-12 {
        [nx / len, ny / len, nz / len]
    } else {
        [0.0, 0.0, 0.0]
    }
}

fn normalized_or_computed(normal: [f64; 3], v: [[f64; 3]; 3]) -> [f64; 3] {
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if len > 1e-9 && finite_v3(normal) {
        [normal[0] / len, normal[1] / len, normal[2] / len]
    } else {
        compute_normal(v)
    }
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Option<f64> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(f64::from(f32::from_le_bytes(arr)))
}

fn read_vec3_le(bytes: &[u8], offset: usize) -> Option<[f64; 3]> {
    let x = read_f32_le(bytes, offset)?;
    let y = read_f32_le(bytes, offset.checked_add(4)?)?;
    let z = read_f32_le(bytes, offset.checked_add(8)?)?;
    Some([x, y, z])
}

fn looks_like_ascii_stl(bytes: &[u8]) -> bool {
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let trimmed = match trimmed.iter().position(|b| !b.is_ascii_whitespace()) {
        Some(idx) => trimmed.get(idx..).unwrap_or_default(),
        None => return false,
    };
    let head = trimmed.get(..5).unwrap_or_default();
    if !head.eq_ignore_ascii_case(b"solid") {
        return false;
    }
    let sample = trimmed.get(..trimmed.len().min(4096)).unwrap_or(trimmed);
    let Ok(text) = std::str::from_utf8(sample) else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    lower.contains("facet") && lower.contains("vertex")
}

fn parse_binary(bytes: &[u8]) -> Result<Vec<Triangle>, ScanError> {
    if bytes.len() < BINARY_HEADER_BYTES {
        return Err(ScanError::InvalidFormat(
            "STL file is shorter than 84-byte binary header".to_owned(),
        ));
    }
    let count_slice = bytes
        .get(80..84)
        .ok_or_else(|| ScanError::InvalidFormat("missing binary STL triangle count".to_owned()))?;
    let count_arr: [u8; 4] = count_slice.try_into().map_err(|err| {
        ScanError::InvalidFormat(format!("invalid binary STL triangle count: {err}"))
    })?;
    let tri_count = usize::try_from(u32::from_le_bytes(count_arr)).map_err(|err| {
        ScanError::InvalidFormat(format!("triangle count exceeds platform size: {err}"))
    })?;
    if tri_count == 0 {
        return Err(ScanError::EmptyMesh);
    }
    if tri_count > MAX_TRIANGLES {
        return Err(ScanError::TooManyTriangles {
            count: tri_count,
            limit: MAX_TRIANGLES,
        });
    }
    let expected = tri_count
        .checked_mul(BINARY_TRIANGLE_BYTES)
        .and_then(|n| n.checked_add(BINARY_HEADER_BYTES))
        .ok_or_else(|| ScanError::InvalidFormat("binary STL byte length overflow".to_owned()))?;
    if bytes.len() != expected {
        return Err(ScanError::InvalidFormat(format!(
            "binary STL byte length {} does not match expected {} for {} triangles",
            bytes.len(),
            expected,
            tri_count
        )));
    }
    let mut triangles = Vec::with_capacity(tri_count);
    for i in 0..tri_count {
        let base =
            BINARY_HEADER_BYTES
                .checked_add(i.checked_mul(BINARY_TRIANGLE_BYTES).ok_or_else(|| {
                    ScanError::InvalidFormat("binary STL offset overflow".to_owned())
                })?)
                .ok_or_else(|| ScanError::InvalidFormat("binary STL offset overflow".to_owned()))?;
        let raw_n = read_vec3_le(bytes, base)
            .ok_or_else(|| ScanError::InvalidFormat("truncated binary STL normal".to_owned()))?;
        let v0 = read_vec3_le(bytes, base + 12)
            .ok_or_else(|| ScanError::InvalidFormat("truncated binary STL vertex 0".to_owned()))?;
        let v1 = read_vec3_le(bytes, base + 24)
            .ok_or_else(|| ScanError::InvalidFormat("truncated binary STL vertex 1".to_owned()))?;
        let v2 = read_vec3_le(bytes, base + 36)
            .ok_or_else(|| ScanError::InvalidFormat("truncated binary STL vertex 2".to_owned()))?;
        if !(finite_v3(v0) && finite_v3(v1) && finite_v3(v2)) {
            return Err(ScanError::NonFiniteCoordinate);
        }
        let v = [v0, v1, v2];
        let normal = normalized_or_computed(raw_n, v);
        triangles.push(Triangle { normal, v });
    }
    Ok(triangles)
}

fn parse_three_f64(tokens: &[&str]) -> Result<[f64; 3], ScanError> {
    let [Some(a), Some(b), Some(c)] = [tokens.first(), tokens.get(1), tokens.get(2)] else {
        return Err(ScanError::InvalidFormat(
            "expected 3 coordinates in ASCII STL".to_owned(),
        ));
    };
    let x: f64 = a.parse().map_err(|err| {
        ScanError::InvalidFormat(format!("invalid float `{a}` in ASCII STL: {err}"))
    })?;
    let y: f64 = b.parse().map_err(|err| {
        ScanError::InvalidFormat(format!("invalid float `{b}` in ASCII STL: {err}"))
    })?;
    let z: f64 = c.parse().map_err(|err| {
        ScanError::InvalidFormat(format!("invalid float `{c}` in ASCII STL: {err}"))
    })?;
    let out = [x, y, z];
    if !finite_v3(out) {
        return Err(ScanError::NonFiniteCoordinate);
    }
    Ok(out)
}

fn parse_ascii(bytes: &[u8]) -> Result<Vec<Triangle>, ScanError> {
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(trimmed)
        .map_err(|err| ScanError::InvalidFormat(format!("ASCII STL is not valid UTF-8: {err}")))?;
    let mut triangles = Vec::new();
    let mut current_normal: Option<[f64; 3]> = None;
    let mut verts: Vec<[f64; 3]> = Vec::with_capacity(3);
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = tokens.first().copied() else {
            continue;
        };
        if first.eq_ignore_ascii_case("facet") {
            let Some(second) = tokens.get(1).copied() else {
                continue;
            };
            if second.eq_ignore_ascii_case("normal") {
                let coords = tokens.get(2..).unwrap_or_default();
                current_normal = Some(parse_three_f64(coords)?);
                verts.clear();
            }
        } else if first.eq_ignore_ascii_case("vertex") {
            let coords = tokens.get(1..).unwrap_or_default();
            verts.push(parse_three_f64(coords)?);
        } else if first.eq_ignore_ascii_case("endfacet") {
            if verts.len() < 3 {
                return Err(ScanError::InvalidFormat(
                    "ASCII STL facet has fewer than 3 vertices".to_owned(),
                ));
            }
            let (Some(&v0), Some(&v1), Some(&v2)) = (verts.first(), verts.get(1), verts.get(2))
            else {
                return Err(ScanError::InvalidFormat(
                    "ASCII STL facet missing vertices".to_owned(),
                ));
            };
            if triangles.len() >= MAX_TRIANGLES {
                return Err(ScanError::TooManyTriangles {
                    count: triangles.len() + 1,
                    limit: MAX_TRIANGLES,
                });
            }
            let v = [v0, v1, v2];
            let normal = normalized_or_computed(current_normal.unwrap_or([0.0, 0.0, 0.0]), v);
            triangles.push(Triangle { normal, v });
            verts.clear();
            current_normal = None;
        }
    }
    if triangles.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    Ok(triangles)
}

pub(super) fn parse_stl(bytes: &[u8]) -> Result<Vec<Triangle>, ScanError> {
    if bytes.is_empty() {
        return Err(ScanError::Empty);
    }
    if looks_like_ascii_stl(bytes)
        && let Ok(tris) = parse_ascii(bytes)
    {
        return Ok(tris);
    }
    parse_binary(bytes)
}
