use std::collections::BTreeMap;
use std::fmt::Write;

use arc_kernel::geom::TopoId;
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::GltfError;
use crate::mcad::num::{finite_f64, validate_name};

const TOPO_PREFIX_LEN: usize = 16;

pub fn encode_obj(name: &str, mesh: &TriMesh) -> Result<String, GltfError> {
    validate_name(name)?;
    if name.chars().any(char::is_whitespace) {
        return Err(GltfError::InvalidName {
            reason: "obj object name must not contain whitespace",
        });
    }
    mesh.validate_buffers()?;
    let vertex_count = mesh.vertex_count();
    let tri_count = mesh.triangle_count();
    if tri_count == 0 {
        return Err(GltfError::EmptyMesh);
    }

    let mut out = String::new();
    writeln!(out, "o {name}").map_err(|err| GltfError::Format(err.to_string()))?;

    for vi in 0..vertex_count {
        let vi_u32 = u32::try_from(vi)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "obj vertex index" })?;
        let p = mesh.vertex(vi_u32)?;
        let x = finite_f64(p.x)?;
        let y = finite_f64(p.y)?;
        let z = finite_f64(p.z)?;
        writeln!(out, "v {x} {y} {z}").map_err(|err| GltfError::Format(err.to_string()))?;
    }

    let mut groups: BTreeMap<TopoId, Vec<[u32; 3]>> = BTreeMap::new();
    for ti in 0..tri_count {
        let Some(&tri) = mesh.indices.get(ti) else {
            return Err(GltfError::EmptyMesh);
        };
        let Some(&topo_id) = mesh.topo_tags.get(ti) else {
            return Err(GltfError::EmptyMesh);
        };
        for idx in tri {
            let idx_usize = usize::try_from(idx)
                .ok()
                .ok_or(GltfError::IntegerOverflow { field: "obj face index" })?;
            if idx_usize >= vertex_count {
                return Err(GltfError::IndexOutOfBounds { index: idx, vertex_count });
            }
        }
        groups.entry(topo_id).or_default().push(tri);
    }

    for (topo_id, tris) in groups {
        let hex = topo_id.to_hex();
        let prefix = hex.get(..TOPO_PREFIX_LEN).unwrap_or(hex.as_str());
        writeln!(out, "usemtl topo_{prefix}")
            .map_err(|err| GltfError::Format(err.to_string()))?;
        for [a, b, c] in tris {
            let i0 = a
                .checked_add(1)
                .ok_or(GltfError::IntegerOverflow { field: "obj 1-based index" })?;
            let i1 = b
                .checked_add(1)
                .ok_or(GltfError::IntegerOverflow { field: "obj 1-based index" })?;
            let i2 = c
                .checked_add(1)
                .ok_or(GltfError::IntegerOverflow { field: "obj 1-based index" })?;
            writeln!(out, "f {i0} {i1} {i2}")
                .map_err(|err| GltfError::Format(err.to_string()))?;
        }
    }

    Ok(out)
}
