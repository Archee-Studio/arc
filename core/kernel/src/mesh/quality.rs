use crate::geom::Vec3;

use crate::mesh::tri::mesh::{validate_watertight, TriMesh};
use crate::mesh::tri::tri_math::triangle_area;

const MAX_ASPECT_RATIO_CAP: f64 = 1e12;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshQualityPolicy {
    pub max_aspect_ratio: f64,
    pub min_angle_deg: f64,
    pub min_triangle_area: f64,
    pub require_watertight: bool,
}

impl Default for MeshQualityPolicy {
    fn default() -> Self {
        Self {
            max_aspect_ratio: 10.0,
            min_angle_deg: 5.0,
            min_triangle_area: 1e-12,
            require_watertight: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshQualityReport {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub euler_characteristic: i64,
    pub watertight: bool,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate_triangles: usize,
    pub max_aspect_ratio: f64,
    pub mean_aspect_ratio: f64,
    pub min_angle_deg: f64,
    pub surface_area: f64,
    pub passed_policy: bool,
    pub violations: Vec<String>,
}

fn interior_angle_deg(u: Vec3, v: Vec3) -> f64 {
    let angle = u.cross(v).norm().atan2(u.dot(v)).to_degrees();
    if angle.is_finite() { angle } else { 0.0 }
}

fn clamp_aspect_ratio(longest_edge: f64, area: f64) -> f64 {
    let denom = 2.0 * area;
    if !denom.is_finite() || denom <= 0.0 {
        return MAX_ASPECT_RATIO_CAP;
    }
    let ratio = (longest_edge * longest_edge) / denom;
    if !ratio.is_finite() || ratio > MAX_ASPECT_RATIO_CAP {
        MAX_ASPECT_RATIO_CAP
    } else if ratio < 1.0 {
        1.0
    } else {
        ratio
    }
}

#[must_use]
pub fn evaluate_mesh_quality(mesh: &TriMesh, policy: &MeshQualityPolicy) -> MeshQualityReport {
    let mut violations = Vec::new();
    let (
        vertex_count,
        triangle_count,
        euler_characteristic,
        watertight,
        boundary_edges,
        non_manifold_edges,
        wt_ok,
    ) = match validate_watertight(mesh) {
        Ok(wt) => (
            wt.vertex_count,
            wt.face_count,
            wt.euler_characteristic,
            wt.is_watertight,
            wt.boundary_edges,
            wt.non_manifold_edges,
            true,
        ),
        Err(err) => {
            violations.push(format!("watertight check failed: {err}"));
            (mesh.vertex_count(), mesh.triangle_count(), 0_i64, false, 0_usize, 0_usize, false)
        }
    };

    let mut degenerate_triangles = 0_usize;
    let mut max_aspect_ratio = 0.0_f64;
    let mut aspect_sum = 0.0_f64;
    let mut aspect_count = 0.0_f64;
    let mut min_angle_deg = f64::INFINITY;
    let mut surface_area = 0.0_f64;

    for ti in 0..mesh.indices.len() {
        let Ok(([a, b, c], _tag)) = mesh.triangle(ti) else {
            degenerate_triangles += 1;
            min_angle_deg = min_angle_deg.min(0.0);
            continue;
        };
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            degenerate_triangles += 1;
            min_angle_deg = min_angle_deg.min(0.0);
            continue;
        }
        let ab = b - a;
        let bc = c - b;
        let ca = a - c;
        let la = bc.norm();
        let lb = ca.norm();
        let lc = ab.norm();
        let area = triangle_area([a, b, c]);
        if area.is_finite() && area > 0.0 {
            surface_area += area;
        }
        let edge_invalid = !la.is_finite()
            || !lb.is_finite()
            || !lc.is_finite()
            || la <= 0.0
            || lb <= 0.0
            || lc <= 0.0;
        let area_invalid = !area.is_finite() || area <= 0.0 || area < policy.min_triangle_area;
        if edge_invalid || area_invalid {
            degenerate_triangles += 1;
            max_aspect_ratio = max_aspect_ratio.max(MAX_ASPECT_RATIO_CAP);
            aspect_sum += MAX_ASPECT_RATIO_CAP;
            aspect_count += 1.0;
            min_angle_deg = min_angle_deg.min(0.0);
            continue;
        }
        let longest = la.max(lb).max(lc);
        let aspect = clamp_aspect_ratio(longest, area);
        max_aspect_ratio = max_aspect_ratio.max(aspect);
        aspect_sum += aspect;
        aspect_count += 1.0;

        let ang_a = interior_angle_deg(ab, c - a);
        let ang_b = interior_angle_deg(bc, a - b);
        let ang_c = interior_angle_deg(ca, b - c);
        min_angle_deg = min_angle_deg.min(ang_a).min(ang_b).min(ang_c);
    }

    let mean_aspect_ratio = if aspect_count > 0.0 {
        let mean = aspect_sum / aspect_count;
        if mean.is_finite() { mean } else { MAX_ASPECT_RATIO_CAP }
    } else {
        0.0
    };
    if !min_angle_deg.is_finite() {
        min_angle_deg = 0.0;
    }

    if policy.require_watertight && !watertight && wt_ok {
        if boundary_edges > 0 {
            violations.push(format!("mesh is not watertight: {boundary_edges} boundary edges"));
        }
        if non_manifold_edges > 0 {
            violations
                .push(format!("mesh is not watertight: {non_manifold_edges} non-manifold edges"));
        }
    }
    if degenerate_triangles > 0 {
        violations.push(format!("mesh contains {degenerate_triangles} degenerate triangles"));
    }
    if triangle_count > 0 && max_aspect_ratio > policy.max_aspect_ratio {
        violations.push(format!(
            "max aspect ratio {max_aspect_ratio:.3} exceeds limit {:.3}",
            policy.max_aspect_ratio
        ));
    }
    if triangle_count > 0 && min_angle_deg < policy.min_angle_deg {
        violations.push(format!(
            "min angle {min_angle_deg:.3} deg below limit {:.3} deg",
            policy.min_angle_deg
        ));
    }

    let passed_policy = violations.is_empty();
    MeshQualityReport {
        vertex_count,
        triangle_count,
        euler_characteristic,
        watertight,
        boundary_edges,
        non_manifold_edges,
        degenerate_triangles,
        max_aspect_ratio,
        mean_aspect_ratio,
        min_angle_deg,
        surface_area,
        passed_policy,
        violations,
    }
}

#[cfg(test)]
mod tests {
    use crate::geom::{TopoId, Vec3};

    use super::{evaluate_mesh_quality, MeshQualityPolicy};
    use crate::mesh::error::MeshError;
    use crate::mesh::spatial::lbvh::Lbvh;
    use crate::mesh::spatial::SpatialQuery;
    use crate::mesh::tri::mesh::TriMesh;

    fn make_unit_cube(include_right_face: bool) -> Result<TriMesh, MeshError> {
        let mut mesh = TriMesh::default();
        let verts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
        ];
        for v in verts {
            let _idx = mesh.push_vertex(v)?;
        }
        let tag = TopoId::derive("test.cube", "face", "unit")?;
        let base_tris = [
            [0_u32, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
        ];
        for tri in base_tris {
            mesh.push_triangle(tri, tag)?;
        }
        if include_right_face {
            mesh.push_triangle([1, 2, 6], tag)?;
            mesh.push_triangle([1, 6, 5], tag)?;
        }
        Ok(mesh)
    }

    #[test]
    fn closed_unit_cube_passes_default_policy() {
        let cube = make_unit_cube(true);
        assert!(cube.is_ok(), "{cube:?}");
        if let Ok(cube) = cube {
            let report = evaluate_mesh_quality(&cube, &MeshQualityPolicy::default());
            assert!(report.watertight);
            assert_eq!(report.vertex_count, 8);
            assert_eq!(report.triangle_count, 12);
            assert_eq!(report.euler_characteristic, 2);
            assert_eq!(report.boundary_edges, 0);
            assert_eq!(report.non_manifold_edges, 0);
            assert_eq!(report.degenerate_triangles, 0);
            assert!((report.surface_area - 6.0).abs() < 1e-9);
            assert!((report.min_angle_deg - 45.0).abs() < 1e-6);
            assert!((report.max_aspect_ratio - 2.0).abs() < 1e-6);
            assert!((report.mean_aspect_ratio - 2.0).abs() < 1e-6);
            assert!(report.passed_policy);
            assert!(report.violations.is_empty());
        }
    }

    #[test]
    fn open_cube_fails_strict_and_passes_relaxed_policy() {
        let open_cube = make_unit_cube(false);
        assert!(open_cube.is_ok(), "{open_cube:?}");
        if let Ok(open_cube) = open_cube {
            let strict = evaluate_mesh_quality(&open_cube, &MeshQualityPolicy::default());
            assert!(!strict.watertight);
            assert!(strict.boundary_edges > 0);
            assert!(!strict.passed_policy);
            assert!(!strict.violations.is_empty());

            let relaxed_policy = MeshQualityPolicy {
                require_watertight: false,
                ..MeshQualityPolicy::default()
            };
            let relaxed = evaluate_mesh_quality(&open_cube, &relaxed_policy);
            assert!(!relaxed.watertight);
            assert!(relaxed.boundary_edges > 0);
            assert!(relaxed.passed_policy);
            assert!(relaxed.violations.is_empty());
        }
    }

    #[test]
    fn degenerate_sliver_fails_policy() {
        let mut mesh = TriMesh::default();
        let built = (|| -> Result<(), MeshError> {
            let a = mesh.push_vertex(Vec3::new(0.0, 0.0, 0.0))?;
            let b = mesh.push_vertex(Vec3::new(1.0, 0.0, 0.0))?;
            let c = mesh.push_vertex(Vec3::new(0.5, 1e-14, 0.0))?;
            let tag = TopoId::derive("test.sliver", "face", "degenerate")?;
            mesh.push_triangle([a, b, c], tag)?;
            Ok(())
        })();
        assert!(built.is_ok());

        let report = evaluate_mesh_quality(&mesh, &MeshQualityPolicy::default());
        assert!(report.degenerate_triangles >= 1);
        assert!(report.max_aspect_ratio.is_finite());
        assert!(report.mean_aspect_ratio.is_finite());
        assert!(!report.passed_policy);
    }

    #[test]
    fn spatial_query_trait_object_works_on_cube_lbvh() {
        let cube = make_unit_cube(true);
        assert!(cube.is_ok(), "{cube:?}");
        if let Ok(cube) = cube {
            let bvh = Lbvh::from_mesh(&cube);
            assert!(bvh.is_ok(), "{bvh:?}");
            if let Ok(bvh) = bvh {
                let query: &dyn SpatialQuery = &bvh;

                let ray_hit = query.raycast(Vec3::new(0.5, -2.0, 0.5), Vec3::UNIT_Y, 10.0);
                assert!(ray_hit.is_some());
                if let Some(hit) = ray_hit {
                    assert!((hit.distance - 2.0).abs() < 1e-9);
                    assert!(hit.point.y.abs() < 1e-9);
                    assert!((hit.point.x - 0.5).abs() < 1e-9);
                    assert!((hit.point.z - 0.5).abs() < 1e-9);
                }

                let dist_hit = query.closest_point(Vec3::new(0.5, -1.5, 0.5));
                assert!(dist_hit.is_some());
                if let Some(hit) = dist_hit {
                    assert!((hit.distance - 1.5).abs() < 1e-9);
                    assert!(hit.closest_point.y.abs() < 1e-9);
                    assert!((hit.closest_point.x - 0.5).abs() < 1e-9);
                    assert!((hit.closest_point.z - 0.5).abs() < 1e-9);
                }
            }
        }
    }
}
