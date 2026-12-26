use super::{
    BoundaryFace, CauchyStress, ConstraintKind, DirichletBc, DofAxis, HexSplitMode, LoadCase,
    NodalLoad, SolidMaterial, SolverConfig, TetError, TetMesh, analyze_tet,
    apply_face_traction_on_plane, assemble_stiffness, compute_gci, detect_stress_spikes,
    element_stiffness_12x12, export_tet_vtu, extract_boundary_faces, fix_nodes, fix_plane,
    generate_annular_ring, generate_box, generate_clevis, generate_plate_with_hole,
    select_nodes_on_plane, signed_volume, solve_linear_static, validate_mesh,
    voxelize_surface_skin,
};

type TestRes = Result<(), String>;

macro_rules! check {
    ($cond:expr, $msg:expr) => {
        match $cond {
            true => {}
            false => return Err(($msg).into()),
        }
    };
}

fn check_close(actual: f64, expected: f64, rel_tol: f64, label: &str) -> TestRes {
    let scale = expected.abs().max(1.0);
    let err = (actual - expected).abs();
    check!(
        err <= rel_tol * scale,
        format!(
            "{label}: got {actual}, expected {expected} (err {err}, tol {})",
            rel_tol * scale
        )
    );
    Ok(())
}

fn uniaxial_case(mode: HexSplitMode) -> TestRes {
    let (lx, ly, lz) = (2.0, 0.5, 0.4);
    let mesh = generate_box([lx, ly, lz], [4, 2, 2], mode).map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let sigma = 100.0e6;
    let eps_x = sigma / mat.youngs_modulus_pa;
    let eps_yz = -mat.poisson_ratio * eps_x;
    let mut fixed = Vec::new();
    for (ni, &[x, y, z]) in mesh.nodes.iter().enumerate() {
        if x.abs() <= 1.0e-9 {
            fixed.push(DirichletBc {
                node: ni,
                dof: DofAxis::X,
                value: 0.0,
            });
        }
        if y.abs() <= 1.0e-9 {
            fixed.push(DirichletBc {
                node: ni,
                dof: DofAxis::Y,
                value: 0.0,
            });
        }
        if z.abs() <= 1.0e-9 {
            fixed.push(DirichletBc {
                node: ni,
                dof: DofAxis::Z,
                value: 0.0,
            });
        }
    }
    let tractions = apply_face_traction_on_plane(&mesh, DofAxis::X, lx, 1.0e-9, [sigma, 0.0, 0.0]);
    let loads = LoadCase {
        fixed,
        nodal_loads: Vec::new(),
        tractions,
        gravity: [0.0, 0.0, 0.0],
    };
    let analysis =
        analyze_tet(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    check!(
        analysis.solution.converged,
        "uniaxial solver did not converge"
    );
    check!(
        analysis.solution.equilibrium_rel_err < 1.0e-8,
        format!("equilibrium err {}", analysis.solution.equilibrium_rel_err)
    );
    check!(
        analysis.solution.energy_rel_err < 1.0e-8,
        format!("energy err {}", analysis.solution.energy_rel_err)
    );
    for (&[x, y, z], &[ux, uy, uz]) in mesh.nodes.iter().zip(&analysis.solution.displacements) {
        check_close(ux, eps_x * x, 1.0e-6, "ux")?;
        check_close(uy, eps_yz * y, 1.0e-6, "uy")?;
        check_close(uz, eps_yz * z, 1.0e-6, "uz")?;
    }
    for (ei, s) in analysis.stress.element_stress.iter().enumerate() {
        check!(
            (s.xx - sigma).abs() / sigma < 1.0e-6,
            format!("elem {ei} sxx {}", s.xx)
        );
        check!(
            s.yy.abs() / sigma < 1.0e-6,
            format!("elem {ei} syy {}", s.yy)
        );
        check!(
            s.zz.abs() / sigma < 1.0e-6,
            format!("elem {ei} szz {}", s.zz)
        );
        check!(
            s.xy.abs() / sigma < 1.0e-6,
            format!("elem {ei} txy {}", s.xy)
        );
        check!(
            s.yz.abs() / sigma < 1.0e-6,
            format!("elem {ei} tyz {}", s.yz)
        );
        check!(
            s.zx.abs() / sigma < 1.0e-6,
            format!("elem {ei} tzx {}", s.zx)
        );
    }
    for &vm in &analysis.stress.nodal_vm_pa {
        check!(
            (vm - sigma).abs() / sigma < 1.0e-6,
            format!("nodal vm {vm}")
        );
    }
    check!(
        analysis.stress.spike_flags.is_empty(),
        "uniform tension must not flag spikes"
    );
    Ok(())
}

#[test]
fn uniaxial_tension_exact_five_tet() -> TestRes {
    uniaxial_case(HexSplitMode::FiveTet)
}

#[test]
fn uniaxial_tension_exact_six_tet() -> TestRes {
    uniaxial_case(HexSplitMode::SixTet)
}

#[test]
fn cantilever_beam_vs_timoshenko_theory() -> TestRes {
    let (length, width, height) = (1.0, 0.1, 0.1);
    let mesh = generate_box([length, height, width], [24, 6, 4], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let total_load = -10_000.0;
    let area = width * height;
    let loads = LoadCase {
        fixed: fix_plane(&mesh, DofAxis::X, 0.0, 1.0e-9),
        nodal_loads: Vec::new(),
        tractions: apply_face_traction_on_plane(
            &mesh,
            DofAxis::X,
            length,
            1.0e-9,
            [0.0, total_load / area, 0.0],
        ),
        gravity: [0.0, 0.0, 0.0],
    };
    let analysis =
        analyze_tet(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    let inertia = width * height * height * height / 12.0;
    let (_, shear_mod) = mat.lame_constants();
    let kappa = 5.0 / 6.0;
    let timoshenko = total_load.abs() * length.powi(3) / (3.0 * mat.youngs_modulus_pa * inertia)
        + total_load.abs() * length / (kappa * shear_mod * area);

    let tip_nodes = select_nodes_on_plane(&mesh, DofAxis::X, length, 1.0e-9);
    let mut sum_uy = 0.0_f64;
    for &ni in &tip_nodes {
        if let Some(&[_, uy, _]) = analysis.solution.displacements.get(ni) {
            sum_uy += uy;
        }
    }
    let avg_tip_uy = sum_uy / f64::from(u32::try_from(tip_nodes.len()).unwrap_or(1));
    let ratio = avg_tip_uy.abs() / timoshenko;
    check!(
        (0.75..=1.05).contains(&ratio),
        format!("cantilever deflection ratio {ratio} (fea {avg_tip_uy}, timoshenko -{timoshenko})")
    );
    check!(avg_tip_uy < 0.0, "tip must deflect downward");
    let root_sigma_expected = total_load.abs() * length * (0.5 * height) / inertia;
    check!(
        analysis.stress.max_nodal_vm_pa > 0.7 * root_sigma_expected
            && analysis.stress.max_nodal_vm_pa < 1.5 * root_sigma_expected,
        format!(
            "cantilever peak vm {} vs expected bending {}",
            analysis.stress.max_nodal_vm_pa, root_sigma_expected
        )
    );
    check!(
        analysis.solution.equilibrium_rel_err < 1.0e-6,
        "cantilever equilibrium"
    );
    Ok(())
}

#[test]
fn plate_with_center_hole_stress_concentration() -> TestRes {
    let (length, width, thickness, hole_r) = (0.4, 0.2, 0.02, 0.025);
    let mesh = generate_plate_with_hole(
        length,
        width,
        thickness,
        hole_r,
        [28, 16, 2],
        HexSplitMode::FiveTet,
    )
    .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::aluminum_6061_t6();
    let sigma_nom = 50.0e6;
    let mut fixed = Vec::new();
    for (ni, &[x, y, z]) in mesh.nodes.iter().enumerate() {
        if (x + 0.5 * length).abs() <= 1.0e-9 {
            fixed.push(DirichletBc {
                node: ni,
                dof: DofAxis::X,
                value: 0.0,
            });
            if y.abs() <= 1.0e-2 && (z + 0.5 * thickness).abs() <= 1.0e-9 {
                fixed.push(DirichletBc {
                    node: ni,
                    dof: DofAxis::Y,
                    value: 0.0,
                });
                fixed.push(DirichletBc {
                    node: ni,
                    dof: DofAxis::Z,
                    value: 0.0,
                });
            }
        }
    }
    let tractions = apply_face_traction_on_plane(
        &mesh,
        DofAxis::X,
        0.5 * length,
        1.0e-9,
        [sigma_nom, 0.0, 0.0],
    );
    let loads = LoadCase {
        fixed,
        nodal_loads: Vec::new(),
        tractions,
        gravity: [0.0, 0.0, 0.0],
    };
    let analysis =
        analyze_tet(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    let kt = analysis.stress.max_nodal_vm_pa / sigma_nom;
    check!(kt > 2.0 && kt < 5.0, format!("plate hole Kt = {kt}"));
    let peak = mesh
        .nodes
        .get(analysis.stress.max_nodal_node)
        .copied()
        .ok_or_else(|| "missing peak node".to_owned())?;
    let peak_r = (peak[0] * peak[0] + peak[1] * peak[1]).sqrt();
    check!(
        peak_r < 2.5 * hole_r,
        format!("peak not near hole: r = {peak_r}")
    );
    let min_vm = analysis
        .stress
        .nodal_vm_pa
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    check!(
        analysis.stress.max_nodal_vm_pa > 3.0 * min_vm,
        format!(
            "insufficient Von Mises fringe variation: max {}, min {min_vm}",
            analysis.stress.max_nodal_vm_pa
        )
    );
    Ok(())
}

#[test]
fn dirichlet_neumann_gravity_equilibrium_and_energy() -> TestRes {
    let mesh = generate_box([0.8, 0.4, 0.3], [5, 3, 3], HexSplitMode::SixTet)
        .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let mut fixed = fix_plane(&mesh, DofAxis::X, 0.0, 1.0e-9);
    let end_nodes = select_nodes_on_plane(&mesh, DofAxis::X, 0.8, 1.0e-9);
    if let Some(&n_end) = end_nodes.first() {
        fixed.push(DirichletBc {
            node: n_end,
            dof: DofAxis::X,
            value: 1.0e-4,
        });
    }
    let tractions =
        apply_face_traction_on_plane(&mesh, DofAxis::Y, 0.4, 1.0e-9, [2.0e6, -3.0e6, 1.0e6]);
    let loads = LoadCase {
        fixed,
        nodal_loads: vec![NodalLoad {
            node: end_nodes.last().copied().unwrap_or(0),
            force: [500.0, -250.0, 100.0],
        }],
        tractions,
        gravity: [0.0, -9.81, 0.0],
    };
    let sol = solve_linear_static(&mesh, mat, &loads, SolverConfig::default())
        .map_err(|e| e.to_string())?;
    check!(
        sol.equilibrium_rel_err < 1.0e-6,
        format!("eq err {}", sol.equilibrium_rel_err)
    );
    check!(
        sol.energy_rel_err < 1.0e-6,
        format!("energy err {}", sol.energy_rel_err)
    );
    check!(sol.strain_energy > 0.0, "strain energy must be positive");
    Ok(())
}

#[test]
fn cardano_principal_stresses_and_von_mises_identity() -> TestRes {
    let tensors = [
        CauchyStress {
            xx: 120.0e6,
            yy: -35.0e6,
            zz: 40.0e6,
            xy: 25.0e6,
            yz: -15.0e6,
            zx: 18.0e6,
        },
        CauchyStress {
            xx: 50.0e6,
            yy: 50.0e6,
            zz: 50.0e6,
            xy: 0.0,
            yz: 0.0,
            zx: 0.0,
        },
        CauchyStress {
            xx: 0.0,
            yy: 0.0,
            zz: 0.0,
            xy: 80.0e6,
            yz: 0.0,
            zx: 0.0,
        },
        CauchyStress {
            xx: -90.0e6,
            yy: 20.0e6,
            zz: 20.0e6,
            xy: 0.0,
            yz: 0.0,
            zx: 0.0,
        },
    ];
    for s in tensors {
        let [s1, s2, s3] = s.principal_stresses();
        check!(s1 >= s2 && s2 >= s3, "principals not sorted descending");
        let tr = s.xx + s.yy + s.zz;
        check_close(s1 + s2 + s3, tr, 1.0e-11, "trace invariant")?;
        let det = s.xx * (s.yy * s.zz - s.yz * s.yz) - s.xy * (s.xy * s.zz - s.yz * s.zx)
            + s.zx * (s.xy * s.yz - s.yy * s.zx);
        let prod = s1 * s2 * s3;
        let det_scale = tr.abs().powi(3).max(s.von_mises().powi(3)).max(1.0);
        check!(
            (prod - det).abs() <= 1.0e-10 * det_scale,
            format!("det mismatch {prod} vs {det}")
        );
        let vm_p = (0.5 * ((s1 - s2).powi(2) + (s2 - s3).powi(2) + (s3 - s1).powi(2))).sqrt();
        let vm_direct = s.von_mises();
        let vm_scale = vm_direct.max(1.0);
        check!(
            (vm_p - vm_direct).abs() <= 1.0e-11 * vm_scale,
            format!("vm mismatch {vm_p} vs {vm_direct}")
        );
    }
    Ok(())
}

fn triangulated_unit_cube() -> Vec<[[f64; 3]; 3]> {
    let v = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let idx = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    idx.iter().map(|&[a, b, c]| [v[a], v[b], v[c]]).collect()
}

#[test]
fn mesh_generators_voxelizer_and_quality_validator() -> TestRes {
    let b5 = generate_box([2.0, 3.0, 4.0], [3, 4, 2], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let q5 = validate_mesh(&b5).map_err(|e| e.to_string())?;
    check_close(q5.total_volume, 24.0, 1.0e-12, "five-tet volume")?;
    check!(
        q5.min_radius_ratio > 0.2 && q5.inverted_count == 0,
        format!("five-tet quality {}", q5.min_radius_ratio)
    );
    let cube5 = generate_box([1.0, 1.0, 1.0], [2, 2, 2], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let qc5 = validate_mesh(&cube5).map_err(|e| e.to_string())?;
    check!(
        qc5.min_radius_ratio > 0.6 && qc5.inverted_count == 0,
        format!("cube five-tet quality {}", qc5.min_radius_ratio)
    );
    let bfaces: Vec<BoundaryFace> = extract_boundary_faces(&b5);
    let surface_area: f64 = bfaces.iter().map(|f| f.area).sum();
    check_close(
        surface_area,
        2.0 * (6.0 + 8.0 + 12.0),
        1.0e-12,
        "five-tet surface area",
    )?;

    let clevis = generate_clevis(0.3, 0.12, 0.04, 0.025, [12, 6, 2], HexSplitMode::SixTet)
        .map_err(|e| e.to_string())?;
    check!(
        validate_mesh(&clevis)
            .map_err(|e| e.to_string())?
            .total_volume
            > 0.0,
        "clevis volume"
    );

    let ring = generate_annular_ring(0.05, 0.1, 0.03, [10, 10, 2], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let rq = validate_mesh(&ring).map_err(|e| e.to_string())?;
    let exact_ring = std::f64::consts::PI * (0.1 * 0.1 - 0.05 * 0.05) * 0.03;
    check!(
        (rq.total_volume - exact_ring).abs() / exact_ring < 0.15,
        "annular ring volume"
    );

    let skin = voxelize_surface_skin(&triangulated_unit_cube(), [4, 4, 4], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    check_close(
        validate_mesh(&skin)
            .map_err(|e| e.to_string())?
            .total_volume,
        1.0,
        1.0e-12,
        "skin volume",
    )?;

    let mut bad = TetMesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        elements: vec![[0, 2, 1, 3]],
    };
    check!(
        signed_volume(
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0]
        ) < 0.0,
        "inverted volume sign"
    );
    check!(
        matches!(validate_mesh(&bad), Err(TetError::DegenerateElement { .. })),
        "validator must reject inverted tet"
    );
    bad.elements = vec![[0, 1, 2, 3]];
    check!(
        validate_mesh(&bad).is_ok(),
        "positively oriented tet should pass"
    );
    Ok(())
}

#[test]
fn single_node_spike_detector_and_gci() -> TestRes {
    let mesh = generate_box([1.0, 1.0, 1.0], [5, 5, 5], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let mid_nodes: Vec<usize> = mesh
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(ni, &[x, y, z])| {
            ((x - 1.0).abs() < 1.0e-9 && (y - 0.6).abs() < 0.15 && (z - 0.6).abs() < 0.15)
                .then_some(ni)
        })
        .collect();
    let pin = mid_nodes
        .first()
        .copied()
        .ok_or_else(|| "missing pin node".to_owned())?;
    let loads = LoadCase {
        fixed: fix_nodes(&select_nodes_on_plane(&mesh, DofAxis::X, 0.0, 1.0e-9)),
        nodal_loads: vec![NodalLoad {
            node: pin,
            force: [50_000.0, 0.0, 0.0],
        }],
        tractions: Vec::new(),
        gravity: [0.0, 0.0, 0.0],
    };
    let analysis =
        analyze_tet(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    let flags = detect_stress_spikes(&mesh, &analysis.stress.nodal_vm_pa, &loads, 2.0);
    check!(
        flags
            .iter()
            .any(|f| f.node == pin && f.constraint == ConstraintKind::Constrained),
        "single-node point load should trigger constrained spike flag"
    );

    let gci = compute_gci((0.4, 1.16), (0.2, 1.04), (0.1, 1.01), 2.0).map_err(|e| e.to_string())?;
    check_close(gci.observed_order, 2.0, 1.0e-6, "GCI observed order")?;
    check!(
        gci.converged,
        "synthetic 2nd-order sequence should converge"
    );
    check!(
        gci.gci_fine_pct < 2.0,
        format!("gci_fine_pct {}", gci.gci_fine_pct)
    );
    Ok(())
}

#[test]
fn vtu_xml_export_contains_tetra_and_fields() -> TestRes {
    let mesh = generate_box([1.0, 0.5, 0.5], [2, 2, 2], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let loads = LoadCase {
        fixed: fix_plane(&mesh, DofAxis::X, 0.0, 1.0e-9),
        nodal_loads: Vec::new(),
        tractions: apply_face_traction_on_plane(&mesh, DofAxis::X, 1.0, 1.0e-9, [10.0e6, 0.0, 0.0]),
        gravity: [0.0, 0.0, 0.0],
    };
    let analysis =
        analyze_tet(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    let xml = export_tet_vtu("tet_test", &mesh, &analysis).map_err(|e| e.to_string())?;
    check!(
        xml.contains("type=\"UnstructuredGrid\""),
        "missing UnstructuredGrid"
    );
    check!(
        xml.contains("Name=\"displacement\""),
        "missing displacement vector"
    );
    check!(
        xml.contains("Name=\"von_mises_pa\""),
        "missing von_mises_pa scalar"
    );
    check!(
        xml.contains("Name=\"stress_pa\""),
        "missing stress_pa tensor"
    );
    check!(xml.contains("Name=\"types\""), "missing cell types");
    check!(
        xml.contains("\n          10\n"),
        "missing VTK_TETRA type code 10"
    );
    check!(
        xml.contains(&format!("NumberOfPoints=\"{}\"", mesh.node_count())),
        "point count mismatch"
    );
    check!(
        xml.contains(&format!("NumberOfCells=\"{}\"", mesh.element_count())),
        "cell count mismatch"
    );
    Ok(())
}

#[test]
fn closed_form_element_stiffness_matches_dense_bt_d_b() -> TestRes {
    let pts = [
        [0.0, 0.0, 0.0],
        [1.2, 0.1, -0.05],
        [0.2, 0.9, 0.15],
        [0.1, 0.2, 1.1],
    ];
    let mat = SolidMaterial::steel_a36();
    let ke = element_stiffness_12x12(pts, mat, 0).map_err(|e| e.to_string())?;
    let (vol, grads) = super::solve::tet_grad_and_volume(pts, 0).map_err(|e| e.to_string())?;
    let d = mat.elasticity_matrix_6x6();
    let mut b = [[0.0_f64; 12]; 6];
    for (a, &[bx, by, bz]) in grads.iter().enumerate() {
        for (row, col, val) in [
            (0, 3 * a, bx),
            (1, 3 * a + 1, by),
            (2, 3 * a + 2, bz),
            (3, 3 * a, by),
            (3, 3 * a + 1, bx),
            (4, 3 * a + 1, bz),
            (4, 3 * a + 2, by),
            (5, 3 * a, bz),
            (5, 3 * a + 2, bx),
        ] {
            if let Some(r) = b.get_mut(row)
                && let Some(c) = r.get_mut(col)
            {
                *c = val;
            }
        }
    }
    let mut db = [[0.0_f64; 12]; 6];
    for (i, d_row) in d.iter().enumerate() {
        for j in 0..12 {
            let mut sum = 0.0_f64;
            for (k, &dik) in d_row.iter().enumerate() {
                sum += dik * b.get(k).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
            }
            if let Some(r) = db.get_mut(i)
                && let Some(c) = r.get_mut(j)
            {
                *c = sum;
            }
        }
    }
    let mut max_val = 0.0_f64;
    let mut max_err = 0.0_f64;
    for (i, ke_row) in ke.iter().enumerate() {
        for (j, &kij) in ke_row.iter().enumerate() {
            let mut dense = 0.0_f64;
            for k in 0..6 {
                let bki = b.get(k).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
                let dbkj = db.get(k).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
                dense += bki * dbkj;
            }
            dense *= vol;
            max_val = max_val.max(dense.abs());
            max_err = max_err.max((kij - dense).abs());
            let kji = ke.get(j).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
            check!((kij - kji).abs() <= 1.0e-12 * max_val.max(1.0), "symmetry");
        }
    }
    check!(
        max_err <= 1.0e-12 * max_val,
        format!("BtDB max rel err {}", max_err / max_val)
    );
    Ok(())
}

#[test]
fn zero_load_and_error_paths() -> TestRes {
    let mesh = generate_box([1.0, 1.0, 1.0], [1, 1, 1], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let loads = LoadCase {
        fixed: fix_plane(&mesh, DofAxis::X, 0.0, 1.0e-9),
        nodal_loads: Vec::new(),
        tractions: Vec::new(),
        gravity: [0.0, 0.0, 0.0],
    };
    let sol = solve_linear_static(&mesh, mat, &loads, SolverConfig::default())
        .map_err(|e| e.to_string())?;
    check!(
        sol.iterations == 0
            && sol
                .displacements
                .iter()
                .all(|&[x, y, z]| x.abs() + y.abs() + z.abs() == 0.0),
        "zero load"
    );

    check!(
        SolidMaterial::new(200.0e9, 0.5, 250.0e6, 7850.0).is_err(),
        "nu=0.5 rejected"
    );
    let no_bc = LoadCase::default();
    check!(
        matches!(
            solve_linear_static(&mesh, mat, &no_bc, SolverConfig::default()),
            Err(TetError::NoFixedDofs)
        ),
        "no fixed dofs"
    );
    let empty = TetMesh {
        nodes: Vec::new(),
        elements: Vec::new(),
    };
    check!(
        matches!(assemble_stiffness(&empty, mat), Err(TetError::EmptyMesh)),
        "empty mesh"
    );
    Ok(())
}
