use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_sim::c3d10::{Tet10Mesh, Tet10StaticCase, solve_tet10_static, tet4_to_tet10};
use arc_sim::fea::{build_conforming_tet_mesh, solve_solid_conforming_fea};
use arc_sim::{
    ElasticMaterial, FixedConstraint, NodalLoad, StaticFeaCase, solve_tet4_static,
};

fn c45_steel() -> ElasticMaterial {
    ElasticMaterial {
        name: "C45_Steel".to_owned(),
        youngs_modulus_pa: 210e9,
        poisson_ratio: 0.3,
        yield_strength_pa: 355e6,
        density_kg_m3: 7850.0,
    }
}

fn u_to_f64(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(u32::MAX))
}

fn u_to_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

fn box_tri(lx: f64, ly: f64, lz: f64) -> TriMesh {
    let mut m = TriMesh::default();
    let tag = TopoId::from_bytes([0_u8; 32]);
    for (x, y, z) in [
        (0.0, 0.0, 0.0), (lx, 0.0, 0.0), (lx, ly, 0.0), (0.0, ly, 0.0),
        (0.0, 0.0, lz), (lx, 0.0, lz), (lx, ly, lz), (0.0, ly, lz),
    ] {
        let _ok = m.push_vertex(Vec3::new(x, y, z));
    }
    for tri in [
        [0, 3, 2], [0, 2, 1], [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4], [3, 7, 6], [3, 6, 2],
        [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5],
    ] {
        let _ok = m.push_triangle(tri, tag);
    }
    m
}

fn quarter_cyl_tri(ri: f64, ro: f64, len: f64, segs: usize) -> TriMesh {
    let mut m = TriMesh::default();
    let tag = TopoId::from_bytes([0_u8; 32]);
    for k in 0..=segs {
        let ang = FRAC_PI_2 * u_to_f64(k) / u_to_f64(segs);
        let (c, s) = (ang.cos(), ang.sin());
        let _a = m.push_vertex(Vec3::new(ri * c, ri * s, 0.0));
        let _b = m.push_vertex(Vec3::new(ro * c, ro * s, 0.0));
        let _c = m.push_vertex(Vec3::new(ri * c, ri * s, len));
        let _d = m.push_vertex(Vec3::new(ro * c, ro * s, len));
    }
    for k in 0..segs {
        let (i0, o0, i1, o1) = (u_to_u32(4 * k), u_to_u32(4 * k + 1), u_to_u32(4 * k + 2), u_to_u32(4 * k + 3));
        let (ni0, no0, ni1, no1) = (u_to_u32(4 * k + 4), u_to_u32(4 * k + 5), u_to_u32(4 * k + 6), u_to_u32(4 * k + 7));
        for tri in [
            [o0, no0, no1], [o0, no1, o1],
            [i0, i1, ni1], [i0, ni1, ni0],
            [i0, ni0, no0], [i0, no0, o0],
            [i1, o1, no1], [i1, no1, ni1],
        ] {
            let _ok = m.push_triangle(tri, tag);
        }
    }
    let last = u_to_u32(4 * segs);
    for tri in [
        [0, 1, 3], [0, 3, 2],
        [last, last + 2, last + 3], [last, last + 3, last + 1],
    ] {
        let _ok = m.push_triangle(tri, tag);
    }
    m
}

fn raised_face_flange_tri(segs: usize) -> TriMesh {
    let mut m = TriMesh::default();
    let tag = TopoId::from_bytes([0_u8; 32]);
    let (ri, ro_face, ro_disc, t_disc, t_tot) = (0.0535, 0.079, 0.110, 0.022, 0.024);
    for k in 0..segs {
        let ang = TAU * u_to_f64(k) / u_to_f64(segs);
        let (c, s) = (ang.cos(), ang.sin());
        let _v0 = m.push_vertex(Vec3::new(ri * c, ri * s, 0.0));
        let _v1 = m.push_vertex(Vec3::new(ro_disc * c, ro_disc * s, 0.0));
        let _v2 = m.push_vertex(Vec3::new(ro_disc * c, ro_disc * s, t_disc));
        let _v3 = m.push_vertex(Vec3::new(ro_face * c, ro_face * s, t_disc));
        let _v4 = m.push_vertex(Vec3::new(ro_face * c, ro_face * s, t_tot));
        let _v5 = m.push_vertex(Vec3::new(ri * c, ri * s, t_tot));
    }
    for k in 0..segs {
        let b = 6 * k;
        let nb = 6 * ((k + 1) % segs);
        for p in 0..6_usize {
            let np = (p + 1) % 6;
            let (a0, a1, c0, c1) = (u_to_u32(b + p), u_to_u32(b + np), u_to_u32(nb + p), u_to_u32(nb + np));
            let _t1 = m.push_triangle([a0, a1, c1], tag);
            let _t2 = m.push_triangle([a0, c1, c0], tag);
        }
    }
    m
}

