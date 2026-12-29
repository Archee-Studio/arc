use std::f64::consts::PI;

use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use crate::geom::profile::{usize_to_f64, usize_to_u32};
use crate::geom::prim::solid_mesh::SolidTriSurface;
use crate::geom::topo::TopoId;

const EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeBlendKind {
    PlanePlane {
        dihedral_rad: f64,
        length_m: f64,
    },
    PlaneCylinder {
        cyl_radius_m: f64,
        is_outer: bool,
    },
    CylinderCylinder {
        r_main_m: f64,
        r_branch_m: f64,
        angle_rad: f64,
    },
}

fn half_tan(angle_rad: f64) -> f64 {
    #[cfg(not(kani))]
    {
        (0.5 * angle_rad).tan()
    }
    #[cfg(kani)]
    {
        let v: f64 = kani::any();
        if angle_rad <= 0.5 * PI {
            kani::assume(v > 1.0e-6 && v <= 1.0);
        } else {
            kani::assume(v > 1.0e-6 && v <= 1.0e6);
        }
        v
    }
}

fn positive_sin(angle_rad: f64) -> f64 {
    #[cfg(not(kani))]
    {
        angle_rad.sin()
    }
    #[cfg(kani)]
    {
        let _ = angle_rad;
        let v: f64 = kani::any();
        kani::assume(v > 1.0e-6 && v <= 1.0);
        v
    }
}

pub fn max_fitting_fillet_radius(
    kind: EdgeBlendKind,
    adjacent_wall_m: f64,
) -> Result<f64, GeomError> {
    if !adjacent_wall_m.is_finite() || adjacent_wall_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension {
            name: "adjacent_wall_m",
            value: adjacent_wall_m,
        });
    }
    match kind {
        EdgeBlendKind::PlanePlane { dihedral_rad, length_m } => {
            if !length_m.is_finite() || length_m <= 0.0 {
                return Err(GeomError::NonPositiveDimension { name: "length_m", value: length_m });
            }
            if !dihedral_rad.is_finite() || dihedral_rad <= EPS || dihedral_rad >= PI - EPS {
                return Err(GeomError::InvalidAngle { name: "dihedral_rad", value: dihedral_rad });
            }
            Ok(adjacent_wall_m * half_tan(dihedral_rad))
        }
        EdgeBlendKind::PlaneCylinder { cyl_radius_m, is_outer } => {
            if !cyl_radius_m.is_finite() || cyl_radius_m <= 0.0 {
                return Err(GeomError::NonPositiveDimension {
                    name: "cyl_radius_m",
                    value: cyl_radius_m,
                });
            }
            if is_outer {
                Ok(adjacent_wall_m)
            } else {
                Ok(adjacent_wall_m.min(cyl_radius_m))
            }
        }
        EdgeBlendKind::CylinderCylinder { r_main_m, r_branch_m, angle_rad } => {
            if !r_main_m.is_finite() || r_main_m <= 0.0 {
                return Err(GeomError::NonPositiveDimension { name: "r_main_m", value: r_main_m });
            }
            if !r_branch_m.is_finite() || r_branch_m <= 0.0 {
                return Err(GeomError::NonPositiveDimension {
                    name: "r_branch_m",
                    value: r_branch_m,
                });
            }
            if r_branch_m > r_main_m + EPS {
                return Err(GeomError::InvalidGeometry {
                    detail: "branch radius must not exceed main radius",
                });
            }
            if !angle_rad.is_finite() || angle_rad <= EPS || angle_rad >= PI - EPS {
                return Err(GeomError::InvalidAngle { name: "angle_rad", value: angle_rad });
            }
            let r_angle = adjacent_wall_m * half_tan(angle_rad);
            let r_saddle = 0.5 * r_main_m.min(r_branch_m) * positive_sin(angle_rad);
            Ok(r_angle.min(r_saddle))
        }
    }
}

pub fn blend_curved_edge(
    op_id: &str,
    kind: EdgeBlendKind,
    radius_m: f64,
    adjacent_wall_m: f64,
    u_segs: usize,
    v_segs: usize,
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "fillet3d.check", "0")?;
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "radius_m", value: radius_m });
    }
    if u_segs < 2 {
        return Err(GeomError::InvalidSegmentCount { name: "u_segs", value: u_segs });
    }
    if v_segs < 2 {
        return Err(GeomError::InvalidSegmentCount { name: "v_segs", value: v_segs });
    }

    let max_fitting_m = max_fitting_fillet_radius(kind, adjacent_wall_m)?;
    if radius_m > max_fitting_m {
        return Err(GeomError::FilletRadiusTooLarge { requested_m: radius_m, max_fitting_m });
    }

    match kind {
        EdgeBlendKind::PlanePlane { dihedral_rad, length_m } => {
            build_plane_plane(op_id, dihedral_rad, length_m, radius_m, u_segs, v_segs)
        }
        EdgeBlendKind::PlaneCylinder { cyl_radius_m, is_outer } => {
            build_plane_cylinder(op_id, cyl_radius_m, is_outer, radius_m, u_segs, v_segs)
        }
        EdgeBlendKind::CylinderCylinder { r_main_m, r_branch_m, angle_rad } => {
            build_cylinder_cylinder(op_id, r_main_m, r_branch_m, angle_rad, radius_m, u_segs, v_segs)
        }
    }
}

