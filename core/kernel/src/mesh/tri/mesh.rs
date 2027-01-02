use std::collections::{BTreeMap, BTreeSet};

use crate::geom::{Aabb3, TopoId, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::solid::skin::Skin;

#[derive(Debug, Clone, Default)]
pub struct TriMesh {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub zs: Vec<f64>,
    pub indices: Vec<[u32; 3]>,
    pub topo_tags: Vec<TopoId>,
}

impl TriMesh {
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.xs.len()
    }

    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len()
    }

    pub fn push_vertex(&mut self, p: Vec3) -> Result<u32, MeshError> {
        let Ok(idx) = u32::try_from(self.xs.len()) else {
            return Err(MeshError::IndexOverflow);
        };
        self.xs.push(p.x);
        self.ys.push(p.y);
        self.zs.push(p.z);
        Ok(idx)
    }

    pub fn push_triangle(&mut self, tri: [u32; 3], topo_id: TopoId) -> Result<(), MeshError> {
        let v_count = self.xs.len();
        for idx in tri {
            let Ok(i) = usize::try_from(idx) else {
                return Err(MeshError::IndexOverflow);
            };
            if i >= v_count {
                return Err(MeshError::IndexOutOfBounds { index: idx, vertex_count: v_count });
            }
        }
        self.indices.push(tri);
        self.topo_tags.push(topo_id);
        Ok(())
    }

    pub fn of_skin(name: &str, skin: &Skin, scale: f64) -> Result<Self, MeshError> {
        let topo = TopoId::derive(name, "solid", "")?;
        let mut out = Self::default();
        for point in &skin.points {
            let p = *point * scale;
            let _index = out.push_vertex(Vec3::new(p.x, p.y, p.z))?;
        }
        for face in &skin.faces {
            let mut corners = [0_u32; 3];
            for (slot, &index) in corners.iter_mut().zip(face) {
                let Ok(idx) = u32::try_from(index) else {
                    return Err(MeshError::IndexOverflow);
                };
                *slot = idx;
            }
            out.push_triangle(corners, topo)?;
        }
        Ok(out)
    }

    pub fn of_surface(
        surface: &crate::geom::SolidTriSurface,
        scale: f64,
    ) -> Result<Self, MeshError> {
        let mut out = Self::default();
        for &point in &surface.positions {
            let _index = out.push_vertex(point.scale(scale))?;
        }
        for (&tri, &topo) in surface.triangles.iter().zip(&surface.face_topos) {
            out.push_triangle(tri, topo)?;
        }
        Ok(out)
    }

    pub fn validate_buffers(&self) -> Result<(), MeshError> {
        if self.xs.len() != self.ys.len() || self.xs.len() != self.zs.len() {
            return Err(MeshError::InvalidBufferLengths {
                vertices: self.xs.len(),
                indices: self.indices.len(),
                tags: self.topo_tags.len(),
            });
        }
        if self.indices.len() != self.topo_tags.len() {
            return Err(MeshError::InvalidBufferLengths {
                vertices: self.xs.len(),
                indices: self.indices.len(),
                tags: self.topo_tags.len(),
            });
        }
        Ok(())
    }

    pub fn vertex(&self, index: u32) -> Result<Vec3, MeshError> {
        let Ok(i) = usize::try_from(index) else {
            return Err(MeshError::IndexOverflow);
        };
        let (Some(&x), Some(&y), Some(&z)) = (self.xs.get(i), self.ys.get(i), self.zs.get(i)) else {
            return Err(MeshError::IndexOutOfBounds { index, vertex_count: self.xs.len() });
        };
        Ok(Vec3::new(x, y, z))
    }

    pub fn triangle(&self, tri_index: usize) -> Result<([Vec3; 3], TopoId), MeshError> {
        let Some(&idx) = self.indices.get(tri_index) else {
            return Err(MeshError::TriangleOutOfBounds { triangle: tri_index });
        };
        let Some(&tag) = self.topo_tags.get(tri_index) else {
            return Err(MeshError::TriangleOutOfBounds { triangle: tri_index });
        };
        let a = self.vertex(idx[0])?;
        let b = self.vertex(idx[1])?;
        let c = self.vertex(idx[2])?;
        Ok(([a, b, c], tag))
    }

    pub fn triangle_aabb(&self, tri_index: usize) -> Result<Aabb3, MeshError> {
        let ([a, b, c], _tag) = self.triangle(tri_index)?;
        let min = a.min_components(b).min_components(c);
        let max = a.max_components(b).max_components(c);
        Ok(Aabb3::try_new(min, max)?)
    }

    pub fn aabb(&self) -> Result<Aabb3, MeshError> {
        self.validate_buffers()?;
        if self.indices.is_empty() {
            return Err(MeshError::EmptyMesh);
        }
        let ([p0, p1, p2], _tag) = self.triangle(0)?;
        let mut min = p0.min_components(p1).min_components(p2);
        let mut max = p0.max_components(p1).max_components(p2);
        for ti in 1..self.indices.len() {
            let ([a, b, c], _t) = self.triangle(ti)?;
            min = min.min_components(a).min_components(b).min_components(c);
            max = max.max_components(a).max_components(b).max_components(c);
        }
        Ok(Aabb3::try_new(min, max)?)
    }

    pub fn signed_volume(&self) -> Result<f64, MeshError> {
        self.validate_buffers()?;
        if self.indices.is_empty() {
            return Ok(0.0);
        }
        let ([origin, _, _], _) = self.triangle(0)?;
        let mut total = 0.0_f64;
        for ti in 0..self.indices.len() {
            let ([a, b, c], _tag) = self.triangle(ti)?;
            total += (a - origin).dot((b - origin).cross(c - origin));
        }
        Ok(total / 6.0)
    }

    pub fn surface_area(&self) -> Result<f64, MeshError> {
        self.validate_buffers()?;
        let mut total = 0.0_f64;
        for ti in 0..self.indices.len() {
            let ([a, b, c], _tag) = self.triangle(ti)?;
            total += 0.5 * (b - a).cross(c - a).norm();
        }
        Ok(total)
    }

    pub fn face_area_for_topo(&self, topo_id: TopoId) -> Result<f64, MeshError> {
        self.validate_buffers()?;
        let mut total = 0.0_f64;
        for ti in 0..self.indices.len() {
            let ([a, b, c], tag) = self.triangle(ti)?;
            if tag == topo_id {
                total += 0.5 * (b - a).cross(c - a).norm();
            }
        }
        Ok(total)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EdgeCounts {
    forward: usize,
    backward: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatertightReport {
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub euler_characteristic: i64,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub inconsistent_orientation_edges: usize,
    pub is_watertight: bool,
    pub is_oriented_manifold: bool,
}

pub fn validate_watertight(mesh: &TriMesh) -> Result<WatertightReport, MeshError> {
    mesh.validate_buffers()?;
    if mesh.indices.is_empty() {
        return Err(MeshError::EmptyMesh);
    }

    let mut used_vertices = BTreeSet::new();
    let mut edges: BTreeMap<(u32, u32), EdgeCounts> = BTreeMap::new();

    for tri in &mesh.indices {
        for &v in tri {
            let Ok(vi) = usize::try_from(v) else {
                return Err(MeshError::IndexOverflow);
            };
            if vi >= mesh.xs.len() {
                return Err(MeshError::IndexOutOfBounds { index: v, vertex_count: mesh.xs.len() });
            }
            let _inserted = used_vertices.insert(v);
        }
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let (key, is_forward) = if a < b { ((a, b), true) } else { ((b, a), false) };
            let entry = edges.entry(key).or_insert(EdgeCounts { forward: 0, backward: 0 });
            if is_forward {
                entry.forward += 1;
            } else {
                entry.backward += 1;
            }
        }
    }

    let mut boundary_edges = 0_usize;
    let mut non_manifold_edges = 0_usize;
    let mut inconsistent_orientation_edges = 0_usize;

    for counts in edges.values() {
        let total = counts.forward + counts.backward;
        if total == 1 {
            boundary_edges += 1;
        } else if total > 2 {
            non_manifold_edges += 1;
        } else if counts.forward != 1 || counts.backward != 1 {
            inconsistent_orientation_edges += 1;
        }
    }

    let v_count = used_vertices.len();
    let e_count = edges.len();
    let f_count = mesh.indices.len();
    let Ok(v_i64) = i64::try_from(v_count) else {
        return Err(MeshError::IndexOverflow);
    };
    let Ok(e_i64) = i64::try_from(e_count) else {
        return Err(MeshError::IndexOverflow);
    };
    let Ok(f_i64) = i64::try_from(f_count) else {
        return Err(MeshError::IndexOverflow);
    };
    let euler = v_i64 - e_i64 + f_i64;
    let is_watertight = boundary_edges == 0 && non_manifold_edges == 0;
    let is_oriented_manifold = is_watertight && inconsistent_orientation_edges == 0;

    Ok(WatertightReport {
        vertex_count: v_count,
        edge_count: e_count,
        face_count: f_count,
        euler_characteristic: euler,
        boundary_edges,
        non_manifold_edges,
        inconsistent_orientation_edges,
        is_watertight,
        is_oriented_manifold,
    })
}