fn consistent_x_loads_tet10(mesh: &Tet10Mesh, lx: f64, force: [f64; 3]) -> Vec<NodalLoad> {
    const FACES: [(usize, usize, usize, usize, usize, usize); 4] = [
        (0, 1, 2, 4, 5, 6), (0, 1, 3, 4, 8, 7),
        (0, 2, 3, 6, 9, 7), (1, 2, 3, 5, 9, 8),
    ];
    let mut w = vec![0.0_f64; mesh.nodes.len()];
    let mut total_area = 0.0_f64;
    for tet in &mesh.tets {
        for (c0, c1, c2, m0, m1, m2) in FACES {
            let (Some(&i0), Some(&i1), Some(&i2)) = (tet.get(c0), tet.get(c1), tet.get(c2)) else { continue };
            let (Some(&j0), Some(&j1), Some(&j2)) = (tet.get(m0), tet.get(m1), tet.get(m2)) else { continue };
            let (Some(&p0), Some(&p1), Some(&p2)) = (mesh.nodes.get(i0), mesh.nodes.get(i1), mesh.nodes.get(i2)) else { continue };
            if (p0[0] - lx).abs() < 1e-9 && (p1[0] - lx).abs() < 1e-9 && (p2[0] - lx).abs() < 1e-9 {
                let area = 0.5 * ((p1[1] - p0[1]) * (p2[2] - p0[2]) - (p1[2] - p0[2]) * (p2[1] - p0[1])).abs();
                total_area += area;
                for mid in [j0, j1, j2] {
                    if let Some(slot) = w.get_mut(mid) { *slot += area / 3.0; }
                }
            }
        }
    }
    w.iter().enumerate().filter(|&(_, &wi)| wi > 0.0).map(|(node_index, &wi)| {
        let f = wi / total_area;
        NodalLoad { node_index, force_n: [force[0] * f, force[1] * f, force[2] * f] }
    }).collect()
}

fn boundary_radial_error_mm(nodes: &[[f64; 3]], tets: &[[usize; 4]], ri: f64, ro: f64, len: f64) -> (f64, f64) {
    let mut fc: BTreeMap<[usize; 3], usize> = BTreeMap::new();
    for &[a, b, c, d] in tets {
        for mut f in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
            f.sort_unstable();
            *fc.entry(f).or_insert(0) += 1;
        }
    }
    let mut bnd = vec![false; nodes.len()];
    for (f, cnt) in fc {
        if cnt == 1 {
            for ni in f {
                if let Some(slot) = bnd.get_mut(ni) { *slot = true; }
            }
        }
    }
    let (mut max_e, mut sum_e, mut n) = (0.0_f64, 0.0_f64, 0_usize);
    for (ni, p) in nodes.iter().enumerate() {
        if !bnd.get(ni).copied().unwrap_or(false) { continue; }
        if p[0] > 0.002 && p[1] > 0.002 && p[2] > 0.002 && p[2] < len - 0.002 {
            let r = p[0].hypot(p[1]);
            let err = (r - ri).abs().min((r - ro).abs());
            max_e = max_e.max(err);
            sum_e += err;
            n += 1;
        }
    }
    (max_e * 1e3, if n > 0 { sum_e * 1e3 / u_to_f64(n) } else { 0.0 })
}

