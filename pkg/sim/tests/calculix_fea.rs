use arc_sim::{
    ElasticMaterial, FixedConstraint, NodalLoad, ResidualCert, SimError, StaticFeaCase, TetMesh3D,
    assess_brittle_stress, emit_calculix_inp, modified_mohr_safety_factor,
    parse_calculix_dat_rf_totals, parse_calculix_frd, principal_stresses, run_calculix,
    solve_tet4_static, sum_rf_totals, von_mises_stress,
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
fn emit_inp_and_parse_synthetic_frd_roundtrip() {
    let mesh_res = TetMesh3D::make_box_tet_mesh(0.01, 0.01, 0.01, 1, 1, 1);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };
    let mat = c45_steel();
    let case = StaticFeaCase {
        name: "unit_block".to_owned(),
        mesh,
        material: mat.clone(),
        fixed: vec![FixedConstraint {
            node_index: 0,
            fix_x: true,
            fix_y: true,
            fix_z: true,
        }],
        loads: vec![NodalLoad {
            node_index: 7,
            force_n: [100.0, -50.0, 25.0],
        }],
    };
    let inp_res = emit_calculix_inp(&case);
    assert!(inp_res.is_ok());
    let Ok(inp) = inp_res else { return };
    for keyword in [
        "*NODE",
        "*ELEMENT, TYPE=C3D4",
        "*SOLID SECTION",
        "*MATERIAL",
        "*ELASTIC",
        "*NSET, NSET=ARC_BC",
        "*BOUNDARY",
        "*STEP",
        "*STATIC",
        "*CLOAD",
        "*NODE PRINT, NSET=ARC_BC, GLOBAL=YES, TOTALS=ONLY",
        "RF",
        "*NODE FILE",
        "U",
        "*EL FILE",
        "S",
        "*END STEP",
    ] {
        assert!(inp.contains(keyword), "missing keyword '{keyword}' in inp");
    }

    let (sxx, syy, szz, sxy, syz, sxz) = (120.0e6, -30.0e6, 10.0e6, 40.0e6, -15.0e6, 20.0e6);
    let expected_vm = von_mises_stress(sxx, syy, szz, sxy, syz, sxz);
    let expected_sf = mat.yield_strength_pa / expected_vm;

    let mut frd = String::new();
    frd.push_str("    1C\n");
    frd.push_str(" -4  DISP        4    1\n");
    frd.push_str(" -5  D1          1    2    1    0\n");
    frd.push_str(" -5  D2          1    2    2    0\n");
    frd.push_str(" -5  D3          1    2    3    0\n");
    frd.push_str(" -1         1 0.00000E+00 0.00000E+00 0.00000E+00\n");
    frd.push_str(" -1         8 3.00000E-04-4.00000E-04 0.00000E+00\n");
    frd.push_str(" -3\n");
    frd.push_str(" -4  STRESS      6    1\n");
    for id in 1..=8 {
        frd.push_str(&format!(
            " -1{id:10}{sxx:12.5E}{syy:12.5E}{szz:12.5E}{sxy:12.5E}{syz:12.5E}{sxz:12.5E}\n"
        ));
    }
    frd.push_str(" -3\n9999\n");

    let report_res = parse_calculix_frd(&frd, &case);
    assert!(report_res.is_ok());
    let Ok(report) = report_res else { return };
    assert_eq!(report.solver, "calculix");
    assert!((report.max_deflection_m - 5.0e-4).abs() < 1e-10);
    let vm_rel = (report.peak_von_mises_pa - expected_vm).abs() / expected_vm;
    assert!(vm_rel < 1e-4, "vm_rel={vm_rel}");
    let sf_rel = (report.safety_factor - expected_sf).abs() / expected_sf;
    assert!(sf_rel < 1e-4, "sf_rel={sf_rel}");
    assert_eq!(report.passed_yield, expected_vm <= mat.yield_strength_pa);
    assert_honest_not_checked(&report.not_checked);

    let missing_stress = " -4  DISP\n -1         1 0.0 0.0 0.0\n -3\n";
    assert!(matches!(
        parse_calculix_frd(missing_stress, &case),
        Err(SimError::InvalidOutput { backend: "calculix", .. })
    ));
}

#[test]
fn run_calculix_returns_backend_unavailable() {
    let mesh_res = TetMesh3D::make_box_tet_mesh(0.01, 0.01, 0.01, 1, 1, 1);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };
    let case = StaticFeaCase {
        name: "missing_ccx".to_owned(),
        mesh,
        material: c45_steel(),
        fixed: vec![FixedConstraint {
            node_index: 0,
            fix_x: true,
            fix_y: true,
            fix_z: true,
        }],
        loads: vec![NodalLoad {
            node_index: 7,
            force_n: [10.0, 0.0, 0.0],
        }],
    };
    let err = run_calculix(&case, "arc_definitely_missing_ccx_binary_xyz");
    assert!(matches!(
        err,
        Err(SimError::BackendUnavailable { backend: "calculix", .. })
    ));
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

