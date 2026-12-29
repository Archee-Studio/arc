use std::collections::VecDeque;

use arc_kernel::geom::Vec3;
use arc_kernel::mesh::TriMesh;

use crate::calculix::solver::solve_tet4_static_elements;
use crate::calculix::{FixedConstraint, NodalLoad, StaticFeaCase};
use crate::error::SimError;

use super::tet_mesher::{
    VoxelGridMap, build_conforming_tet_mesh_with_grid, cross3, dot3, engineering_elastic_material,
    f64_to_usize_clamped, invalid, sub3, usize_to_f64,
};

#[derive(Debug, Clone, PartialEq)]
pub struct SolidFeaField {
    pub peak_von_mises_mpa: f64,
    pub yield_strength_mpa: f64,
    pub safety_factor: f64,
    pub stress_ratio: f64,
    pub max_displacement_mm: f64,
    pub tet_count: usize,
    pub node_count: usize,
    pub inverted_tets: usize,
    pub max_tet_aspect_ratio: f64,
    pub vertex_stress: Vec<f32>,
    pub element_von_mises_mpa: Vec<f64>,
}

fn f64_to_unit_f32(v: f64) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return 0.0;
    }
    if v >= 1.0 {
        return 1.0;
    }
    let bits = v.to_bits();
    let exp = (bits >> 52) & 0x7ff;
    if exp < 897 {
        return 0.0;
    }
    let (Ok(e), Ok(m)) = (u32::try_from(exp - 896), u32::try_from((bits >> 29) & 0x007f_ffff))
    else {
        return 0.0;
    };
    f32::from_bits((e << 23) | m)
}

fn coord_axis([x, y, z]: [f64; 3], axis: usize) -> f64 {
    match axis {
        0 => x,
        1 => y,
        _ => z,
    }
}

fn cell_axis((cx, cy, cz): (usize, usize, usize), axis: usize) -> usize {
    match axis {
        0 => cx,
        1 => cy,
        _ => cz,
    }
}

fn has_three_non_collinear(nodes: &[[f64; 3]], indices: &[usize]) -> bool {
    let Some(&i0) = indices.first() else {
        return false;
    };
    let Some(&p0) = nodes.get(i0) else {
        return false;
    };
    for (pos, &ia) in indices.iter().enumerate().skip(1) {
        let Some(&pa) = nodes.get(ia) else {
            continue;
        };
        let ea = sub3(pa, p0);
        for &ib in indices.iter().skip(pos + 1) {
            let Some(&pb) = nodes.get(ib) else {
                continue;
            };
            let cr = cross3(ea, sub3(pb, p0));
            if dot3(cr, cr) > 1e-24 {
                return true;
            }
        }
    }
    false
}

fn collect_component(
    grid: &VoxelGridMap,
    start: (usize, usize, usize),
    visited: &mut [bool],
) -> Vec<(usize, usize, usize)> {
    let [nx, ny, nz] = grid.dims;
    let mut queue = VecDeque::new();
    let mut comp = Vec::new();
    if let Some(v) = visited.get_mut(grid.cell_idx(start.0, start.1, start.2)) {
        *v = true;
    }
    queue.push_back(start);
    while let Some((cx, cy, cz)) = queue.pop_front() {
        comp.push((cx, cy, cz));
        let neighbors = [
            (cx.checked_sub(1), Some(cy), Some(cz)),
            ((cx + 1 < nx).then_some(cx + 1), Some(cy), Some(cz)),
            (Some(cx), cy.checked_sub(1), Some(cz)),
            (Some(cx), (cy + 1 < ny).then_some(cy + 1), Some(cz)),
            (Some(cx), Some(cy), cz.checked_sub(1)),
            (Some(cx), Some(cy), (cz + 1 < nz).then_some(cz + 1)),
        ];
        for (ox, oy, oz) in neighbors {
            if let (Some(ax), Some(ay), Some(az)) = (ox, oy, oz) {
                let ni = grid.cell_idx(ax, ay, az);
                if grid.occupied.get(ni).copied().unwrap_or(false)
                    && !visited.get(ni).copied().unwrap_or(true)
                {
                    if let Some(v) = visited.get_mut(ni) {
                        *v = true;
                    }
                    queue.push_back((ax, ay, az));
                }
            }
        }
    }
    comp
}

