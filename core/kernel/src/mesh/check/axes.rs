use crate::geom::{Aabb3, Vec3};
use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{triangle_area, triangle_unit_normal};

pub(super) const SAME_AXIS_COS: f64 = 0.99999;
const PLANAR_RATIO: f64 = 0.15;
const PAIR_MARGIN_M: f64 = 2e-3;
const MAX_PAIR_AXES: usize = 24;
const JACOBI_SWEEPS: usize = 16;

fn mat_get(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn mat_set(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(slot) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *slot = val;
    }
}

fn jacobi_eigen_3x3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [Vec3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let pairs = [(0usize, 1usize), (0, 2), (1, 2)];
    for _ in 0..JACOBI_SWEEPS {
        let mut converged = true;
        for (p, q) in pairs {
            let apq = mat_get(&a, p, q);
            if apq.abs() <= 1e-18 {
                continue;
            }
            converged = false;
            let app = mat_get(&a, p, p);
            let aqq = mat_get(&a, q, q);
            let tau = (aqq - app) / (2.0 * apq);
            let t = if tau >= 0.0 {
                1.0 / (tau + (1.0 + tau * tau).sqrt())
            } else {
                -1.0 / (-tau + (1.0 + tau * tau).sqrt())
            };
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;
            mat_set(&mut a, p, p, app - t * apq);
            mat_set(&mut a, q, q, aqq + t * apq);
            mat_set(&mut a, p, q, 0.0);
            mat_set(&mut a, q, p, 0.0);
            let r = 3 - p - q;
            let arp = mat_get(&a, r, p);
            let arq = mat_get(&a, r, q);
            let nrp = c * arp - s * arq;
            let nrq = s * arp + c * arq;
            mat_set(&mut a, r, p, nrp);
            mat_set(&mut a, p, r, nrp);
            mat_set(&mut a, r, q, nrq);
            mat_set(&mut a, q, r, nrq);
            for row in 0..3 {
                let vrp = mat_get(&v, row, p);
                let vrq = mat_get(&v, row, q);
                mat_set(&mut v, row, p, c * vrp - s * vrq);
                mat_set(&mut v, row, q, s * vrp + c * vrq);
            }
        }
        if converged {
            break;
        }
    }
    let mut modes = [
        (a[0][0], Vec3::new(v[0][0], v[1][0], v[2][0])),
        (a[1][1], Vec3::new(v[0][1], v[1][1], v[2][1])),
        (a[2][2], Vec3::new(v[0][2], v[1][2], v[2][2])),
    ];
    modes.sort_by(|x, y| x.0.total_cmp(&y.0));
    let vals = [modes[0].0, modes[1].0, modes[2].0];
    let vecs = [
        modes[0].1.try_normalize().unwrap_or(Vec3::UNIT_X),
        modes[1].1.try_normalize().unwrap_or(Vec3::UNIT_Y),
        modes[2].1.try_normalize().unwrap_or(Vec3::UNIT_Z),
    ];
    (vals, vecs)
}

pub(super) fn principal_cylinder_axis(mesh: &TriMesh) -> Result<Option<Vec3>, MeshError> {
    let mut cov = [[0.0_f64; 3]; 3];
    for idx in 0..mesh.triangle_count() {
        let (tri, _) = mesh.triangle(idx)?;
        let Some(n) = triangle_unit_normal(tri) else {
            continue;
        };
        let area = triangle_area(tri);
        if area <= 0.0 || !area.is_finite() {
            continue;
        }
        let comps = [n.x, n.y, n.z];
        for (i, &ci) in comps.iter().enumerate() {
            for (j, &cj) in comps.iter().enumerate() {
                let next = mat_get(&cov, i, j) + area * ci * cj;
                mat_set(&mut cov, i, j, next);
            }
        }
    }
    let (vals, vecs) = jacobi_eigen_3x3(cov);
    if vals[2] <= 1e-18 || vals[1] / vals[2] < PLANAR_RATIO {
        return Ok(None);
    }
    Ok(Some(vecs[0]))
}

pub(super) fn is_fresh_dir(known: &[Vec3], extra: &[Vec3], candidate: Vec3) -> bool {
    known.iter().chain(extra.iter()).all(|d| d.dot(candidate) <= SAME_AXIS_COS)
}

pub(super) fn body_axes(mesh: &TriMesh, known: &[Vec3]) -> Result<Vec<Vec3>, MeshError> {
    let Some(axis) = principal_cylinder_axis(mesh)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(2);
    for dir in [axis, -axis] {
        if is_fresh_dir(known, &out, dir) {
            out.push(dir);
        }
    }
    Ok(out)
}

fn aabbs_near(a: Aabb3, b: Aabb3, margin: f64) -> bool {
    a.min.x <= b.max.x + margin
        && a.max.x >= b.min.x - margin
        && a.min.y <= b.max.y + margin
        && a.max.y >= b.min.y - margin
        && a.min.z <= b.max.z + margin
        && a.max.z >= b.min.z - margin
}

pub(super) fn pair_separation_axes(aabbs: &[Aabb3], known: &[Vec3]) -> Vec<Vec3> {
    let mut out = Vec::new();
    for i in 0..aabbs.len() {
        let Some(&a) = aabbs.get(i) else {
            continue;
        };
        let ca = a.center();
        for &b in aabbs.get(i + 1..).unwrap_or(&[]) {
            if out.len() >= MAX_PAIR_AXES {
                return out;
            }
            if !aabbs_near(a, b, PAIR_MARGIN_M) {
                continue;
            }
            let Ok(dir) = (b.center() - ca).try_normalize() else {
                continue;
            };
            for candidate in [dir, -dir] {
                if out.len() < MAX_PAIR_AXES && is_fresh_dir(known, &out, candidate) {
                    out.push(candidate);
                }
            }
        }
    }
    out
}
