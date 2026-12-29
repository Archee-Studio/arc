use std::collections::BTreeMap;

use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::TriMesh;

use super::error::CaeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementKind {
    Bar2,
    Tri3,
    Quad4,
    Tet4,
    Hex8,
}

impl ElementKind {
    #[must_use]
    pub const fn node_count(self) -> usize {
        match self {
            Self::Bar2 => 2,
            Self::Tri3 => 3,
            Self::Quad4 => 4,
            Self::Tet4 => 4,
            Self::Hex8 => 8,
        }
    }

    #[must_use]
    pub const fn dim(self) -> u8 {
        match self {
            Self::Bar2 => 1,
            Self::Tri3 | Self::Quad4 => 2,
            Self::Tet4 | Self::Hex8 => 3,
        }
    }

    #[must_use]
    pub const fn gmsh_code(self) -> u64 {
        match self {
            Self::Bar2 => 1,
            Self::Tri3 => 2,
            Self::Quad4 => 3,
            Self::Tet4 => 4,
            Self::Hex8 => 5,
        }
    }

    pub fn from_gmsh_code(code: u64) -> Result<Self, CaeError> {
        match code {
            1 => Ok(Self::Bar2),
            2 => Ok(Self::Tri3),
            3 => Ok(Self::Quad4),
            4 => Ok(Self::Tet4),
            5 => Ok(Self::Hex8),
            _ => Err(CaeError::InvalidElementType { format: "gmsh", code }),
        }
    }

    #[must_use]
    pub const fn vtk_code(self) -> u64 {
        match self {
            Self::Bar2 => 3,
            Self::Tri3 => 5,
            Self::Quad4 => 9,
            Self::Tet4 => 10,
            Self::Hex8 => 12,
        }
    }

    pub fn from_vtk_code(code: u64) -> Result<Self, CaeError> {
        match code {
            3 => Ok(Self::Bar2),
            5 => Ok(Self::Tri3),
            9 => Ok(Self::Quad4),
            10 => Ok(Self::Tet4),
            12 => Ok(Self::Hex8),
            _ => Err(CaeError::InvalidElementType { format: "vtk", code }),
        }
    }

    #[must_use]
    pub const fn nastran_card(self) -> &'static str {
        match self {
            Self::Bar2 => "CBAR",
            Self::Tri3 => "CTRIA3",
            Self::Quad4 => "CQUAD4",
            Self::Tet4 => "CTETRA",
            Self::Hex8 => "CHEXA",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaeNode {
    pub id: u64,
    pub pos: Vec3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaeElement {
    pub id: u64,
    pub kind: ElementKind,
    pub material_id: u64,
    pub nodes: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialSpec {
    pub id: u64,
    pub youngs_modulus: f64,
    pub poissons_ratio: f64,
    pub density: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BcKind {
    Spc1,
    Force,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BcEntry {
    pub set_id: u64,
    pub kind: BcKind,
    pub components: u64,
    pub node_ids: Vec<u64>,
    pub magnitude: f64,
    pub direction: Vec3,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CaeMesh {
    pub nodes: Vec<CaeNode>,
    pub elements: Vec<CaeElement>,
    pub material_groups: BTreeMap<u64, MaterialSpec>,
    pub bc_sets: BTreeMap<u64, Vec<BcEntry>>,
    pub node_scalars: BTreeMap<String, Vec<f64>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiftReport {
    pub lifted_nodes: usize,
    pub lifted_elements: usize,
    pub skipped_sections: Vec<String>,
}

impl CaeMesh {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_tri_mesh(mesh: &TriMesh, material_id: u64) -> Result<Self, CaeError> {
        mesh.validate_buffers()?;
        if mesh.vertex_count() == 0 || mesh.triangle_count() == 0 {
            return Err(CaeError::EmptyMesh);
        }
        let mut nodes = Vec::with_capacity(mesh.vertex_count());
        for i in 0..mesh.vertex_count() {
            let idx_u32 = u32::try_from(i)
                .map_err(|_err| CaeError::Overflow { field: "tri_mesh vertex index" })?;
            let pos = mesh.vertex(idx_u32)?;
            if !pos.is_finite() {
                return Err(CaeError::NonFiniteValue {
                    field: "tri_mesh vertex",
                    value: pos.x,
                });
            }
            let id = u64::try_from(i)
                .map_err(|_err| CaeError::Overflow { field: "node id" })?
                .checked_add(1)
                .ok_or(CaeError::Overflow { field: "node id" })?;
            nodes.push(CaeNode { id, pos });
        }

        let mut elements = Vec::with_capacity(mesh.triangle_count());
        for (ti, tri) in mesh.indices.iter().enumerate() {
            let eid = u64::try_from(ti)
                .map_err(|_err| CaeError::Overflow { field: "element id" })?
                .checked_add(1)
                .ok_or(CaeError::Overflow { field: "element id" })?;
            let n0 = u64::from(tri[0])
                .checked_add(1)
                .ok_or(CaeError::Overflow { field: "node id" })?;
            let n1 = u64::from(tri[1])
                .checked_add(1)
                .ok_or(CaeError::Overflow { field: "node id" })?;
            let n2 = u64::from(tri[2])
                .checked_add(1)
                .ok_or(CaeError::Overflow { field: "node id" })?;
            elements.push(CaeElement {
                id: eid,
                kind: ElementKind::Tri3,
                material_id,
                nodes: vec![n0, n1, n2],
            });
        }

        Ok(Self {
            nodes,
            elements,
            material_groups: BTreeMap::new(),
            bc_sets: BTreeMap::new(),
            node_scalars: BTreeMap::new(),
        })
    }

    pub fn node_index_map(&self) -> Result<BTreeMap<u64, usize>, CaeError> {
        let mut map = BTreeMap::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            if !node.pos.is_finite() {
                return Err(CaeError::NonFiniteValue {
                    field: "node coordinate",
                    value: node.pos.x,
                });
            }
            if map.insert(node.id, idx).is_some() {
                return Err(CaeError::DuplicateNodeId { id: node.id });
            }
        }
        Ok(map)
    }

    pub fn aabb(&self) -> Result<Aabb3, CaeError> {
        let first = self.nodes.first().ok_or(CaeError::EmptyMesh)?;
        if !first.pos.is_finite() {
            return Err(CaeError::NonFiniteValue {
                field: "node coordinate",
                value: first.pos.x,
            });
        }
        let mut min = first.pos;
        let mut max = first.pos;
        for node in self.nodes.iter().skip(1) {
            if !node.pos.is_finite() {
                return Err(CaeError::NonFiniteValue {
                    field: "node coordinate",
                    value: node.pos.x,
                });
            }
            min = min.min_components(node.pos);
            max = max.max_components(node.pos);
        }
        Ok(Aabb3::try_new(min, max)?)
    }

    pub fn canonical_nodes(&self) -> Vec<CaeNode> {
        let mut sorted = self.nodes.clone();
        sorted.sort_by_key(|n| n.id);
        sorted
    }

    pub fn canonical_elements(&self) -> Vec<CaeElement> {
        let mut sorted = self.elements.clone();
        sorted.sort_by_key(|e| e.id);
        sorted
    }
}

pub(super) fn normalize_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

pub(super) fn fmt_f64(v: f64) -> Result<String, CaeError> {
    if !v.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "float output", value: v });
    }
    let clean = normalize_zero(v);
    Ok(format!("{clean:.12e}"))
}