fn ensure_components_constrained(
    grid: &VoxelGridMap,
    nodes: &[[f64; 3]],
    p_axis: usize,
    fixed_flags: &mut [bool],
) {
    let [nx, ny, nz] = grid.dims;
    let mut visited = vec![false; nx * ny * nz];
    let face_offsets: [(usize, usize, usize); 4] = match p_axis {
        0 => [(0, 0, 0), (0, 1, 0), (0, 0, 1), (0, 1, 1)],
        1 => [(0, 0, 0), (1, 0, 0), (0, 0, 1), (1, 0, 1)],
        _ => [(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0)],
    };
    for iz in 0..nz {
        for iy in 0..ny {
            for ix in 0..nx {
                let start = grid.cell_idx(ix, iy, iz);
                if !grid.occupied.get(start).copied().unwrap_or(false)
                    || visited.get(start).copied().unwrap_or(true)
                {
                    continue;
                }
                let comp = collect_component(grid, (ix, iy, iz), &mut visited);
                let mut comp_fixed = Vec::new();
                for &(cx, cy, cz) in &comp {
                    for oz in 0..=1_usize {
                        for oy in 0..=1_usize {
                            for ox in 0..=1_usize {
                                if let Some(Some(nid)) =
                                    grid.corner_to_node.get(grid.corner_idx(cx + ox, cy + oy, cz + oz))
                                    && fixed_flags.get(*nid).copied().unwrap_or(false)
                                {
                                    comp_fixed.push(*nid);
                                }
                            }
                        }
                    }
                }
                if has_three_non_collinear(nodes, &comp_fixed) {
                    continue;
                }
                let min_p = comp.iter().map(|&c| cell_axis(c, p_axis)).min().unwrap_or(0);
                for &(cx, cy, cz) in &comp {
                    if cell_axis((cx, cy, cz), p_axis) != min_p {
                        continue;
                    }
                    for (ox, oy, oz) in face_offsets {
                        if let Some(Some(nid)) =
                            grid.corner_to_node.get(grid.corner_idx(cx + ox, cy + oy, cz + oz))
                            && let Some(slot) = fixed_flags.get_mut(*nid)
                        {
                            *slot = true;
                        }
                    }
                }
            }
        }
    }
}

