use std::path::Path;

use serde::{Deserialize, Serialize};

use super::parse::{compute_normal, finite_v3, parse_stl};
use super::ply::parse_ply;
use super::{ScanError, Triangle};

pub(super) const MAX_TRIANGLES: usize = 2_000_000;
const MAX_POINTS: usize = 2_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanFormat {
    #[default]
    Stl,
    Obj,
    Ply,
    Xyz,
}

impl ScanFormat {
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("stl") {
            Some(Self::Stl)
        } else if ext.eq_ignore_ascii_case("obj") {
            Some(Self::Obj)
        } else if ext.eq_ignore_ascii_case("ply") {
            Some(Self::Ply)
        } else if ext.eq_ignore_ascii_case("xyz") {
            Some(Self::Xyz)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::Xyz => "xyz",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScanCloud {
    Mesh(Vec<Triangle>),
    Points(Vec<[f64; 3]>),
}

impl ScanCloud {
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        match self {
            Self::Mesh(tris) => tris.len(),
            Self::Points(_) => 0,
        }
    }

    #[must_use]
    pub fn point_count(&self) -> usize {
        match self {
            Self::Mesh(tris) => tris.len().saturating_mul(3),
            Self::Points(pts) => pts.len(),
        }
    }

    #[must_use]
    pub fn triangles(&self) -> Option<&[Triangle]> {
        match self {
            Self::Mesh(tris) => Some(tris),
            Self::Points(_) => None,
        }
    }
}

pub(super) fn parse_f64_tok(tok: &str, label: &str) -> Result<f64, ScanError> {
    let val: f64 = tok
        .parse()
        .map_err(|err| ScanError::InvalidFormat(format!("invalid {label} float `{tok}`: {err}")))?;
    if !val.is_finite() {
        return Err(ScanError::NonFiniteCoordinate);
    }
    Ok(val)
}

fn resolve_obj_index(raw: i64, count: usize) -> Result<usize, ScanError> {
    if raw == 0 {
        return Err(ScanError::InvalidFormat(
            "OBJ vertex index cannot be 0".to_owned(),
        ));
    }
    let idx = if raw > 0 {
        let pos = usize::try_from(raw)
            .map_err(|err| ScanError::InvalidFormat(format!("OBJ index overflow: {err}")))?;
        pos.checked_sub(1)
    } else {
        let back = usize::try_from(raw.unsigned_abs()).map_err(|err| {
            ScanError::InvalidFormat(format!("OBJ negative index overflow: {err}"))
        })?;
        count.checked_sub(back)
    };
    idx.filter(|&i| i < count).ok_or_else(|| {
        ScanError::InvalidFormat(format!("OBJ vertex index {raw} out of range ({count})"))
    })
}

pub(super) fn parse_obj(bytes: &[u8]) -> Result<Vec<Triangle>, ScanError> {
    if bytes.is_empty() {
        return Err(ScanError::Empty);
    }
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(trimmed)
        .map_err(|err| ScanError::InvalidFormat(format!("OBJ is not valid UTF-8: {err}")))?;
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut triangles: Vec<Triangle> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(&head) = tokens.first() else {
            continue;
        };
        if head == "v" {
            let (Some(&sx), Some(&sy), Some(&sz)) = (tokens.get(1), tokens.get(2), tokens.get(3))
            else {
                return Err(ScanError::InvalidFormat(
                    "OBJ vertex line needs 3 coordinates".to_owned(),
                ));
            };
            let p = [
                parse_f64_tok(sx, "OBJ")?,
                parse_f64_tok(sy, "OBJ")?,
                parse_f64_tok(sz, "OBJ")?,
            ];
            if verts.len() >= MAX_POINTS {
                return Err(ScanError::TooManyTriangles {
                    count: verts.len() + 1,
                    limit: MAX_POINTS,
                });
            }
            verts.push(p);
        } else if head == "f" {
            let face_tokens = tokens.get(1..).unwrap_or_default();
            if face_tokens.len() < 3 {
                return Err(ScanError::InvalidFormat(
                    "OBJ face requires at least 3 vertices".to_owned(),
                ));
            }
            let mut face_idx = Vec::with_capacity(face_tokens.len());
            for tok in face_tokens {
                let first = tok.split('/').next().unwrap_or("");
                let raw: i64 = first.parse().map_err(|err| {
                    ScanError::InvalidFormat(format!("invalid OBJ face index `{tok}`: {err}"))
                })?;
                face_idx.push(resolve_obj_index(raw, verts.len())?);
            }
            let Some(&i0) = face_idx.first() else {
                continue;
            };
            let Some(&v0) = verts.get(i0) else {
                continue;
            };
            for k in 2..face_idx.len() {
                let (Some(&ia), Some(&ib)) = (face_idx.get(k - 1), face_idx.get(k)) else {
                    continue;
                };
                let (Some(&va), Some(&vb)) = (verts.get(ia), verts.get(ib)) else {
                    continue;
                };
                if triangles.len() >= MAX_TRIANGLES {
                    return Err(ScanError::TooManyTriangles {
                        count: triangles.len() + 1,
                        limit: MAX_TRIANGLES,
                    });
                }
                let v = [v0, va, vb];
                triangles.push(Triangle {
                    normal: compute_normal(v),
                    v,
                });
            }
        }
    }
    if triangles.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    Ok(triangles)
}