#[test]
fn parse_frd_handles_fortran_d_exponents_and_tight_negatives() {
    let mesh_res = TetMesh3D::make_box_tet_mesh(0.01, 0.01, 0.01, 1, 1, 1);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };
    let case = StaticFeaCase {
        name: "frd_d_exp".to_owned(),
        mesh,
        material: c45_steel(),
        fixed: vec![],
        loads: vec![],
    };
    let frd = concat!(
        " -4  DISP        4    1\n",
        " -1         1 3.00000D-04-4.00000d-04 0.00000D+00\n",
        " -3\n",
        " -4  STRESS      6    1\n",
        " -1         1 1.00000D+08-2.00000d+07 0.00000D+00 0.00000D+00 0.00000D+00 0.00000D+00\n",
        " -3\n9999\n"
    );
    let rep_res = parse_calculix_frd(frd, &case);
    assert!(rep_res.is_ok());
    let Ok(rep) = rep_res else { return };
    assert!((rep.max_deflection_m - 5.0e-4).abs() < 1e-10);
    let expected = von_mises_stress(1.0e8, -2.0e7, 0.0, 0.0, 0.0, 0.0);
    assert!((rep.peak_von_mises_pa - expected).abs() < 1.0);
}

#[test]
fn parse_frd_avoids_overflow_on_large_displacement_magnitude() {
    let mesh_res = TetMesh3D::make_box_tet_mesh(0.01, 0.01, 0.01, 1, 1, 1);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };
    let case = StaticFeaCase {
        name: "frd_hypot".to_owned(),
        mesh,
        material: c45_steel(),
        fixed: vec![],
        loads: vec![],
    };
    let frd = concat!(
        " -4  DISP        4    1\n",
        " -1         1 3.00000E+200 4.00000E+200 0.00000E+00\n",
        " -3\n",
        " -4  STRESS      6    1\n",
        " -1         1 0.0 0.0 0.0 0.0 0.0 0.0\n",
        " -3\n9999\n"
    );
    let rep_res = parse_calculix_frd(frd, &case);
    assert!(rep_res.is_ok());
    let Ok(rep) = rep_res else { return };
    assert!(rep.max_deflection_m.is_finite());
    assert!((rep.max_deflection_m - 5.0e200).abs() / 5.0e200 < 1e-12);
}

#[cfg(unix)]
fn write_stub_ccx(tag: &str, frd_body: &str, dat_body: Option<&str>) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = std::env::temp_dir().join(format!("arc-stub-ccx-{}-{tag}", std::process::id()));
    let _rm = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let script_path = dir.join("fake_ccx.sh");
    let mut script = format!("#!/bin/sh\ncat <<'FRD_EOF' > job.frd\n{frd_body}\nFRD_EOF\n");
    if let Some(dat) = dat_body {
        script.push_str(&format!("cat <<'DAT_EOF' > job.dat\n{dat}\nDAT_EOF\n"));
    }
    assert!(std::fs::write(&script_path, script).is_ok());
    let perms = std::fs::Permissions::from_mode(0o755);
    assert!(std::fs::set_permissions(&script_path, perms).is_ok());
    script_path
}