fn build_plane_plane(
    op_id: &str,
    dihedral_rad: f64,
    length_m: f64,
    radius_m: f64,
    u_segs: usize,
    v_segs: usize,
) -> Result<SolidTriSurface, GeomError> {
    let setback = radius_m / (0.5 * dihedral_rad).tan();
    let p1 = Vec3::new(setback, 0.0, 0.0);
    let center_xy = Vec3::new(setback, radius_m, 0.0);
    let (sd, cd) = dihedral_rad.sin_cos();
    let p2 = Vec3::new(setback * cd, setback * sd, 0.0);
    let n1 = (p1 - center_xy).try_normalize()?;
    let n2 = (p2 - center_xy).try_normalize()?;

    let u_cols = u_segs + 1;
    let v_cols = v_segs + 1;
    let u_f = usize_to_f64(u_segs)?;
    let v_f = usize_to_f64(v_segs)?;
    let mut positions = Vec::with_capacity(u_cols * v_cols);
    let mut normals = Vec::with_capacity(u_cols * v_cols);

    for i in 0..u_cols {
        let z = length_m * (usize_to_f64(i)? / u_f);
        let c = Vec3::new(center_xy.x, center_xy.y, z);
        for j in 0..v_cols {
            let t = usize_to_f64(j)? / v_f;
            let dir = slerp_unit(n1, n2, t)?;
            positions.push(c + dir.scale(radius_m));
            normals.push(-dir);
        }
    }

    let topo = TopoId::derive(op_id, "fillet3d.plane_plane", "blend")?;
    let (triangles, face_topos) = stitch_grid(&positions, &normals, u_segs, v_segs, false, topo)?;
    SolidTriSurface::build_with_normals(positions, normals, triangles, face_topos)
}

fn build_plane_cylinder(
    op_id: &str,
    cyl_radius_m: f64,
    is_outer: bool,
    radius_m: f64,
    u_segs: usize,
    v_segs: usize,
) -> Result<SolidTriSurface, GeomError> {
    let v_cols = v_segs + 1;
    let u_f = usize_to_f64(u_segs)?;
    let v_f = usize_to_f64(v_segs)?;
    let rc = if is_outer { cyl_radius_m + radius_m } else { cyl_radius_m - radius_m };
    let phi_start = if is_outer { PI } else { 0.0 };
    let phi_end = if is_outer { 1.5 * PI } else { -0.5 * PI };

    let mut positions = Vec::with_capacity(u_segs * v_cols);
    let mut normals = Vec::with_capacity(u_segs * v_cols);

    for i in 0..u_segs {
        let theta = 2.0 * PI * (usize_to_f64(i)? / u_f);
        let (st, ct) = theta.sin_cos();
        let e_r = Vec3::new(ct, st, 0.0);
        let center = e_r.scale(rc) + Vec3::new(0.0, 0.0, radius_m);
        for j in 0..v_cols {
            let t = usize_to_f64(j)? / v_f;
            let phi = phi_start + (phi_end - phi_start) * t;
            let (sp, cp) = phi.sin_cos();
            let dir = e_r.scale(cp) + Vec3::new(0.0, 0.0, sp);
            positions.push(center + dir.scale(radius_m));
            normals.push(-dir);
        }
    }

    let topo = TopoId::derive(op_id, "fillet3d.plane_cylinder", "blend")?;
    let (triangles, face_topos) = stitch_grid(&positions, &normals, u_segs, v_segs, true, topo)?;
    SolidTriSurface::build_with_normals(positions, normals, triangles, face_topos)
}