pub(super) fn parse_xyz(bytes: &[u8]) -> Result<Vec<[f64; 3]>, ScanError> {
    if bytes.is_empty() {
        return Err(ScanError::Empty);
    }
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(trimmed)
        .map_err(|err| ScanError::InvalidFormat(format!("XYZ is not valid UTF-8: {err}")))?;
    let mut points = Vec::new();
    let mut first_data_line = true;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = line
            .split(|c: char| c.is_ascii_whitespace() || c == ',' || c == ';')
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.len() < 3 {
            if first_data_line {
                first_data_line = false;
                continue;
            }
            return Err(ScanError::InvalidFormat(
                "XYZ row requires at least 3 numeric coordinates".to_owned(),
            ));
        }
        let (Some(&sx), Some(&sy), Some(&sz)) = (tokens.first(), tokens.get(1), tokens.get(2))
        else {
            continue;
        };
        let parsed = (sx.parse::<f64>(), sy.parse::<f64>(), sz.parse::<f64>());
        match parsed {
            (Ok(x), Ok(y), Ok(z)) => {
                first_data_line = false;
                let p = [x, y, z];
                if !finite_v3(p) {
                    return Err(ScanError::NonFiniteCoordinate);
                }
                if points.len() >= MAX_POINTS {
                    return Err(ScanError::TooManyTriangles {
                        count: points.len() + 1,
                        limit: MAX_POINTS,
                    });
                }
                points.push(p);
            }
            _ if first_data_line => {
                first_data_line = false;
            }
            _ => {
                return Err(ScanError::InvalidFormat(format!(
                    "invalid XYZ coordinates in line `{line}`"
                )));
            }
        }
    }
    if points.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    Ok(points)
}

pub fn parse_scan_bytes(bytes: &[u8], format: ScanFormat) -> Result<ScanCloud, ScanError> {
    match format {
        ScanFormat::Stl => parse_stl(bytes).map(ScanCloud::Mesh),
        ScanFormat::Obj => parse_obj(bytes).map(ScanCloud::Mesh),
        ScanFormat::Ply => parse_ply(bytes),
        ScanFormat::Xyz => parse_xyz(bytes).map(ScanCloud::Points),
    }
}

pub fn parse_scan_file(path: &Path) -> Result<(ScanFormat, ScanCloud), ScanError> {
    let format = ScanFormat::from_path(path).ok_or_else(|| {
        ScanError::InvalidFormat(format!(
            "unsupported scan file extension for `{}` (expected .stl, .obj, .ply, or .xyz)",
            path.display()
        ))
    })?;
    let bytes = std::fs::read(path).map_err(|err| ScanError::Io(err.to_string()))?;
    let cloud = parse_scan_bytes(&bytes, format)?;
    Ok((format, cloud))
}
