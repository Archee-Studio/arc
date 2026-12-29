use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, TAU};

use arc_sim::c3d10::{Tet10Mesh, Tet10StaticCase, tet4_to_tet10, solve_tet10_static};
use arc_sim::modal_frf::{ModalSystem, check_campbell_margins, sweep_harmonic_frf};
use arc_sim::{
    ElasticMaterial, FixedConstraint, NodalLoad, SimError, StaticFeaCase, TetMesh3D,
    solve_tet4_static,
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

fn tri_area_yz(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let [_, ay, az] = a;
    let [_, by, bz] = b;
    let [_, cy, cz] = c;
    0.5 * ((by - ay) * (cz - az) - (bz - az) * (cy - ay)).abs()
}

fn consistent_c3d10_x_face_loads(
    mesh: &Tet10Mesh,
    lx: f64,
    total_force: [f64; 3],
) -> Vec<NodalLoad> {
    let faces: [(usize, usize, usize, usize, usize, usize); 4] = [
        (0, 1, 2, 4, 5, 6),
        (0, 1, 3, 4, 8, 7),
        (0, 2, 3, 6, 9, 7),
        (1, 2, 3, 5, 9, 8),
    ];
    let mut area_weights = vec![0.0_f64; mesh.nodes.len()];
    let mut total_area = 0.0_f64;
    for tet in &mesh.tets {
        for (c0, c1, c2, m0, m1, m2) in faces {
            let Some(&i0) = tet.get(c0) else { continue };
            let Some(&i1) = tet.get(c1) else { continue };
            let Some(&i2) = tet.get(c2) else { continue };
            let Some(&j0) = tet.get(m0) else { continue };
            let Some(&j1) = tet.get(m1) else { continue };
            let Some(&j2) = tet.get(m2) else { continue };
            let (Some(&p0), Some(&p1), Some(&p2)) = (
                mesh.nodes.get(i0),
                mesh.nodes.get(i1),
                mesh.nodes.get(i2),
            ) else {
                continue;
            };
            let [x0, _, _] = p0;
            let [x1, _, _] = p1;
            let [x2, _, _] = p2;
            if (x0 - lx).abs() < 1e-12 && (x1 - lx).abs() < 1e-12 && (x2 - lx).abs() < 1e-12 {
                let area = tri_area_yz(p0, p1, p2);
                total_area += area;
                let share = area / 3.0;
                for mid in [j0, j1, j2] {
                    if let Some(w) = area_weights.get_mut(mid) {
                        *w += share;
                    }
                }
            }
        }
    }
    let [fx, fy, fz] = total_force;
    let mut loads = Vec::new();
    for (idx, &w) in area_weights.iter().enumerate() {
        if w > 0.0 {
            let frac = w / total_area;
            loads.push(NodalLoad {
                node_index: idx,
                force_n: [fx * frac, fy * frac, fz * frac],
            });
        }
    }
    loads
}

fn assert_honest_not_checked(not_checked: &[String]) {
    let required = [
        "fatigue (cyclic S-N life)",
        "thermal expansion and steady-state heat transfer",
        "linear and nonlinear buckling",
        "post-yield plasticity",
        "nonlinear contact and bolt preload",
    ];
    for item in required {
        assert!(
            not_checked.iter().any(|entry| entry == item),
            "missing disclosure '{item}'"
        );
    }
}

#[test]
fn tet4_to_tet10_deduplicates_shared_edges() {
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let tets = vec![[0, 1, 2, 3], [0, 2, 1, 4]];
    let mesh_res = tet4_to_tet10(&nodes, &tets);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };

    assert_eq!(mesh.nodes.len(), 14);
    assert_eq!(mesh.tets.len(), 2);

    let (Some(t0), Some(t1)) = (mesh.tets.first(), mesh.tets.get(1)) else {
        return;
    };
    let (Some(&t0_01), Some(&t0_12), Some(&t0_20)) = (t0.get(4), t0.get(5), t0.get(6)) else {
        return;
    };
    let (Some(&t1_02), Some(&t1_21), Some(&t1_10)) = (t1.get(4), t1.get(5), t1.get(6)) else {
        return;
    };
    assert_eq!(t0_01, t1_10);
    assert_eq!(t0_12, t1_21);
    assert_eq!(t0_20, t1_02);

    let unique: BTreeSet<usize> = t0.iter().chain(t1.iter()).copied().collect();
    assert_eq!(unique.len(), 14);

    if let Some(&p01) = mesh.nodes.get(t0_01) {
        assert_eq!(p01, [0.5, 0.0, 0.0]);
    }
    if let Some(&p12) = mesh.nodes.get(t0_12) {
        assert_eq!(p12, [0.5, 0.5, 0.0]);
    }
    if let Some(&p20) = mesh.nodes.get(t0_20) {
        assert_eq!(p20, [0.0, 0.5, 0.0]);
    }

    let inverted = vec![[0, 2, 1, 3]];
    assert!(matches!(
        tet4_to_tet10(&nodes, &inverted),
        Err(SimError::InvalidSpec { field: "mesh.tets", .. })
    ));
}