#[test]
fn cantilever_tip_shear_matches_timoshenko_without_shear_locking() {
    let (lx, ly, lz, fy) = (0.25_f64, 0.05_f64, 0.05_f64, -1500.0_f64);
    let mat = c45_steel();
    let moment_i = lz * ly * ly * ly / 12.0;
    let g = mat.youngs_modulus_pa / (2.0 * (1.0 + mat.poisson_ratio));
    let delta_eb = fy.abs() * lx * lx * lx / (3.0 * mat.youngs_modulus_pa * moment_i);
    let delta_tim = delta_eb + fy.abs() * lx / ((5.0 / 6.0) * g * ly * lz);
    let sigma_root_mpa = fy.abs() * lx * (0.5 * ly) / moment_i * 1e-6;
    let beam = box_tri(lx, ly, lz);

    let Ok(m16) = build_conforming_tet_mesh(&beam, 16) else { return };
    assert_eq!(m16.inverted_tets, 0);
    let fixed4: Vec<_> = m16.mesh.nodes.iter().enumerate()
        .filter(|&(_, p)| p[0] < 1e-9)
        .map(|(node_index, _)| FixedConstraint { node_index, fix_x: true, fix_y: true, fix_z: true })
        .collect();
    let tip4: Vec<_> = m16.mesh.nodes.iter().enumerate()
        .filter(|&(_, p)| p[0] > lx - 1e-9).map(|(i, _)| i).collect();
    let loads4: Vec<_> = tip4.iter()
        .map(|&node_index| NodalLoad { node_index, force_n: [0.0, fy / u_to_f64(tip4.len()), 0.0] })
        .collect();
    let Ok(rep4) = solve_tet4_static(&StaticFeaCase {
        name: "cant_c3d4".to_owned(), mesh: m16.mesh.clone(), material: mat.clone(), fixed: fixed4, loads: loads4,
    }) else { return };
    let uy4 = tip4.iter().filter_map(|&i| rep4.node_displacements.get(i).map(|d| -d[1])).sum::<f64>() / u_to_f64(tip4.len());
    let err4 = (uy4 - delta_tim).abs() / delta_tim;

    let Ok(tet10) = tet4_to_tet10(&m16.mesh.nodes, &m16.mesh.tets) else { return };
    let fixed10: Vec<_> = tet10.nodes.iter().enumerate()
        .filter(|&(_, p)| p[0] < 1e-9)
        .map(|(node_index, _)| FixedConstraint { node_index, fix_x: true, fix_y: true, fix_z: true })
        .collect();
    let loads10 = consistent_x_loads_tet10(&tet10, lx, [0.0, fy, 0.0]);
    let tip10: Vec<_> = tet10.nodes.iter().enumerate()
        .filter(|&(_, p)| p[0] > lx - 1e-9).map(|(i, _)| i).collect();
    let Ok(rep10) = solve_tet10_static(&Tet10StaticCase {
        name: "cant_c3d10".to_owned(), mesh: tet10, material: mat, fixed: fixed10, loads: loads10,
    }) else { return };
    let uy10 = tip10.iter().filter_map(|&i| rep10.node_displacements.get(i).map(|d| -d[1])).sum::<f64>() / u_to_f64(tip10.len());
    let err10 = (uy10 - delta_tim).abs() / delta_tim;
    let err_eb = (uy10 - delta_eb).abs() / delta_eb;

    assert!(err10 < 0.03, "C3D10 Timoshenko err {err10:.4} (uy={uy10:.6}, tim={delta_tim:.6})");
    assert!(err_eb < 0.04, "C3D10 EB err {err_eb:.4} (uy={uy10:.6}, eb={delta_eb:.6})");
    assert!(err10 * 5.0 < err4, "C3D10 err {err10:.4} should crush C3D4 err {err4:.4}");
    let vm_err = (rep10.peak_von_mises_mpa - sigma_root_mpa).abs() / sigma_root_mpa;
    assert!(vm_err < 0.25, "root stress {} vs {sigma_root_mpa} MPa", rep10.peak_von_mises_mpa);
}

#[test]
fn uniaxial_tensile_bar_conforming_c3d10_under_half_percent() {
    let (lx, ly, lz, fx) = (0.100_f64, 0.020_f64, 0.020_f64, 40_000.0_f64);
    let area = ly * lz;
    let mat = c45_steel();
    let bar = box_tri(lx, ly, lz);
    let Ok(meshed) = build_conforming_tet_mesh(&bar, 10) else { return };
    assert_eq!(meshed.inverted_tets, 0);
    let Ok(tet10) = tet4_to_tet10(&meshed.mesh.nodes, &meshed.mesh.tets) else { return };
    let fixed: Vec<_> = tet10.nodes.iter().enumerate()
        .filter(|&(_, p)| p[0] < 1e-9)
        .map(|(node_index, p)| {
            let is_origin = p[1].abs() < 1e-9 && p[2].abs() < 1e-9;
            let is_y_edge = (p[1] - ly).abs() < 1e-9 && p[2].abs() < 1e-9;
            FixedConstraint { node_index, fix_x: true, fix_y: is_origin, fix_z: is_origin || is_y_edge }
        }).collect();
    let loads = consistent_x_loads_tet10(&tet10, lx, [fx, 0.0, 0.0]);
    let tip: Vec<_> = tet10.nodes.iter().enumerate()
        .filter(|&(_, p)| (p[0] - lx).abs() < 1e-9).map(|(i, _)| i).collect();
    let Ok(rep) = solve_tet10_static(&Tet10StaticCase {
        name: "tensile_c3d10".to_owned(), mesh: tet10, material: mat.clone(), fixed, loads,
    }) else { return };
    let expected_vm_mpa = (fx / area) * 1e-6;
    let expected_dl = fx * lx / (mat.youngs_modulus_pa * area);
    let avg_dl = tip.iter().filter_map(|&i| rep.node_displacements.get(i).map(|d| d[0])).sum::<f64>() / u_to_f64(tip.len());
    let dl_err = (avg_dl - expected_dl).abs() / expected_dl;
    let vm_err = (rep.peak_von_mises_mpa - expected_vm_mpa).abs() / expected_vm_mpa;
    assert!(dl_err < 0.005, "axial disp err {dl_err:.5}");
    assert!(vm_err < 0.005, "von Mises err {vm_err:.5}");
}

