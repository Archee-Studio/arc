use std::sync::Arc;

use crate::geom::{Aabb3, TopoId, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::spatial::morton::{determine_range, find_split, morton_3d, normalize_coord};
use crate::mesh::tri::tri_math::{
    closest_point_on_triangle, ray_triangle, triangle_normal_raw, triangles_intersect,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub distance: f64,
    pub point: Vec3,
    pub triangle_index: usize,
    pub topo_id: TopoId,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceHit {
    pub distance: f64,
    pub closest_point: Vec3,
    pub triangle_index: usize,
    pub topo_id: TopoId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshClash {
    pub tri_a: usize,
    pub topo_a: TopoId,
    pub tri_b: usize,
    pub topo_b: TopoId,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    aabb: Aabb3,
    left: usize,
    right: usize,
    is_leaf: bool,
    prim_index: usize,
}

const STACK_CAP: usize = 64;

struct SmallStack<T: Copy, const N: usize> {
    inline: [T; N],
    len: usize,
    overflow: Vec<T>,
}

impl<T: Copy, const N: usize> SmallStack<T, N> {
    fn with_first(init: T, first: T) -> Self {
        let mut stack = Self {
            inline: [init; N],
            len: 0,
            overflow: Vec::new(),
        };
        stack.push(first);
        stack
    }

    #[inline]
    fn push(&mut self, value: T) {
        if let Some(slot) = self.inline.get_mut(self.len) {
            *slot = value;
            self.len += 1;
        } else {
            self.overflow.push(value);
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<T> {
        if let Some(value) = self.overflow.pop() {
            return Some(value);
        }
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.inline.get(self.len).copied()
    }
}

#[derive(Debug, Clone)]
pub struct Lbvh {
    nodes: Vec<Node>,
    root: usize,
    prim_count: usize,
    mesh: Option<Arc<TriMesh>>,
}

impl Lbvh {
    pub fn from_aabbs(boxes: &[Aabb3]) -> Result<Self, MeshError> {
        let n = boxes.len();
        if n == 0 {
            return Err(MeshError::EmptyMesh);
        }
        let first_box = match boxes.first() {
            Some(&b) => b,
            None => return Err(MeshError::EmptyMesh),
        };
        let mut scene_min = first_box.center();
        let mut scene_max = scene_min;
        for b in boxes.iter().skip(1) {
            let c = b.center();
            scene_min = scene_min.min_components(c);
            scene_max = scene_max.max_components(c);
        }
        let span = scene_max - scene_min;

        let mut items: Vec<(u32, usize, Aabb3)> = Vec::with_capacity(n);
        for (idx, &aabb) in boxes.iter().enumerate() {
            let c = aabb.center();
            let nx = normalize_coord(c.x, scene_min.x, span.x);
            let ny = normalize_coord(c.y, scene_min.y, span.y);
            let nz = normalize_coord(c.z, scene_min.z, span.z);
            items.push((morton_3d(nx, ny, nz), idx, aabb));
        }
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        if n == 1 {
            let Some(&only) = items.first() else {
                return Err(MeshError::EmptyMesh);
            };
            let leaf = Node {
                aabb: only.2,
                left: 0,
                right: 0,
                is_leaf: true,
                prim_index: only.1,
            };
            return Ok(Self { nodes: vec![leaf], root: 0, prim_count: 1, mesh: None });
        }

        let internal_count = n - 1;
        let total = internal_count + n;
        let mut nodes = vec![
            Node {
                aabb: first_box,
                left: 0,
                right: 0,
                is_leaf: false,
                prim_index: 0,
            };
            total
        ];
        let mut parent = vec![usize::MAX; total];

        for (i, item) in items.iter().enumerate() {
            if let Some(slot) = nodes.get_mut(internal_count + i) {
                *slot = Node {
                    aabb: item.2,
                    left: 0,
                    right: 0,
                    is_leaf: true,
                    prim_index: item.1,
                };
            }
        }

        let codes: Vec<u32> = items.iter().map(|it| it.0).collect();
        for i in 0..internal_count {
            let (first, last) = determine_range(&codes, i);
            let split = find_split(&codes, first, last);
            let left = if split == first { internal_count + split } else { split };
            let right = if split + 1 == last { internal_count + split + 1 } else { split + 1 };
            if let Some(slot) = nodes.get_mut(i) {
                slot.left = left;
                slot.right = right;
            }
            if let Some(p) = parent.get_mut(left) {
                *p = i;
            }
            if let Some(p) = parent.get_mut(right) {
                *p = i;
            }
        }

        let mut visited = vec![false; internal_count];
        for i in 0..n {
            let mut child = internal_count + i;
            let mut p = match parent.get(child) {
                Some(&v) => v,
                None => usize::MAX,
            };
            while p != usize::MAX {
                let first_visit = match visited.get_mut(p) {
                    Some(v) if !*v => {
                        *v = true;
                        true
                    }
                    _ => false,
                };
                if first_visit {
                    break;
                }
                if let Some(node) = nodes.get(p).copied()
                    && let (Some(l), Some(r)) =
                        (nodes.get(node.left).copied(), nodes.get(node.right).copied())
                {
                    let merged = l.aabb.union(r.aabb);
                    if let Some(slot) = nodes.get_mut(p) {
                        slot.aabb = merged;
                    }
                }
                child = p;
                p = match parent.get(child) {
                    Some(&v) => v,
                    None => usize::MAX,
                };
            }
        }

        Ok(Self { nodes, root: 0, prim_count: n, mesh: None })
    }

    pub fn from_mesh(mesh: &TriMesh) -> Result<Self, MeshError> {
        mesh.validate_buffers()?;
        if mesh.indices.is_empty() {
            return Err(MeshError::EmptyMesh);
        }
        let mut boxes = Vec::with_capacity(mesh.indices.len());
        for ti in 0..mesh.indices.len() {
            boxes.push(mesh.triangle_aabb(ti)?);
        }
        let mut bvh = Self::from_aabbs(&boxes)?;
        bvh.mesh = Some(Arc::new(mesh.clone()));
        Ok(bvh)
    }

    pub(crate) fn attached_mesh(&self) -> Option<&TriMesh> {
        self.mesh.as_deref()
    }

    #[must_use]
    pub fn primitive_count(&self) -> usize {
        self.prim_count
    }

    #[must_use]
    pub fn find_clashes_against(&self, query: Aabb3) -> Vec<usize> {
        let mut hits = Vec::new();
        let mut stack = SmallStack::<usize, STACK_CAP>::with_first(0, self.root);
        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            if !node.aabb.intersects(query) {
                continue;
            }
            if node.is_leaf {
                hits.push(node.prim_index);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        hits.sort_unstable();
        hits
    }

    #[must_use]
    pub fn find_clashes(&self) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();
        let mut stack =
            SmallStack::<(usize, usize), STACK_CAP>::with_first((0, 0), (self.root, self.root));
        while let Some((ia, ib)) = stack.pop() {
            let (Some(a), Some(b)) = (self.nodes.get(ia), self.nodes.get(ib)) else {
                continue;
            };
            if !a.aabb.intersects(b.aabb) {
                continue;
            }
            if ia == ib {
                if !a.is_leaf {
                    stack.push((a.left, a.left));
                    stack.push((a.right, a.right));
                    stack.push((a.left, a.right));
                }
            } else if a.is_leaf && b.is_leaf {
                let pair = if a.prim_index < b.prim_index {
                    (a.prim_index, b.prim_index)
                } else {
                    (b.prim_index, a.prim_index)
                };
                pairs.push(pair);
            } else if a.is_leaf {
                stack.push((ia, b.left));
                stack.push((ia, b.right));
            } else if b.is_leaf || a.aabb.surface_area() >= b.aabb.surface_area() {
                stack.push((a.left, ib));
                stack.push((a.right, ib));
            } else {
                stack.push((ia, b.left));
                stack.push((ia, b.right));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }

    pub fn find_mesh_clashes(
        &self,
        mesh_a: &TriMesh,
        other: &Self,
        mesh_b: &TriMesh,
    ) -> Result<Vec<MeshClash>, MeshError> {
        let mut clashes = Vec::new();
        let mut stack =
            SmallStack::<(usize, usize), STACK_CAP>::with_first((0, 0), (self.root, other.root));
        while let Some((ia, ib)) = stack.pop() {
            let (Some(a), Some(b)) = (self.nodes.get(ia), other.nodes.get(ib)) else {
                continue;
            };
            if !a.aabb.intersects(b.aabb) {
                continue;
            }
            if a.is_leaf && b.is_leaf {
                let (tri_a, topo_a) = mesh_a.triangle(a.prim_index)?;
                let (tri_b, topo_b) = mesh_b.triangle(b.prim_index)?;
                if triangles_intersect(tri_a, tri_b) {
                    clashes.push(MeshClash {
                        tri_a: a.prim_index,
                        topo_a,
                        tri_b: b.prim_index,
                        topo_b,
                    });
                }
            } else if a.is_leaf {
                stack.push((ia, b.left));
                stack.push((ia, b.right));
            } else if b.is_leaf || a.aabb.surface_area() >= b.aabb.surface_area() {
                stack.push((a.left, ib));
                stack.push((a.right, ib));
            } else {
                stack.push((ia, b.left));
                stack.push((ia, b.right));
            }
        }
        clashes.sort_by_key(|c| (c.tri_a, c.tri_b));
        Ok(clashes)
    }

    pub fn raycast(
        &self,
        mesh: &TriMesh,
        origin: Vec3,
        dir: Vec3,
        max_t: f64,
    ) -> Result<Option<RayHit>, MeshError> {
        if !origin.is_finite() || !max_t.is_finite() || max_t < 0.0 {
            return Err(MeshError::InvalidRayDirection);
        }
        let unit_dir = match dir.try_normalize() {
            Ok(d) => d,
            Err(_err) => return Err(MeshError::InvalidRayDirection),
        };
        let mut best_t = max_t;
        let mut best: Option<RayHit> = None;
        let mut stack = SmallStack::<usize, STACK_CAP>::with_first(0, self.root);

        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            if node.aabb.ray_intersect(origin, unit_dir, best_t).is_none() {
                continue;
            }
            if node.is_leaf {
                let (tri, topo_id) = mesh.triangle(node.prim_index)?;
                if let Some(t) = ray_triangle(origin, unit_dir, tri, best_t)
                    && (t < best_t || best.is_none())
                {
                    best_t = t;
                    best = Some(RayHit {
                        distance: t,
                        point: origin + unit_dir.scale(t),
                        triangle_index: node.prim_index,
                        topo_id,
                    });
                }
            } else {
                let dl = self
                    .nodes
                    .get(node.left)
                    .and_then(|n| n.aabb.ray_intersect(origin, unit_dir, best_t));
                let dr = self
                    .nodes
                    .get(node.right)
                    .and_then(|n| n.aabb.ray_intersect(origin, unit_dir, best_t));
                match (dl, dr) {
                    (Some(tl), Some(tr)) if tl <= tr => {
                        stack.push(node.right);
                        stack.push(node.left);
                    }
                    (Some(_), Some(_)) => {
                        stack.push(node.left);
                        stack.push(node.right);
                    }
                    (Some(_), None) => stack.push(node.left),
                    (None, Some(_)) => stack.push(node.right),
                    (None, None) => {}
                }
            }
        }
        Ok(best)
    }

    pub(crate) fn layers(
        &self,
        mesh: &TriMesh,
        origin: Vec3,
        dir: Vec3,
        far: f64,
    ) -> Result<i32, MeshError> {
        let mut layers = 0_i32;
        let mut stack = SmallStack::<usize, STACK_CAP>::with_first(0, self.root);
        while let Some(node) = stack.pop().map(|index| self.nodes.get(index)) {
            let Some(node) = node else {
                continue;
            };
            if node.aabb.ray_intersect(origin, dir, far).is_none() {
                continue;
            }
            if !node.is_leaf {
                stack.push(node.left);
                stack.push(node.right);
                continue;
            }
            let (tri, _) = mesh.triangle(node.prim_index)?;
            if ray_triangle(origin, dir, tri, far).is_some() {
                layers += if triangle_normal_raw(tri).dot(dir) > 0.0 {
                    1
                } else {
                    -1
                };
            }
        }
        Ok(layers)
    }

    pub fn min_distance_to_point(
        &self,
        mesh: &TriMesh,
        point: Vec3,
    ) -> Result<DistanceHit, MeshError> {
        let mut best_dist_sq = f64::INFINITY;
        let mut best: Option<DistanceHit> = None;
        let mut stack = SmallStack::<usize, STACK_CAP>::with_first(0, self.root);

        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            if node.aabb.distance_sq_to_point(point) >= best_dist_sq {
                continue;
            }
            if node.is_leaf {
                let (tri, topo_id) = mesh.triangle(node.prim_index)?;
                let cp = closest_point_on_triangle(point, tri);
                let d_sq = cp.distance_sq(point);
                if d_sq < best_dist_sq {
                    best_dist_sq = d_sq;
                    best = Some(DistanceHit {
                        distance: d_sq.sqrt(),
                        closest_point: cp,
                        triangle_index: node.prim_index,
                        topo_id,
                    });
                }
            } else {
                let dl = self
                    .nodes
                    .get(node.left)
                    .map_or(f64::INFINITY, |n| n.aabb.distance_sq_to_point(point));
                let dr = self
                    .nodes
                    .get(node.right)
                    .map_or(f64::INFINITY, |n| n.aabb.distance_sq_to_point(point));
                if dl <= dr {
                    if dr < best_dist_sq {
                        stack.push(node.right);
                    }
                    if dl < best_dist_sq {
                        stack.push(node.left);
                    }
                } else {
                    if dl < best_dist_sq {
                        stack.push(node.left);
                    }
                    if dr < best_dist_sq {
                        stack.push(node.right);
                    }
                }
            }
        }
        best.ok_or(MeshError::EmptyMesh)
    }

    #[must_use]
    pub fn min_distance_to_aabb(&self, query: Aabb3) -> Option<(usize, f64)> {
        let mut best_sq = f64::INFINITY;
        let mut best_idx = None;
        let mut stack = SmallStack::<usize, STACK_CAP>::with_first(0, self.root);
        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            let lb = node.aabb.distance_sq_to_aabb(query);
            if lb >= best_sq {
                continue;
            }
            if node.is_leaf {
                best_sq = lb;
                best_idx = Some(node.prim_index);
            } else {
                let dl = self
                    .nodes
                    .get(node.left)
                    .map_or(f64::INFINITY, |n| n.aabb.distance_sq_to_aabb(query));
                let dr = self
                    .nodes
                    .get(node.right)
                    .map_or(f64::INFINITY, |n| n.aabb.distance_sq_to_aabb(query));
                if dl <= dr {
                    if dr < best_sq {
                        stack.push(node.right);
                    }
                    if dl < best_sq {
                        stack.push(node.left);
                    }
                } else {
                    if dl < best_sq {
                        stack.push(node.left);
                    }
                    if dr < best_sq {
                        stack.push(node.right);
                    }
                }
            }
        }
        best_idx.map(|i| (i, best_sq.sqrt()))
    }
}