#[test]
fn c3d10_uniform_tension_bar_matches_analytical() {
    let (lx, ly, lz, force_n) = (0.100, 0.020, 0.020, 40_000.0);
    let area = ly * lz;
    let mat = c45_steel();
    let lin_res = TetMesh3D::make_box_tet_mesh(lx, ly, lz, 2, 1, 1);
    assert!(lin_res.is_ok());
    let Ok(lin_mesh) = lin_res else { return };
    let quad_res = tet4_to_tet10(&lin_mesh.nodes, &lin_mesh.tets);
    assert!(quad_res.is_ok());
    let Ok(mesh) = quad_res else { return };

    let mut fixed = Vec::new();
    for (idx, p) in mesh.nodes.iter().enumerate() {
        let [x, y, z] = *p;
        if x.abs() < 1e-12 {
            let is_origin = y.abs() < 1e-12 && z.abs() < 1e-12;
            let is_y_edge = (y - ly).abs() < 1e-12 && z.abs() < 1e-12;
            fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: is_origin,
                fix_z: is_origin || is_y_edge,
            });
        }
    }
    let loads = consistent_c3d10_x_face_loads(&mesh, lx, [force_n, 0.0, 0.0]);
    let case = Tet10StaticCase {
        name: "c3d10_tension_bar".to_owned(),
        mesh: mesh.clone(),
        material: mat.clone(),
        fixed,
        loads,
    };

    let rep_res = solve_tet10_static(&case);
    assert!(rep_res.is_ok());
    let Ok(report) = rep_res else { return };

    let expected_vm_mpa = (force_n / area) * 1e-6;
    let expected_dl = force_n * lx / (mat.youngs_modulus_pa * area);

    let vm_err = (report.peak_von_mises_mpa - expected_vm_mpa).abs() / expected_vm_mpa;
    assert!(
        vm_err < 0.005,
        "peak VM {} MPa vs {expected_vm_mpa} MPa (err {vm_err})",
        report.peak_von_mises_mpa
    );
    for (ti, &vm_c) in report.tet_centroid_von_mises_pa.iter().enumerate() {
        let err = (vm_c * 1e-6 - expected_vm_mpa).abs() / expected_vm_mpa;
        assert!(err < 0.005, "tet {ti} centroid VM err {err}");
    }
    for (ti, gp) in report.tet_gauss_von_mises_pa.iter().enumerate() {
        for (gi, &vm_g) in gp.iter().enumerate() {
            let err = (vm_g * 1e-6 - expected_vm_mpa).abs() / expected_vm_mpa;
            assert!(err < 0.005, "tet {ti} gp {gi} VM err {err}");
        }
    }

    let mut sum_ux = 0.0_f64;
    let mut tip_count = 0_u32;
    for (idx, p) in mesh.nodes.iter().enumerate() {
        let [x, _, _] = *p;
        if (x - lx).abs() < 1e-12
            && let Some(&[ux, _, _]) = report.node_displacements.get(idx)
        {
            sum_ux += ux;
            tip_count += 1;
        }
    }
    assert!(tip_count > 0);
    let avg_dl = sum_ux / f64::from(tip_count);
    let dl_err = (avg_dl - expected_dl).abs() / expected_dl;
    assert!(
        dl_err < 0.005,
        "avg elongation {avg_dl} m vs {expected_dl} m (err {dl_err})"
    );
    assert_eq!(report.solver, "arc-c3d10");
    assert!(report.passed_yield);
    assert_honest_not_checked(&report.not_checked);
}

