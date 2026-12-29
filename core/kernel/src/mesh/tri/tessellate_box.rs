use std::collections::BTreeMap;

use crate::geom::{Face, FacePatch, Surface, Transform3, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tessellate::{find_station, sort_and_dedup};

pub(crate) fn tessellate_box(
    mesh: &mut TriMesh,
    faces: &[&Face],
    size: Vec3,
    pose: &Transform3,
) -> Result<(), MeshError> {
    let inv = pose.inverse();
    let hx = 0.5 * size.x;
    let hy = 0.5 * size.y;
    let hz = 0.5 * size.z;
    let mut xs = vec![-hx, hx];
    let mut ys = vec![-hy, hy];
    let mut zs = vec![-hz, hz];

    for f in faces {
        if let (
            Surface::Plane { origin, u_axis, v_axis, .. },
            FacePatch::Rect { u_min, u_max, v_min, v_max },
        ) = (f.surface, f.patch)
        {
            for (u, v) in [(u_min, v_min), (u_max, v_min), (u_max, v_max), (u_min, v_max)] {
                let p = inv.apply_point(origin + u_axis.scale(u) + v_axis.scale(v));
                xs.push(p.x);
                ys.push(p.y);
                zs.push(p.z);
            }
        }
    }
    sort_and_dedup(&mut xs);
    sort_and_dedup(&mut ys);
    sort_and_dedup(&mut zs);

    let mut grid: BTreeMap<(usize, usize, usize), u32> = BTreeMap::new();
    let mut get_or_insert =
        |mesh: &mut TriMesh, ix: usize, iy: usize, iz: usize| -> Result<u32, MeshError> {
            if let Some(&vid) = grid.get(&(ix, iy, iz)) {
                return Ok(vid);
            }
            let (Some(&x), Some(&y), Some(&z)) = (xs.get(ix), ys.get(iy), zs.get(iz)) else {
                return Err(MeshError::IndexOverflow);
            };
            let vid = mesh.push_vertex(pose.apply_point(Vec3::new(x, y, z)))?;
            let _old = grid.insert((ix, iy, iz), vid);
            Ok(vid)
        };

    for f in faces {
        if let (
            Surface::Plane { origin, normal, u_axis, v_axis },
            FacePatch::Rect { u_min, u_max, v_min, v_max },
        ) = (f.surface, f.patch)
        {
            let local_n = inv.apply_vector(normal);
            let local_u = inv.apply_vector(u_axis);
            let local_v = inv.apply_vector(v_axis);
            let c0 = inv.apply_point(origin + u_axis.scale(u_min) + v_axis.scale(v_min));
            let c1 = inv.apply_point(origin + u_axis.scale(u_max) + v_axis.scale(v_min));
            let c2 = inv.apply_point(origin + u_axis.scale(u_max) + v_axis.scale(v_max));
            let c3 = inv.apply_point(origin + u_axis.scale(u_min) + v_axis.scale(v_max));

            let min_p = c0.min_components(c1).min_components(c2).min_components(c3);
            let max_p = c0.max_components(c1).max_components(c2).max_components(c3);

            let (Some(ix0), Some(ix1)) = (find_station(&xs, min_p.x), find_station(&xs, max_p.x))
            else {
                continue;
            };
            let (Some(iy0), Some(iy1)) = (find_station(&ys, min_p.y), find_station(&ys, max_p.y))
            else {
                continue;
            };
            let (Some(iz0), Some(iz1)) = (find_station(&zs, min_p.z), find_station(&zs, max_p.z))
            else {
                continue;
            };

            let u_axis_idx = dominant_axis(local_u);
            let v_axis_idx = dominant_axis(local_v);
            let n0 = axis_span(u_axis_idx, (ix0, ix1), (iy0, iy1), (iz0, iz1));
            let n1 = axis_span(v_axis_idx, (ix0, ix1), (iy0, iy1), (iz0, iz1));
            let fixed = (ix0, iy0, iz0);
            for iu in n0.0..n0.1 {
                for iv in n1.0..n1.1 {
                    let q00 = cell_idx(fixed, u_axis_idx, iu, v_axis_idx, iv);
                    let q10 = cell_idx(fixed, u_axis_idx, iu + 1, v_axis_idx, iv);
                    let q11 = cell_idx(fixed, u_axis_idx, iu + 1, v_axis_idx, iv + 1);
                    let q01 = cell_idx(fixed, u_axis_idx, iu, v_axis_idx, iv + 1);
                    let v00 = get_or_insert(mesh, q00.0, q00.1, q00.2)?;
                    let v10 = get_or_insert(mesh, q10.0, q10.1, q10.2)?;
                    let v11 = get_or_insert(mesh, q11.0, q11.1, q11.2)?;
                    let v01 = get_or_insert(mesh, q01.0, q01.1, q01.2)?;

                    let p00 = mesh.vertex(v00)?;
                    let p10 = mesh.vertex(v10)?;
                    let p11 = mesh.vertex(v11)?;
                    let tri_n = inv.apply_vector((p10 - p00).cross(p11 - p00));
                    if tri_n.dot(local_n) >= 0.0 {
                        mesh.push_triangle([v00, v10, v11], f.topo.id)?;
                        mesh.push_triangle([v00, v11, v01], f.topo.id)?;
                    } else {
                        mesh.push_triangle([v00, v11, v10], f.topo.id)?;
                        mesh.push_triangle([v00, v01, v11], f.topo.id)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn axis_span(
    axis: usize,
    xr: (usize, usize),
    yr: (usize, usize),
    zr: (usize, usize),
) -> (usize, usize) {
    if axis == 0 {
        xr
    } else if axis == 1 {
        yr
    } else {
        zr
    }
}

fn dominant_axis(v: Vec3) -> usize {
    let ax = v.x.abs();
    let ay = v.y.abs();
    let az = v.z.abs();
    if ax >= ay && ax >= az {
        0
    } else if ay >= az {
        1
    } else {
        2
    }
}

fn cell_idx(
    fixed: (usize, usize, usize),
    u_axis: usize,
    u_val: usize,
    v_axis: usize,
    v_val: usize,
) -> (usize, usize, usize) {
    let mut coords = [fixed.0, fixed.1, fixed.2];
    if let Some(slot) = coords.get_mut(u_axis) {
        *slot = u_val;
    }
    if let Some(slot) = coords.get_mut(v_axis) {
        *slot = v_val;
    }
    (coords[0], coords[1], coords[2])
}