fn build_cylinder_cylinder(
    op_id: &str,
    r_main_m: f64,
    r_branch_m: f64,
    angle_rad: f64,
    radius_m: f64,
    u_segs: usize,
    v_segs: usize,
) -> Result<SolidTriSurface, GeomError> {
    let (sa, ca) = angle_rad.sin_cos();
    let b_axis = Vec3::new(ca, 0.0, sa);
    let e_u = Vec3::UNIT_Y;
    let e_v = Vec3::new(-sa, 0.0, ca);

    let r_m_off = r_main_m + radius_m;
    let r_b_off = r_branch_m + radius_m;
    let v_cols = v_segs + 1;
    let u_f = usize_to_f64(u_segs)?;
    let v_f = usize_to_f64(v_segs)?;

    let mut positions = Vec::with_capacity(u_segs * v_cols);
    let mut normals = Vec::with_capacity(u_segs * v_cols);

    for i in 0..u_segs {
        let theta = 2.0 * PI * (usize_to_f64(i)? / u_f);
        let (st, ct) = theta.sin_cos();
        let w = e_u.scale(ct) + e_v.scale(st);
        let p0 = w.scale(r_b_off);

        let a_q = b_axis.y * b_axis.y + b_axis.z * b_axis.z;
        let b_q = 2.0 * (p0.y * b_axis.y + p0.z * b_axis.z);
        let c_q = p0.y * p0.y + p0.z * p0.z - r_m_off * r_m_off;
        let disc = (b_q * b_q - 4.0 * a_q * c_q).max(0.0);
        let s = (-b_q + disc.sqrt()) / (2.0 * a_q);
        let center = p0 + b_axis.scale(s);

        let m_ax = Vec3::new(center.x, 0.0, 0.0);
        let n_main = (m_ax - center).try_normalize()?;
        let n_branch = -w;

        for j in 0..v_cols {
            let t = usize_to_f64(j)? / v_f;
            let dir = slerp_unit(n_main, n_branch, t)?;
            positions.push(center + dir.scale(radius_m));
            normals.push(-dir);
        }
    }

    let topo = TopoId::derive(op_id, "fillet3d.cyl_cyl", "saddle")?;
    let (triangles, face_topos) = stitch_grid(&positions, &normals, u_segs, v_segs, true, topo)?;
    SolidTriSurface::build_with_normals(positions, normals, triangles, face_topos)
}

fn stitch_grid(
    positions: &[Vec3],
    normals: &[Vec3],
    u_segs: usize,
    v_segs: usize,
    wrap_u: bool,
    topo: TopoId,
) -> Result<(Vec<[u32; 3]>, Vec<TopoId>), GeomError> {
    let u_cols = if wrap_u { u_segs } else { u_segs + 1 };
    let v_cols = v_segs + 1;
    let mut triangles = Vec::with_capacity(u_segs * v_segs * 2);
    let mut face_topos = Vec::with_capacity(u_segs * v_segs * 2);

    for i in 0..u_segs {
        let i1 = if wrap_u { (i + 1) % u_cols } else { i + 1 };
        for j in 0..v_segs {
            let a = i * v_cols + j;
            let b = i1 * v_cols + j;
            let c = i1 * v_cols + (j + 1);
            let d = i * v_cols + (j + 1);
            push_oriented_tri(positions, normals, a, b, c, &mut triangles)?;
            face_topos.push(topo);
            push_oriented_tri(positions, normals, a, c, d, &mut triangles)?;
            face_topos.push(topo);
        }
    }
    Ok((triangles, face_topos))
}

fn push_oriented_tri(
    positions: &[Vec3],
    normals: &[Vec3],
    ia: usize,
    ib: usize,
    ic: usize,
    triangles: &mut Vec<[u32; 3]>,
) -> Result<(), GeomError> {
    let pa = positions.get(ia).copied().ok_or(GeomError::IndexOverflow)?;
    let pb = positions.get(ib).copied().ok_or(GeomError::IndexOverflow)?;
    let pc = positions.get(ic).copied().ok_or(GeomError::IndexOverflow)?;
    let na = normals.get(ia).copied().ok_or(GeomError::IndexOverflow)?;
    let nb = normals.get(ib).copied().ok_or(GeomError::IndexOverflow)?;
    let nc = normals.get(ic).copied().ok_or(GeomError::IndexOverflow)?;
    let avg_n = na + nb + nc;
    let face_n = (pb - pa).cross(pc - pa);
    let ua = usize_to_u32(ia)?;
    let ub = usize_to_u32(ib)?;
    let uc = usize_to_u32(ic)?;
    if face_n.dot(avg_n) >= 0.0 {
        triangles.push([ua, ub, uc]);
    } else {
        triangles.push([ua, uc, ub]);
    }
    Ok(())
}

fn slerp_unit(a: Vec3, b: Vec3, t: f64) -> Result<Vec3, GeomError> {
    let dot = a.dot(b).clamp(-1.0, 1.0);
    let omega = dot.acos();
    if omega <= 1e-6 {
        return (a.scale(1.0 - t) + b.scale(t)).try_normalize();
    }
    let sin_o = omega.sin();
    let wa = ((1.0 - t) * omega).sin() / sin_o;
    let wb = (t * omega).sin() / sin_o;
    (a.scale(wa) + b.scale(wb)).try_normalize()
}