#[test]
fn c3d10_cantilever_beam_beats_c3d4_and_matches_euler_bernoulli() {
    let (lx, ly, lz, total_fy) = (0.200, 0.020, 0.020, -1_000.0);
    let mat = c45_steel();
    let lin_res = TetMesh3D::make_box_tet_mesh(lx, ly, lz, 8, 1, 1);
    assert!(lin_res.is_ok());
    let Ok(lin_mesh) = lin_res else { return };

    let mut lin_fixed = Vec::new();
    let mut lin_tip = Vec::new();
    for (idx, p) in lin_mesh.nodes.iter().enumerate() {
        let [x, _, _] = *p;
        if x.abs() < 1e-12 {
            lin_fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            });
        }
        if (x - lx).abs() < 1e-12 {
            lin_tip.push(idx);
        }
    }
    let tip_u32_res = u32::try_from(lin_tip.len());
    assert!(tip_u32_res.is_ok());
    let Ok(tip_u32) = tip_u32_res else { return };
    let lin_loads = lin_tip
        .iter()
        .map(|&idx| NodalLoad {
            node_index: idx,
            force_n: [0.0, total_fy / f64::from(tip_u32), 0.0],
        })
        .collect();
    let lin_case = StaticFeaCase {
        name: "c3d4_cantilever_coarse".to_owned(),
        mesh: lin_mesh.clone(),
        material: mat.clone(),
        fixed: lin_fixed,
        loads: lin_loads,
    };
    let lin_rep_res = solve_tet4_static(&lin_case);
    assert!(lin_rep_res.is_ok());
    let Ok(lin_report) = lin_rep_res else { return };

    let quad_res = tet4_to_tet10(&lin_mesh.nodes, &lin_mesh.tets);
    assert!(quad_res.is_ok());
    let Ok(quad_mesh) = quad_res else { return };
    let mut quad_fixed = Vec::new();
    for (idx, p) in quad_mesh.nodes.iter().enumerate() {
        let [x, _, _] = *p;
        if x.abs() < 1e-12 {
            quad_fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            });
        }
    }
    let quad_loads = consistent_c3d10_x_face_loads(&quad_mesh, lx, [0.0, total_fy, 0.0]);
    let quad_case = Tet10StaticCase {
        name: "c3d10_cantilever_coarse".to_owned(),
        mesh: quad_mesh,
        material: mat.clone(),
        fixed: quad_fixed,
        loads: quad_loads,
    };
    let quad_rep_res = solve_tet10_static(&quad_case);
    assert!(quad_rep_res.is_ok());
    let Ok(quad_report) = quad_rep_res else { return };

    let moment_i = lz * ly * ly * ly / 12.0;
    let delta_eb = total_fy.abs() * lx * lx * lx / (3.0 * mat.youngs_modulus_pa * moment_i);
    let quad_err = (quad_report.max_deflection_m - delta_eb).abs() / delta_eb;
    let lin_err = (lin_report.max_deflection_m - delta_eb).abs() / delta_eb;

    assert!(
        quad_err < 0.05,
        "C3D10 deflection {} m vs EB {delta_eb} m (err {quad_err:.4}, C3D4 err {lin_err:.4})",
        quad_report.max_deflection_m
    );
    assert!(
        quad_err < lin_err,
        "C3D10 err {quad_err:.4} should beat C3D4 err {lin_err:.4}"
    );
    assert_eq!(quad_report.tet_centroid_von_mises_pa.len(), lin_mesh.tets.len());
    assert_eq!(quad_report.tet_gauss_von_mises_pa.len(), lin_mesh.tets.len());
    assert!(quad_report.peak_von_mises_pa > 0.0 && quad_report.safety_factor.is_finite());
    assert_honest_not_checked(&quad_report.not_checked);
}