#[cfg(unix)]
#[test]
fn run_calculix_enforces_equilibrium_certificate_gate() {
    let mesh_res = TetMesh3D::make_box_tet_mesh(0.01, 0.01, 0.01, 1, 1, 1);
    assert!(mesh_res.is_ok());
    let Ok(mesh) = mesh_res else { return };
    let case = StaticFeaCase {
        name: "gate_check".to_owned(),
        mesh,
        material: c45_steel(),
        fixed: vec![
            FixedConstraint {
                node_index: 0,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            },
            FixedConstraint {
                node_index: 1,
                fix_x: true,
                fix_y: true,
                fix_z: true,
            },
        ],
        loads: vec![NodalLoad {
            node_index: 7,
            force_n: [0.0, 4756.0, -1731.0],
        }],
    };
    let frd = concat!(
        " -4  DISP        4    1\n",
        " -1         1 0.00000E+00 0.00000E+00 0.00000E+00\n",
        " -1         8 1.00000E-05 2.00000E-05 0.00000E+00\n",
        " -3\n",
        " -4  STRESS      6    1\n",
        " -1         1 7.83400E+07 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00\n",
        " -3\n9999\n"
    );

    let dat_ok = concat!(
        " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
        "\n",
        "        0.000000E+00 -4.7560001E+03  1.731000E+03\n",
    );
    let ok_cmd = write_stub_ccx("ok", frd, Some(dat_ok));
    let ok_res = run_calculix(&case, &ok_cmd.to_string_lossy());
    if let Some(parent) = ok_cmd.parent() {
        let _rm = std::fs::remove_dir_all(parent);
    }
    assert!(ok_res.is_ok(), "expected balanced run to pass: {ok_res:?}");

    let dat_bad_force = concat!(
        " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
        "\n",
        "        0.000000E+00 -4.200000E+03  1.731000E+03\n",
    );
    let bad_f_cmd = write_stub_ccx("bad_force", frd, Some(dat_bad_force));
    let bad_f_res = run_calculix(&case, &bad_f_cmd.to_string_lossy());
    if let Some(parent) = bad_f_cmd.parent() {
        let _rm = std::fs::remove_dir_all(parent);
    }
    assert!(matches!(
        bad_f_res,
        Err(SimError::InvalidOutput { backend: "calculix", .. })
    ));

    let missing_dat_cmd = write_stub_ccx("no_dat", frd, None);
    let missing_dat_res = run_calculix(&case, &missing_dat_cmd.to_string_lossy());
    if let Some(parent) = missing_dat_cmd.parent() {
        let _rm = std::fs::remove_dir_all(parent);
    }
    assert!(matches!(
        missing_dat_res,
        Err(SimError::InvalidOutput { backend: "calculix", .. })
    ));

    let dat_bad_moment = concat!(
        " forces (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
        "\n",
        "         1  0.000000E+00 -4.756000E+03  1.731000E+03\n",
        "\n",
        " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
        "\n",
        "        0.000000E+00 -4.756000E+03  1.731000E+03\n",
    );
    let bad_m_cmd = write_stub_ccx("bad_moment", frd, Some(dat_bad_moment));
    let bad_m_res = run_calculix(&case, &bad_m_cmd.to_string_lossy());
    if let Some(parent) = bad_m_cmd.parent() {
        let _rm = std::fs::remove_dir_all(parent);
    }
    assert!(matches!(
        bad_m_res,
        Err(SimError::InvalidOutput { backend: "calculix", .. })
    ));
}

#[test]
fn public_cert_dat_and_modified_mohr_ground_truth_vectors() {
    let dat = concat!(
        " total force (fx,fy,fz) for set BRG_A and time  0.1000000E+01\n\n",
        "        0.000000E+00 -2.673140E+03  9.712900E+02\n",
        " total force (fx,fy,fz) for set BRG_B and time  0.1000000E+01\n\n",
        "        0.000000E+00 -2.082860E+03  7.597500E+02\n",
        " total force (fx,fy,fz) for set SPIN_FIX and time  0.1000000E+01\n\n",
        "        0.000000E+00  0.000000E+00 -3.990000E-02\n",
    );
    let totals_res = parse_calculix_dat_rf_totals(dat);
    assert!(totals_res.is_ok());
    let Ok(totals) = totals_res else { return };
    let rf_sum = sum_rf_totals(&totals);
    let f_ext = [0.0, 4756.0, -1731.0];
    let m_ext = [0.9, 433_478.71, 1_191_027.45];
    let rm_sum = [-0.9, -433_478.71, -1_191_027.49];
    let cert_res = ResidualCert::certify_static(rf_sum, f_ext, Some(rm_sum), Some(m_ext));
    assert!(cert_res.is_ok());
    let Ok(cert) = cert_res else { return };
    assert!(cert.sealed_ok && cert.force_residual < 1e-7);

    let p_res = principal_stresses(25.99, 0.0, -95.68, 0.0, 0.0, 0.0);
    assert!(p_res.is_ok());
    let Ok([s1, s2, s3]) = p_res else { return };
    assert!((s1 - 25.99).abs() < 1e-9 && s2.abs() < 1e-9 && (s3 + 95.68).abs() < 1e-9);
    let sf_t = modified_mohr_safety_factor(s1, 0.0, 150.0, 600.0);
    assert!(sf_t.is_ok());
    let Ok(sf) = sf_t else { return };
    assert!((sf - 5.771_450_557_9).abs() < 1e-4);

    let comp = assess_brittle_stress([0.0, 0.0, -95.68, 0.0, 0.0, 0.0], 150.0, 600.0);
    assert!(comp.is_ok());
    let Ok(c) = comp else { return };
    assert!((c.safety_factor - 600.0 / 95.68).abs() < 1e-9);
}
