mod box_prim;
mod revolved_prim;

use std::collections::BTreeSet;

use crate::geom::error::GeomError;
use crate::geom::math::{Aabb3, Transform3, Vec3};
use crate::geom::topo::{TopoId, TopoLineage};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct SolidId(pub(crate) u32);

impl SolidId {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct FaceId(pub(crate) u32);

impl FaceId {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct EdgeId(pub(crate) u32);

impl EdgeId {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct VertexId(pub(crate) u32);

impl VertexId {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Surface {
    Plane {
        origin: Vec3,
        normal: Vec3,
        u_axis: Vec3,
        v_axis: Vec3,
    },
    Cylinder {
        origin: Vec3,
        axis: Vec3,
        radius: f64,
        outward: bool,
    },
    Cone {
        base_origin: Vec3,
        axis: Vec3,
        base_radius: f64,
        top_radius: f64,
        height: f64,
        outward: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FacePatch {
    Disk {
        radius: f64,
        theta_start: f64,
        theta_end: f64,
    },
    Annulus {
        inner_radius: f64,
        outer_radius: f64,
        theta_start: f64,
        theta_end: f64,
    },
    Rect {
        u_min: f64,
        u_max: f64,
        v_min: f64,
        v_max: f64,
    },
    Band {
        z_min: f64,
        z_max: f64,
        theta_start: f64,
        theta_end: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeCurve {
    Line,
    CircleArc {
        center: Vec3,
        axis: Vec3,
        radius: f64,
        theta_start: f64,
        theta_end: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vertex {
    pub id: VertexId,
    pub topo: TopoLineage,
    pub position: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub id: EdgeId,
    pub topo: TopoLineage,
    pub start: VertexId,
    pub end: VertexId,
    pub curve: EdgeCurve,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub id: FaceId,
    pub solid: SolidId,
    pub topo: TopoLineage,
    pub surface: Surface,
    pub patch: FacePatch,
    pub boundary_edges: Vec<EdgeId>,
    pub area: f64,
    pub superseded_by: Option<[FaceId; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SolidKind {
    Box {
        size: Vec3,
    },
    Cylinder {
        radius: f64,
        height: f64,
    },
    Tube {
        inner_radius: f64,
        outer_radius: f64,
        height: f64,
    },
    Frustum {
        base_radius: f64,
        top_radius: f64,
        height: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Solid {
    pub id: SolidId,
    pub topo: TopoLineage,
    pub kind: SolidKind,
    pub pose: Transform3,
    pub faces: Vec<FaceId>,
    pub aabb: Aabb3,
}

#[derive(Debug, Default, Clone)]
pub struct BrepArena {
    solids: Vec<Solid>,
    faces: Vec<Face>,
    edges: Vec<Edge>,
    vertices: Vec<Vertex>,
    topo_index: BTreeSet<TopoId>,
}

impl BrepArena {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn solid_count(&self) -> usize {
        self.solids.len()
    }

    #[must_use]
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn solid(&self, id: SolidId) -> Result<&Solid, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.solids.get(idx).ok_or(GeomError::MissingSolid(id))
    }

    pub fn face(&self, id: FaceId) -> Result<&Face, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.faces.get(idx).ok_or(GeomError::MissingFace(id))
    }

    pub fn edge(&self, id: EdgeId) -> Result<&Edge, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.edges.get(idx).ok_or(GeomError::MissingEdge(id))
    }

    pub fn vertex(&self, id: VertexId) -> Result<&Vertex, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.vertices.get(idx).ok_or(GeomError::MissingVertex(id))
    }

    pub fn find_face_by_topo(&self, topo_id: TopoId) -> Option<&Face> {
        self.faces.iter().find(|f| f.topo.id == topo_id)
    }

    pub fn active_faces(&self, solid_id: SolidId) -> Result<Vec<&Face>, GeomError> {
        let solid = self.solid(solid_id)?;
        let mut out = Vec::with_capacity(solid.faces.len());
        for fid in &solid.faces {
            out.push(self.face(*fid)?);
        }
        Ok(out)
    }

    pub fn face_area_sum(&self, solid_id: SolidId) -> Result<f64, GeomError> {
        let solid = self.solid(solid_id)?;
        let mut sum = 0.0_f64;
        for fid in &solid.faces {
            sum += self.face(*fid)?.area;
        }
        Ok(sum)
    }

    pub(crate) fn insert_vertex(
        &mut self,
        topo: TopoLineage,
        position: Vec3,
    ) -> Result<VertexId, GeomError> {
        self.claim_topo(topo.id)?;
        let raw = u32::try_from(self.vertices.len()).ok().ok_or(GeomError::IndexOverflow)?;
        let id = VertexId(raw);
        self.vertices.push(Vertex { id, topo, position });
        Ok(id)
    }

    pub(crate) fn insert_edge(
        &mut self,
        topo: TopoLineage,
        start: VertexId,
        end: VertexId,
        curve: EdgeCurve,
    ) -> Result<EdgeId, GeomError> {
        self.claim_topo(topo.id)?;
        let raw = u32::try_from(self.edges.len()).ok().ok_or(GeomError::IndexOverflow)?;
        let id = EdgeId(raw);
        self.edges.push(Edge { id, topo, start, end, curve });
        Ok(id)
    }

    pub(crate) fn insert_face(
        &mut self,
        solid: SolidId,
        topo: TopoLineage,
        surface: Surface,
        patch: FacePatch,
        boundary_edges: Vec<EdgeId>,
    ) -> Result<FaceId, GeomError> {
        self.claim_topo(topo.id)?;
        let area = patch_area(surface, patch);
        let raw = u32::try_from(self.faces.len()).ok().ok_or(GeomError::IndexOverflow)?;
        let id = FaceId(raw);
        self.faces.push(Face {
            id,
            solid,
            topo,
            surface,
            patch,
            boundary_edges,
            area,
            superseded_by: None,
        });
        Ok(id)
    }

    pub(crate) fn face_mut(&mut self, id: FaceId) -> Result<&mut Face, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.faces.get_mut(idx).ok_or(GeomError::MissingFace(id))
    }

    pub(crate) fn solid_mut(&mut self, id: SolidId) -> Result<&mut Solid, GeomError> {
        let idx = usize::try_from(id.0).ok().ok_or(GeomError::IndexOverflow)?;
        self.solids.get_mut(idx).ok_or(GeomError::MissingSolid(id))
    }

    pub(crate) fn claim_topo(&mut self, id: TopoId) -> Result<(), GeomError> {
        if !self.topo_index.insert(id) {
            return Err(GeomError::DuplicateTopoId(id));
        }
        Ok(())
    }

    pub(crate) fn push_solid(&mut self, solid: Solid) {
        self.solids.push(solid);
    }

    pub(crate) fn next_solid_id(&self) -> Result<SolidId, GeomError> {
        let raw = u32::try_from(self.solids.len()).ok().ok_or(GeomError::IndexOverflow)?;
        Ok(SolidId(raw))
    }
}

pub(crate) fn validate_positive(name: &'static str, value: f64) -> Result<(), GeomError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name, value });
    }
    Ok(())
}

pub(crate) fn patch_area(surface: Surface, patch: FacePatch) -> f64 {
    match (surface, patch) {
        (Surface::Plane { .. }, FacePatch::Disk { radius, theta_start, theta_end }) => {
            0.5 * (theta_end - theta_start) * radius * radius
        }
        (
            Surface::Plane { .. },
            FacePatch::Annulus { inner_radius, outer_radius, theta_start, theta_end },
        ) => 0.5 * (theta_end - theta_start) * (outer_radius * outer_radius - inner_radius * inner_radius),
        (Surface::Plane { .. }, FacePatch::Rect { u_min, u_max, v_min, v_max }) => {
            (u_max - u_min) * (v_max - v_min)
        }
        (Surface::Cylinder { radius, .. }, FacePatch::Band { z_min, z_max, theta_start, theta_end }) => {
            radius * (theta_end - theta_start) * (z_max - z_min)
        }
        (
            Surface::Cone { base_radius, top_radius, height, .. },
            FacePatch::Band { z_min, z_max, theta_start, theta_end },
        ) => {
            let t0 = z_min / height;
            let t1 = z_max / height;
            let r0 = base_radius + (top_radius - base_radius) * t0;
            let r1 = base_radius + (top_radius - base_radius) * t1;
            let dz = z_max - z_min;
            let slant = dz.hypot(r1 - r0);
            0.5 * (theta_end - theta_start) * (r0 + r1) * slant
        }
        _ => 0.0,
    }
}
