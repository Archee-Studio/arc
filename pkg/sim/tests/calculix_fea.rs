use arc_sim::{ElasticMaterial, FixedConstraint, NodalLoad, SimError, StaticFeaCase, TetMesh3D, solve_tet4_static};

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
    let u = [b[1] - a[1], b[2] - a[2]];
    let v = [c[1] - a[1], c[2] - a[2]];
    0.5 * (u[0] * v[1] - u[1] * v[0]).abs()
}

fn consistent_x_face_loads(mesh: &TetMesh3D, lx: f64, total_fx: f64) -> Vec<NodalLoad> {
    let mut area_weights = vec![0.0_f64; mesh.nodes.len()];
    let mut total_area = 0.0_f64;
    for &[a, b, c, d] in &mesh.tets {
        for [i0, i1, i2] in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
            if let (Some(&p0), Some(&p1), Some(&p2)) = (
                mesh.nodes.get(i0),
                mesh.nodes.get(i1),
                mesh.nodes.get(i2),
            ) && (p0[0] - lx).abs() < 1e-12
                && (p1[0] - lx).abs() < 1e-12
                && (p2[0] - lx).abs() < 1e-12
            {
                let area = tri_area_yz(p0, p1, p2);
                total_area += area;
                let share = area / 3.0;
                for idx in [i0, i1, i2] {
                    if let Some(w) = area_weights.get_mut(idx) {
                        *w += share;
                    }
                }
            }
        }
    }
    let traction = total_fx / total_area;
    let mut loads = Vec::new();
    for (idx, &w) in area_weights.iter().enumerate() {
        if w > 0.0 {
            loads.push(NodalLoad {
                node_index: idx,
                force_n: [w * traction, 0.0, 0.0],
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
fn uniaxial_tensile_bar_matches_analytical_c45_steel() {
    let (lx, ly, lz, force_n) = (0.100, 0.020, 0.020, 40_000.0);
    let area = ly * lz;
    let mat = c45_steel();
    let mesh_res = TetMesh3D::make_box_tet_mesh(lx, ly, lz, 4, 2, 2);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };

    let mut fixed = Vec::new();
    for (idx, p) in mesh.nodes.iter().enumerate() {
        if p[0].abs() < 1e-12 {
            let is_origin = p[1].abs() < 1e-12 && p[2].abs() < 1e-12;
            let is_y_edge = (p[1] - ly).abs() < 1e-12 && p[2].abs() < 1e-12;
            fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: is_origin,
                fix_z: is_origin || is_y_edge,
            });
        }
    }
    let loads = consistent_x_face_loads(&mesh, lx, force_n);
    let case = StaticFeaCase {
        name: "c45_uniaxial_bar".to_owned(),
        mesh: mesh.clone(),
        material: mat.clone(),
        fixed,
        loads,
    };

    let report_res = solve_tet4_static(&case);
    assert!(report_res.is_ok());
    let Ok(report) = report_res else { return };

    let expected_vm_mpa = (force_n / area) * 1e-6;
    let expected_dl = force_n * lx / (mat.youngs_modulus_pa * area);
    let expected_sf = mat.yield_strength_pa / (force_n / area);

    let vm_rel_err = (report.peak_von_mises_mpa - expected_vm_mpa).abs() / expected_vm_mpa;
    assert!(
        vm_rel_err < 0.005,
        "peak VM {} MPa vs expected {expected_vm_mpa} MPa (err {vm_rel_err})",
        report.peak_von_mises_mpa
    );
    for (ti, &vm_pa) in report.tet_von_mises_pa.iter().enumerate() {
        let err = (vm_pa * 1e-6 - expected_vm_mpa).abs() / expected_vm_mpa;
        assert!(err < 0.005, "tet {ti} VM {vm_pa} Pa err {err}");
    }

    let mut sum_ux = 0.0_f64;
    let mut tip_count = 0_u32;
    for (idx, p) in mesh.nodes.iter().enumerate() {
        if (p[0] - lx).abs() < 1e-12 {
            assert!(report.node_displacements.get(idx).is_some());
            if let Some(&disp) = report.node_displacements.get(idx) {
                sum_ux += disp[0];
                tip_count += 1;
            }
        }
    }
    let avg_dl = sum_ux / f64::from(tip_count);
    let dl_rel_err = (avg_dl - expected_dl).abs() / expected_dl;
    assert!(
        dl_rel_err < 0.005,
        "avg elongation {avg_dl} m vs expected {expected_dl} m (err {dl_rel_err})"
    );
    let sf_rel_err = (report.safety_factor - expected_sf).abs() / expected_sf;
    assert!(
        sf_rel_err < 0.005,
        "SF {} vs expected {expected_sf} (err {sf_rel_err})",
        report.safety_factor
    );
    assert!(report.passed_yield);
    assert_eq!(report.solver, "arc-c3d4");
    assert_honest_not_checked(&report.not_checked);
}

#[test]
fn cantilever_bracket_deflection_and_stress() {
    let (lx, ly, lz, total_fy) = (0.200, 0.020, 0.020, -1_000.0);
    let mat = c45_steel();
    let mesh_res = TetMesh3D::make_box_tet_mesh(lx, ly, lz, 10, 2, 2);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };

    let mut fixed = Vec::new();
    let mut tip_nodes = Vec::new();
    for (idx, p) in mesh.nodes.iter().enumerate() {
        if p[0].abs() < 1e-12 {
            fixed.push(FixedConstraint {
                node_index: idx,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            });
        }
        if (p[0] - lx).abs() < 1e-12 {
            tip_nodes.push(idx);
        }
    }
    let tip_count_res = u32::try_from(tip_nodes.len());
    assert!(tip_count_res.is_ok());
    let Ok(tip_count) = tip_count_res else { return };
    let per_node_fy = total_fy / f64::from(tip_count);
    let loads = tip_nodes
        .iter()
        .map(|&idx| NodalLoad {
            node_index: idx,
            force_n: [0.0, per_node_fy, 0.0],
        })
        .collect();

    let case = StaticFeaCase {
        name: "steel_cantilever".to_owned(),
        mesh,
        material: mat.clone(),
        fixed,
        loads,
    };

    let report_res = solve_tet4_static(&case);
    assert!(report_res.is_ok());
    let Ok(report) = report_res else { return };

    let moment_i = lz * ly * ly * ly / 12.0;
    let delta_eb = total_fy.abs() * lx * lx * lx / (3.0 * mat.youngs_modulus_pa * moment_i);
    let sigma_eb = total_fy.abs() * lx * (ly * 0.5) / moment_i;

    assert!(
        report.max_deflection_m > 0.25 * delta_eb && report.max_deflection_m < 1.3 * delta_eb,
        "deflection {} outside bracket around EB {delta_eb}",
        report.max_deflection_m
    );
    assert!(
        report.peak_von_mises_pa > 0.25 * sigma_eb && report.peak_von_mises_pa < 2.0 * sigma_eb,
        "peak VM {} outside bracket around EB {sigma_eb}",
        report.peak_von_mises_pa
    );
    assert!(!tip_nodes.is_empty());
    if let Some(&first_tip) = tip_nodes.first() {
        assert!(report.node_displacements.get(first_tip).is_some());
        if let Some(&tip_disp) = report.node_displacements.get(first_tip) {
            assert!(tip_disp[1] < 0.0, "tip should deflect downward");
        }
    }
    assert!(report.safety_factor.is_finite() && report.safety_factor > 0.0);
    assert_honest_not_checked(&report.not_checked);
}

#[test]
fn rejects_inverted_tetrahedron() {
    let mesh = TetMesh3D {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        tets: vec![[0, 1, 2, 3]],
    };
    assert!(matches!(
        mesh.validate(),
        Err(SimError::InvalidSpec { field: "mesh.tets", .. })
    ));
}