fn sample_surface_stress(
    grid: &VoxelGridMap,
    nodes: &[[f64; 3]],
    node_vm_mpa: &[f64],
    p: Vec3,
) -> f64 {
    let [nx, ny, nz] = grid.dims;
    let [dx, dy, dz] = grid.step;
    let fx = ((p.x - grid.bmin.x) / dx).clamp(0.0, usize_to_f64(nx));
    let fy = ((p.y - grid.bmin.y) / dy).clamp(0.0, usize_to_f64(ny));
    let fz = ((p.z - grid.bmin.z) / dz).clamp(0.0, usize_to_f64(nz));
    let (ix, iy, iz) = (
        f64_to_usize_clamped(fx, nx - 1),
        f64_to_usize_clamped(fy, ny - 1),
        f64_to_usize_clamped(fz, nz - 1),
    );
    let (tx, ty, tz) = (
        (fx - usize_to_f64(ix)).clamp(0.0, 1.0),
        (fy - usize_to_f64(iy)).clamp(0.0, 1.0),
        (fz - usize_to_f64(iz)).clamp(0.0, 1.0),
    );
    let (mut w_sum, mut val_sum) = (0.0_f64, 0.0_f64);
    for oz in 0..=1_usize {
        let wz = if oz == 0 { 1.0 - tz } else { tz };
        for oy in 0..=1_usize {
            let wy = if oy == 0 { 1.0 - ty } else { ty };
            for ox in 0..=1_usize {
                let wx = if ox == 0 { 1.0 - tx } else { tx };
                let cidx = grid.corner_idx(ix + ox, iy + oy, iz + oz);
                if let Some(Some(nid)) = grid.corner_to_node.get(cidx)
                    && let Some(&vm) = node_vm_mpa.get(*nid)
                {
                    let w = wx * wy * wz;
                    w_sum += w;
                    val_sum += w * vm;
                }
            }
        }
    }
    if w_sum > 1e-12 {
        return val_sum / w_sum;
    }

    let (gx0, gy0, gz0) = (
        f64_to_usize_clamped(fx.round(), nx),
        f64_to_usize_clamped(fy.round(), ny),
        f64_to_usize_clamped(fz.round(), nz),
    );
    let (mut best_d2, mut best_vm, mut found) = (f64::INFINITY, 0.0_f64, false);
    for gz in gz0.saturating_sub(1)..=(gz0 + 1).min(nz) {
        for gy in gy0.saturating_sub(1)..=(gy0 + 1).min(ny) {
            for gx in gx0.saturating_sub(1)..=(gx0 + 1).min(nx) {
                let cidx = grid.corner_idx(gx, gy, gz);
                if let Some(Some(nid)) = grid.corner_to_node.get(cidx)
                    && let (Some(&np), Some(&vm)) = (nodes.get(*nid), node_vm_mpa.get(*nid))
                {
                    let d = sub3(np, [p.x, p.y, p.z]);
                    let d2 = dot3(d, d);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_vm = vm;
                        found = true;
                    }
                }
            }
        }
    }
    if found {
        return best_vm;
    }
    for (np, &vm) in nodes.iter().zip(node_vm_mpa.iter()) {
        let d = sub3(*np, [p.x, p.y, p.z]);
        let d2 = dot3(d, d);
        if d2 < best_d2 {
            best_d2 = d2;
            best_vm = vm;
        }
    }
    best_vm
}