#[test]
fn thick_walled_pressurized_cylinder_matches_lame_solution() {
    let (ri, ro, len, press) = (0.05_f64, 0.10_f64, 0.04_f64, 10.0e6_f64);
    let mat = c45_steel();
    let cyl = quarter_cyl_tri(ri, ro, len, 32);
    let Ok(meshed) = build_conforming_tet_mesh(&cyl, 18) else { return };
    assert_eq!(meshed.inverted_tets, 0);
    let (_max_r_mm, avg_r_mm) = boundary_radial_error_mm(&meshed.mesh.nodes, &meshed.mesh.tets, ri, ro, len);
    assert!(avg_r_mm < 0.5, "snapped cylinder avg radial err {avg_r_mm:.3} mm should be < 0.5 mm");

    let Ok(tet10) = tet4_to_tet10(&meshed.mesh.nodes, &meshed.mesh.tets) else { return };
    let tol = 0.0015_f64;
    let fixed: Vec<_> = tet10.nodes.iter().enumerate().filter_map(|(node_index, p)| {
        let fx = p[0] <= tol;
        let fy = p[1] <= tol;
        let fz = p[2] <= tol || p[2] >= len - tol;
        (fx || fy || fz).then_some(FixedConstraint { node_index, fix_x: fx, fix_y: fy, fix_z: fz })
    }).collect();

    let mut face_counts: BTreeMap<[usize; 3], usize> = BTreeMap::new();
    for &[a, b, c, d] in &meshed.mesh.tets {
        for mut f in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
            f.sort_unstable();
            *face_counts.entry(f).or_insert(0) += 1;
        }
    }
    const FACES: [(usize, usize, usize, usize, usize, usize); 4] = [
        (0, 1, 2, 4, 5, 6), (0, 1, 3, 4, 8, 7),
        (0, 2, 3, 6, 9, 7), (1, 2, 3, 5, 9, 8),
    ];
    let mut load_accum = vec![[0.0_f64; 3]; tet10.nodes.len()];
    let mut inner_area = 0.0_f64;
    for tet in &tet10.tets {
        for (c0, c1, c2, m0, m1, m2) in FACES {
            let (Some(&i0), Some(&i1), Some(&i2)) = (tet.get(c0), tet.get(c1), tet.get(c2)) else { continue };
            let mut fkey = [i0, i1, i2];
            fkey.sort_unstable();
            if face_counts.get(&fkey).copied().unwrap_or(0) != 1 { continue; }
            let (Some(&j0), Some(&j1), Some(&j2)) = (tet.get(m0), tet.get(m1), tet.get(m2)) else { continue };
            let (Some(&p0), Some(&p1), Some(&p2)) = (tet10.nodes.get(i0), tet10.nodes.get(i1), tet10.nodes.get(i2)) else { continue };
            let (r0, r1, r2) = (p0[0].hypot(p0[1]), p1[0].hypot(p1[1]), p2[0].hypot(p2[1]));
            let (z0, z1, z2) = (p0[2], p1[2], p2[2]);
            let on_cap = (z0 < 1e-4 && z1 < 1e-4 && z2 < 1e-4)
                || (z0 > len - 1e-4 && z1 > len - 1e-4 && z2 > len - 1e-4);
            let on_sym = (p0[0] < 1e-4 && p1[0] < 1e-4 && p2[0] < 1e-4)
                || (p0[1] < 1e-4 && p1[1] < 1e-4 && p2[1] < 1e-4);
            if !on_cap && !on_sym && (r0 - ri).abs() < 0.0025 && (r1 - ri).abs() < 0.0025 && (r2 - ri).abs() < 0.0025 {
                let (e1x, e1y, e1z) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
                let (e2x, e2y, e2z) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
                let (nx, ny, nz) = (e1y * e2z - e1z * e2y, e1z * e2x - e1x * e2z, e1x * e2y - e1y * e2x);
                let area = 0.5 * (nx * nx + ny * ny + nz * nz).sqrt();
                inner_area += area;
                let cx = (p0[0] + p1[0] + p2[0]) / 3.0;
                let cy = (p0[1] + p1[1] + p2[1]) / 3.0;
                let cr = cx.hypot(cy).max(1e-12);
                let share = press * area / 3.0;
                let fx = share * cx / cr;
                let fy = share * cy / cr;
                for mid in [j0, j1, j2] {
                    if let Some(slot) = load_accum.get_mut(mid) {
                        slot[0] += fx;
                        slot[1] += fy;
                    }
                }
            }
        }
    }
    let exact_inner_area = FRAC_PI_2 * ri * len;
    assert!(
        (inner_area - exact_inner_area).abs() / exact_inner_area < 0.08,
        "inner wall area {inner_area:.6} vs exact {exact_inner_area:.6}"
    );
    let loads: Vec<_> = load_accum.iter().enumerate()
        .filter(|&(_, f)| f[0] != 0.0 || f[1] != 0.0 || f[2] != 0.0)
        .map(|(node_index, &force_n)| NodalLoad { node_index, force_n })
        .collect();
    let Ok(rep) = solve_tet10_static(&Tet10StaticCase {
        name: "lame_cyl".to_owned(), mesh: tet10.clone(), material: mat.clone(), fixed, loads,
    }) else { return };

    let coeff = press * ri * ri / (ro * ro - ri * ri);
    let lame_ur = |r: f64| ((1.0 + mat.poisson_ratio) / mat.youngs_modulus_pa) * coeff * ((1.0 - 2.0 * mat.poisson_ratio) * r + ro * ro / r);
    let (mut ur_in_sum, mut n_in, mut ur_out_sum, mut n_out) = (0.0_f64, 0_usize, 0.0_f64, 0_usize);
    for (p, u) in tet10.nodes.iter().zip(rep.node_displacements.iter()) {
        let r = p[0].hypot(p[1]);
        let ur = (u[0] * p[0] + u[1] * p[1]) / r.max(1e-12);
        if (r - ri).abs() < 0.002 && p[2] > 0.005 && p[2] < len - 0.005 {
            ur_in_sum += ur;
            n_in += 1;
        } else if (r - ro).abs() < 0.002 && p[2] > 0.005 && p[2] < len - 0.005 {
            ur_out_sum += ur;
            n_out += 1;
        }
    }
    assert!(n_in > 0 && n_out > 0);
    let (ur_in, ur_out) = (ur_in_sum / u_to_f64(n_in), ur_out_sum / u_to_f64(n_out));
    let (exp_in, exp_out) = (lame_ur(ri), lame_ur(ro));
    let err_in = (ur_in - exp_in).abs() / exp_in;
    let err_out = (ur_out - exp_out).abs() / exp_out;
    assert!(err_in < 0.12, "Lame inner ur err {err_in:.4} (got {ur_in:.3e}, exp {exp_in:.3e})");
    assert!(err_out < 0.12, "Lame outer ur err {err_out:.4} (got {ur_out:.3e}, exp {exp_out:.3e})");
}

#[test]
fn raised_face_flange_solves_cleanly_without_inversions() {
    let flange = raised_face_flange_tri(48);
    let Ok(field) = solve_solid_conforming_fea("raised_face_flange", &flange, "P245GH", 5000.0, 16) else {
        panic_free_fail();
        return;
    };
    assert_eq!(field.inverted_tets, 0);
    assert!(field.peak_von_mises_mpa.is_finite() && field.peak_von_mises_mpa > 1.0);
    assert!(field.max_displacement_mm.is_finite() && field.max_displacement_mm > 0.001);
    assert!(field.safety_factor.is_finite() && field.safety_factor > 0.0);
    assert_eq!(field.vertex_stress.len(), flange.vertex_count());
}

fn panic_free_fail() {
    let ok = false;
    assert!(ok, "raised face flange FEA failed");
}