#[test]
fn harmonic_frf_matches_textbook_sdof_peak() {
    let fn_hz = 50.0;
    let zeta = 0.02;
    let mass = 2.5;
    let wn = TAU * fn_hz;
    let stiffness = mass * wn * wn;
    let expected_peak = 1.0 / (2.0 * zeta * stiffness);

    let sys = ModalSystem {
        natural_freqs_hz: vec![fn_hz],
        modal_damping: vec![zeta],
        modal_masses: vec![mass],
        mode_shapes_at_exc: vec![1.0],
        mode_shapes_at_resp: vec![1.0],
    };

    let sweep_res = sweep_harmonic_frf(&sys, 10.0, 90.0, 81);
    assert!(sweep_res.is_ok());
    let Ok(points) = sweep_res else { return };
    assert_eq!(points.len(), 81);

    let Some(peak_pt) = points
        .iter()
        .max_by(|a, b| a.magnitude_m_per_n.total_cmp(&b.magnitude_m_per_n))
    else {
        return;
    };
    assert!((peak_pt.freq_hz - fn_hz).abs() < 1e-12);
    let rel_err = (peak_pt.magnitude_m_per_n - expected_peak).abs() / expected_peak;
    assert!(
        rel_err < 1e-4,
        "peak {} vs expected {expected_peak} (rel_err {rel_err})",
        peak_pt.magnitude_m_per_n
    );
    assert!((peak_pt.phase_rad + FRAC_PI_2).abs() < 1e-6);

    let Some(low_pt) = points.first() else { return };
    let Some(high_pt) = points.last() else { return };
    assert!(peak_pt.magnitude_m_per_n > 10.0 * low_pt.magnitude_m_per_n);
    assert!(peak_pt.magnitude_m_per_n > 10.0 * high_pt.magnitude_m_per_n);

    let undamped = ModalSystem {
        natural_freqs_hz: vec![fn_hz],
        modal_damping: vec![0.0],
        modal_masses: vec![mass],
        mode_shapes_at_exc: vec![1.0],
        mode_shapes_at_resp: vec![1.0],
    };
    assert!(matches!(
        sweep_harmonic_frf(&undamped, fn_hz, fn_hz, 1),
        Err(SimError::InvalidSpec { field: "freq_hz", .. })
    ));
}

#[test]
fn campbell_margins_flags_resonance_and_passes_clear_mode() {
    let operating_rpm = 1460.0;
    let natural_freqs = [1460.0 / 60.0, 65.0];
    let orders = [1_u32, 2_u32];

    let res = check_campbell_margins(&natural_freqs, operating_rpm, &orders, 20.0);
    assert!(res.is_ok());
    let Ok(crossings) = res else { return };
    assert_eq!(crossings.len(), 4);

    let Some(m0_1x) = crossings.first() else { return };
    assert_eq!(m0_1x.mode_index, 0);
    assert_eq!(m0_1x.harmonic_order, 1);
    assert!((m0_1x.crossing_rpm - 1460.0).abs() < 1e-9);
    assert!(m0_1x.separation_margin_pct < 1e-9);
    assert!(!m0_1x.safe);

    let Some(m1_1x) = crossings.get(2) else { return };
    assert_eq!(m1_1x.mode_index, 1);
    assert_eq!(m1_1x.harmonic_order, 1);
    assert!((m1_1x.crossing_rpm - 3900.0).abs() < 1e-9);
    assert!(m1_1x.separation_margin_pct > 100.0);
    assert!(m1_1x.safe);

    let Some(m1_2x) = crossings.get(3) else { return };
    assert_eq!(m1_2x.mode_index, 1);
    assert_eq!(m1_2x.harmonic_order, 2);
    assert!((m1_2x.crossing_rpm - 1950.0).abs() < 1e-9);
    assert!(m1_2x.separation_margin_pct > 30.0);
    assert!(m1_2x.safe);

    assert!(matches!(
        check_campbell_margins(&natural_freqs, operating_rpm, &[0], 20.0),
        Err(SimError::InvalidSpec { field: "orders", .. })
    ));
}