pub fn solve_solid_conforming_fea(
    name: &str,
    surface: &TriMesh,
    material_name: &str,
    load_n: f64,
    max_axis_cells: usize,
) -> Result<SolidFeaField, SimError> {
    if !load_n.is_finite() {
        return Err(SimError::NonFinite { field: "load_n", value: load_n });
    }
    let clean: String = name.trim().chars().filter(|c| !matches!(c, '\n' | '\r' | '\0')).collect();
    let case_name = if clean.is_empty() { "solid_fea".to_owned() } else { clean };

    let material = engineering_elastic_material(material_name);
    let yield_strength_mpa = material.yield_strength_pa * 1e-6;
    let (meshed, grid) = build_conforming_tet_mesh_with_grid(surface, max_axis_cells)?;
    let nodes = &meshed.mesh.nodes;
    let node_count = nodes.len();

    let first_node = nodes
        .first()
        .copied()
        .ok_or_else(|| invalid("mesh.nodes", "empty node list".to_owned()))?;
    let [mut min_x, mut min_y, mut min_z] = first_node;
    let [mut max_x, mut max_y, mut max_z] = first_node;
    for &[px, py, pz] in nodes.iter().skip(1) {
        (min_x, min_y, min_z) = (min_x.min(px), min_y.min(py), min_z.min(pz));
        (max_x, max_y, max_z) = (max_x.max(px), max_y.max(py), max_z.max(pz));
    }
    let (nmin, nmax) = ([min_x, min_y, min_z], [max_x, max_y, max_z]);
    let (sx, sy, sz) = (max_x - min_x, max_y - min_y, max_z - min_z);
    let (p_axis, t_axis) = if sx >= sy && sx >= sz {
        (0, if sy >= sz { 1 } else { 2 })
    } else if sy >= sz {
        (1, if sx >= sz { 0 } else { 2 })
    } else {
        (2, if sx >= sy { 0 } else { 1 })
    };

    let fix_tol = coord_axis(grid.step, p_axis) * 0.25;
    let (min_p, max_p) = (coord_axis(nmin, p_axis), coord_axis(nmax, p_axis));
    let mut fixed_flags = vec![false; node_count];
    let mut fixed_indices = Vec::new();
    for (ni, &p) in nodes.iter().enumerate() {
        if coord_axis(p, p_axis) <= min_p + fix_tol {
            if let Some(slot) = fixed_flags.get_mut(ni) {
                *slot = true;
            }
            fixed_indices.push(ni);
        }
    }
    if !has_three_non_collinear(nodes, &fixed_indices)
        && let Some(&first_tet) = meshed.mesh.tets.first()
    {
        let mut verts = first_tet;
        verts.sort_by(|&a, &b| {
            let ca = nodes.get(a).map_or(0.0, |&p| coord_axis(p, p_axis));
            let cb = nodes.get(b).map_or(0.0, |&p| coord_axis(p, p_axis));
            ca.total_cmp(&cb)
        });
        for &ni in verts.iter().take(3) {
            if let Some(slot) = fixed_flags.get_mut(ni) {
                *slot = true;
            }
        }
    }
    ensure_components_constrained(&grid, nodes, p_axis, &mut fixed_flags);

    let fixed: Vec<FixedConstraint> = fixed_flags
        .iter()
        .enumerate()
        .filter(|&(_, &on)| on)
        .map(|(node_index, _)| FixedConstraint {
            node_index,
            fix_x: true,
            fix_y: true,
            fix_z: true,
        })
        .collect();

    let mut loaded_nodes: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(ni, p)| {
            !fixed_flags.get(*ni).copied().unwrap_or(true)
                && coord_axis(**p, p_axis) >= max_p - fix_tol
        })
        .map(|(ni, _)| ni)
        .collect();
    if loaded_nodes.is_empty() {
        loaded_nodes = fixed_flags
            .iter()
            .enumerate()
            .filter(|&(_, &on)| !on)
            .map(|(ni, _)| ni)
            .collect();
    }

    let mut loads = Vec::with_capacity(loaded_nodes.len());
    if !loaded_nodes.is_empty() && load_n != 0.0 {
        let f_each = load_n / usize_to_f64(loaded_nodes.len());
        let mut force_vec = [0.0_f64; 3];
        if let Some(slot) = force_vec.get_mut(t_axis) {
            *slot = -0.96 * f_each;
        }
        if let Some(slot) = force_vec.get_mut(p_axis) {
            *slot = 0.28 * f_each;
        }
        for node_index in loaded_nodes {
            loads.push(NodalLoad { node_index, force_n: force_vec });
        }
    }

    let case = StaticFeaCase {
        name: case_name,
        mesh: meshed.mesh.clone(),
        material,
        fixed,
        loads,
    };
    let (report, element_von_mises_mpa) = solve_tet4_static_elements(&case)?;

    let (mut node_vm_sum, mut node_vol_sum) = (vec![0.0_f64; node_count], vec![0.0_f64; node_count]);
    for (&tet, &vm_mpa) in meshed.mesh.tets.iter().zip(element_von_mises_mpa.iter()) {
        let vol = meshed.mesh.signed_tet_volume(tet)?.abs().max(1e-30);
        for ni in tet {
            if let (Some(vs), Some(ws)) = (node_vm_sum.get_mut(ni), node_vol_sum.get_mut(ni)) {
                *vs += vm_mpa * vol;
                *ws += vol;
            }
        }
    }
    let node_vm_mpa: Vec<f64> = node_vm_sum
        .iter()
        .zip(node_vol_sum.iter())
        .map(|(&s, &w)| if w > 0.0 { s / w } else { 0.0 })
        .collect();

    let peak_von_mises_mpa = report.peak_von_mises_mpa;
    let denom = peak_von_mises_mpa.max(1e-6);
    let mut vertex_stress = Vec::with_capacity(surface.vertex_count());
    for vi in 0..surface.vertex_count() {
        if let (Some(&x), Some(&y), Some(&z)) =
            (surface.xs.get(vi), surface.ys.get(vi), surface.zs.get(vi))
            && Vec3::new(x, y, z).is_finite()
            && peak_von_mises_mpa > 0.0
        {
            let nodal_mpa = sample_surface_stress(&grid, nodes, &node_vm_mpa, Vec3::new(x, y, z));
            vertex_stress.push(f64_to_unit_f32((nodal_mpa / denom).clamp(0.05, 1.0)));
        } else {
            vertex_stress.push(0.0_f32);
        }
    }

    let stress_ratio =
        if yield_strength_mpa > 1e-12 { peak_von_mises_mpa / yield_strength_mpa } else { 0.0 };
    let safety_factor =
        if peak_von_mises_mpa > 1e-9 { yield_strength_mpa / peak_von_mises_mpa } else { 999.0 };

    Ok(SolidFeaField {
        peak_von_mises_mpa,
        yield_strength_mpa,
        safety_factor,
        stress_ratio,
        max_displacement_mm: report.max_deflection_m * 1000.0,
        tet_count: meshed.tet_count,
        node_count: meshed.node_count,
        inverted_tets: meshed.inverted_tets,
        max_tet_aspect_ratio: meshed.max_tet_aspect_ratio,
        vertex_stress,
        element_von_mises_mpa,
    })
}

