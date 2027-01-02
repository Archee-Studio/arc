mod emit;
mod parse;
#[cfg(test)]
mod tests;
mod usdc;

use arc_kernel::geom::Aabb3;
use arc_kernel::mesh::{MeshError, TriMesh};
use thiserror::Error;

pub use emit::{encode_usda, encode_usda_scene, encode_usda_solids};
pub use parse::parse_usda;
pub use usdc::{UsdcHeader, UsdcSection, parse_usdc_header, read_usdc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsdUpAxis {
    Y,
    #[default]
    Z,
}

impl UsdUpAxis {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().trim_matches('"').trim_matches('\'') {
            "Y" | "y" => Some(Self::Y),
            "Z" | "z" => Some(Self::Z),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsdStageMeta {
    pub default_prim: String,
    pub meters_per_unit: f64,
    pub up_axis: UsdUpAxis,
}

impl Default for UsdStageMeta {
    fn default() -> Self {
        Self {
            default_prim: "World".to_owned(),
            meters_per_unit: 0.001,
            up_axis: UsdUpAxis::Z,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UsdMeshPart<'a> {
    pub name: String,
    pub mesh: &'a TriMesh,
    pub translation: [f64; 3],
    pub rotation_xyz_deg: [f64; 3],
    pub scale: [f64; 3],
    pub transform: Option<[f64; 16]>,
    pub display_color: Option<[f32; 3]>,
    pub normals: Option<&'a [[f32; 3]]>,
}

#[derive(Debug, Clone)]
pub struct UsdNode {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub parent: Option<usize>,
    pub local_matrix: [f64; 16],
    pub world_matrix: [f64; 16],
}

#[derive(Debug, Clone)]
pub struct UsdMesh {
    pub name: String,
    pub path: String,
    pub mesh: TriMesh,
    pub normals: Option<Vec<[f32; 3]>>,
    pub display_color: Option<[f32; 3]>,
    pub world_matrix: [f64; 16],
}

#[derive(Debug, Clone)]
pub struct UsdDocument {
    pub format: &'static str,
    pub version: String,
    pub meta: UsdStageMeta,
    pub nodes: Vec<UsdNode>,
    pub meshes: Vec<UsdMesh>,
    pub bounds: Option<Aabb3>,
    pub total_triangles: usize,
    pub total_vertices: usize,
    pub total_volume: f64,
}

#[derive(Debug, Error)]
pub enum UsdError {
    #[error("mesh error: {0}")]
    Mesh(#[from] MeshError),
    #[error("formatting failed: {0}")]
    Format(String),
    #[error("invalid USD input: {reason}")]
    Invalid { reason: String },
    #[error("unsupported USD feature: {reason}")]
    Unsupported { reason: String },
    #[error("non-finite floating-point value in {context}")]
    NonFinite { context: &'static str },
    #[error("integer overflow in {context}")]
    Overflow { context: &'static str },
    #[error("USD document contains no mesh geometry")]
    EmptyGeometry,
    #[error("USD input is not valid UTF-8")]
    InvalidUtf8,
}

#[must_use]
pub fn looks_usda(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes)
        .is_ok_and(|text| text.trim_start().starts_with("#usda"))
}

#[must_use]
pub fn looks_usdc(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PXR-USDC")
}

pub fn read_usd(bytes: &[u8]) -> Result<UsdDocument, UsdError> {
    if looks_usdc(bytes) {
        return read_usdc(bytes);
    }
    let text = std::str::from_utf8(bytes).ok().ok_or(UsdError::InvalidUtf8)?;
    parse_usda(text)
}

pub(crate) fn sanitize_prim_name(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit())
    {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn make_unique_name(base: &str, used: &mut std::collections::BTreeSet<String>) -> String {
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut idx = 1_usize;
    loop {
        let candidate = format!("{base}_{idx}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        idx = idx.saturating_add(1);
    }
}

pub(crate) fn finalize_stats(meshes: &[UsdMesh]) -> (Option<Aabb3>, usize, usize, f64) {
    let (mut bmin, mut bmax): (Option<arc_kernel::geom::Vec3>, Option<arc_kernel::geom::Vec3>) =
        (None, None);
    let mut tris = 0_usize;
    let mut verts = 0_usize;
    let mut volume = 0.0_f64;
    for item in meshes {
        tris = tris.saturating_add(item.mesh.triangle_count());
        verts = verts.saturating_add(item.mesh.vertex_count());
        if let Ok(v) = item.mesh.signed_volume() {
            volume += v;
        }
        if let Ok(bb) = item.mesh.aabb() {
            bmin = Some(bmin.map_or(bb.min, |cur| cur.min_components(bb.min)));
            bmax = Some(bmax.map_or(bb.max, |cur| cur.max_components(bb.max)));
        }
    }
    let bounds = match (bmin, bmax) {
        (Some(mn), Some(mx)) => Aabb3::try_new(mn, mx).ok(),
        _ => None,
    };
    (bounds, tris, verts, volume)
}

pub(crate) fn compose_usd_xform(
    translation: [f64; 3],
    rotation_xyz_deg: [f64; 3],
    scale: [f64; 3],
) -> [f64; 16] {
    let rx = rotation_xyz_deg[0].to_radians();
    let ry = rotation_xyz_deg[1].to_radians();
    let rz = rotation_xyz_deg[2].to_radians();
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();
    let (sz, cz) = rz.sin_cos();
    let r00 = cy * cz;
    let r01 = sx * sy * cz - cx * sz;
    let r02 = cx * sy * cz + sx * sz;
    let r10 = cy * sz;
    let r11 = sx * sy * sz + cx * cz;
    let r12 = cx * sy * sz - sx * cz;
    let r20 = -sy;
    let r21 = sx * cy;
    let r22 = cx * cy;
    [
        r00 * scale[0],
        r10 * scale[0],
        r20 * scale[0],
        0.0,
        r01 * scale[1],
        r11 * scale[1],
        r21 * scale[1],
        0.0,
        r02 * scale[2],
        r12 * scale[2],
        r22 * scale[2],
        0.0,
        translation[0],
        translation[1],
        translation[2],
        1.0,
    ]
}