#[cfg(test)]
mod tests {
    use arc_kernel::geom::{TopoId, Vec3};
    use arc_kernel::mesh::TriMesh;

    use super::solve_solid_conforming_fea;

    fn make_box_mesh(lx: f64, ly: f64, lz: f64) -> TriMesh {
        let mut mesh = TriMesh::default();
        let tag = TopoId::from_bytes([0_u8; 32]);
        for (x, y, z) in [
            (0.0, 0.0, 0.0), (lx, 0.0, 0.0), (lx, ly, 0.0), (0.0, ly, 0.0),
            (0.0, 0.0, lz), (lx, 0.0, lz), (lx, ly, lz), (0.0, ly, lz),
        ] {
            let _ok = mesh.push_vertex(Vec3::new(x, y, z));
        }
        for tri in [
            [0, 3, 2], [0, 2, 1], [4, 5, 6], [4, 6, 7],
            [0, 1, 5], [0, 5, 4], [3, 7, 6], [3, 6, 2],
            [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5],
        ] {
            let _ok = mesh.push_triangle(tri, tag);
        }
        mesh
    }

    #[test]
    fn cantilever_beam_fea_root_stress_exceeds_free_tip() {
        let beam = make_box_mesh(0.25, 0.05, 0.05);
        let res = solve_solid_conforming_fea("cantilever", &beam, "C45 steel", 1500.0, 10);
        assert!(res.is_ok(), "unexpected error: {res:?}");
        let Ok(field) = res else { return };
        assert!(field.peak_von_mises_mpa.is_finite() && field.peak_von_mises_mpa > 0.0);
        assert!(field.safety_factor.is_finite() && field.safety_factor > 0.0);
        assert_eq!(field.inverted_tets, 0);
        assert_eq!(field.vertex_stress.len(), beam.vertex_count());

        let (mut root_sum, mut root_n, mut tip_sum, mut tip_n) = (0.0_f64, 0_usize, 0.0_f64, 0_usize);
        for vi in 0..beam.vertex_count() {
            let x = beam.xs.get(vi).copied().unwrap_or(0.0);
            let s = f64::from(field.vertex_stress.get(vi).copied().unwrap_or(0.0));
            assert!(s.is_finite() && (0.0..=1.0).contains(&s));
            if x < 0.01 {
                root_sum += s;
                root_n += 1;
            } else if x > 0.24 {
                tip_sum += s;
                tip_n += 1;
            }
        }
        assert!(root_n > 0 && tip_n > 0);
        let root_avg = root_sum / f64::from(u32::try_from(root_n).unwrap_or(1));
        let tip_avg = tip_sum / f64::from(u32::try_from(tip_n).unwrap_or(1));
        assert!(
            root_avg > tip_avg,
            "expected fixed root stress ({root_avg}) > tip stress ({tip_avg})"
        );
    }
}
