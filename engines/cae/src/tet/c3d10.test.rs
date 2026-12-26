use super::super::mesh::{
    apply_face_traction_on_plane, fix_plane, generate_box, norm3, select_nodes_on_plane,
};
use super::super::solve::solve_linear_static;
use super::super::{
    DirichletBc, DofAxis, HexSplitMode, LoadCase, NodalLoad, SolidMaterial, SolverConfig, TetError,
    TetMesh,
};
use super::{
    C3D10_GAUSS_WEIGHT, c3d10_gauss_points, c3d10_shape_and_nat_grads, c3d10_stiffness,
    export_calculix_inp, physical_grads_and_det, solve_c3d10, upgrade_tet4_to_c3d10,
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

fn close(actual: f64, expected: f64, rel_tol: f64, label: &str) -> TestRes {
    let scale = expected.abs().max(1.0);
    let err = (actual - expected).abs();
    check!(
        err <= rel_tol * scale,
        format!("{label}: got {actual}, expected {expected}, err {err}")
    );
    Ok(())
}

fn fixed_face_bcs(nodes: &[[f64; 3]], x_val: f64) -> Vec<DirichletBc> {
    nodes
        .iter()
        .enumerate()
        .filter(|&(_, &[x, _, _])| (x - x_val).abs() <= 1.0e-9)
        .flat_map(|(node, _)| {
            [DofAxis::X, DofAxis::Y, DofAxis::Z].map(|dof| DirichletBc {
                node,
                dof,
                value: 0.0,
            })
        })
        .collect()
}

fn reference_dense_stiffness(
    pts: [[f64; 3]; 10],
    mat: SolidMaterial,
) -> Result<[[f64; 30]; 30], TetError> {
    let d = mat.elasticity_matrix_6x6();
    let mut ke = [[0.0_f64; 30]; 30];
    for l in c3d10_gauss_points() {
        let (_, dn) = c3d10_shape_and_nat_grads(l);
        let (det, g) = physical_grads_and_det(&pts, &dn, 0)?;
        let dv = C3D10_GAUSS_WEIGHT * det;
        let mut b = [[0.0_f64; 30]; 6];
        for (a, &[bx, by, bz]) in g.iter().enumerate() {
            let c = 3 * a;
            let entries = [
                (0, c, bx),
                (1, c + 1, by),
                (2, c + 2, bz),
                (3, c, by),
                (3, c + 1, bx),
                (4, c + 1, bz),
                (4, c + 2, by),
                (5, c, bz),
                (5, c + 2, bx),
            ];
            for (row, col, val) in entries {
                if let Some(cell) = b.get_mut(row).and_then(|r| r.get_mut(col)) {
                    *cell = val;
                }
            }
        }
        let mut db = [[0.0_f64; 30]; 6];
        for (i, d_row) in d.iter().enumerate() {
            for j in 0..30 {
                let sum: f64 = d_row
                    .iter()
                    .enumerate()
                    .map(|(k, &dik)| dik * b.get(k).and_then(|r| r.get(j)).copied().unwrap_or(0.0))
                    .sum();
                if let Some(cell) = db.get_mut(i).and_then(|r| r.get_mut(j)) {
                    *cell = sum;
                }
            }
        }
        for (i, ke_row) in ke.iter_mut().enumerate() {
            for (j, cell) in ke_row.iter_mut().enumerate() {
                let sum: f64 = (0..6)
                    .map(|k| {
                        b.get(k).and_then(|r| r.get(i)).copied().unwrap_or(0.0)
                            * db.get(k).and_then(|r| r.get(j)).copied().unwrap_or(0.0)
                    })
                    .sum();
                *cell += dv * sum;
            }
        }
    }
    Ok(ke)
}

fn mat_vec_30(k: &[[f64; 30]; 30], u: &[f64; 30]) -> [f64; 30] {
    let mut y = [0.0_f64; 30];
    for (row, out) in k.iter().zip(&mut y) {
        *out = row.iter().zip(u).map(|(&a, &b)| a * b).sum();
    }
    y
}

fn norm30(v: &[f64; 30]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
fn frob30(k: &[[f64; 30]; 30]) -> f64 {
    k.iter()
        .flat_map(|r| r.iter())
        .map(|x| x * x)
        .sum::<f64>()
        .sqrt()
}

fn sample_curved_pts() -> [[f64; 3]; 10] {
    let (p0, p1, p2, p3) = (
        [0.1, -0.2, 0.05],
        [1.3, 0.0, 0.1],
        [0.2, 1.1, -0.1],
        [0.3, 0.25, 1.2],
    );
    let mid = |a: [f64; 3], b: [f64; 3], d: [f64; 3]| {
        [
            0.5 * (a[0] + b[0]) + d[0],
            0.5 * (a[1] + b[1]) + d[1],
            0.5 * (a[2] + b[2]) + d[2],
        ]
    };
    [
        p0,
        p1,
        p2,
        p3,
        mid(p0, p1, [0.01, 0.02, -0.01]),
        mid(p1, p2, [-0.015, 0.01, 0.02]),
        mid(p2, p0, [0.02, -0.01, 0.015]),
        mid(p0, p3, [-0.01, 0.015, 0.01]),
        mid(p1, p3, [0.015, -0.02, 0.005]),
        mid(p2, p3, [0.005, 0.01, -0.015]),
    ]
}

#[test]
fn upgrade_deduplicates_edges_and_preserves_calculix_order() -> TestRes {
    let tet4 = generate_box([2.0, 1.0, 0.5], [2, 2, 1], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let c3d10 = upgrade_tet4_to_c3d10(&tet4).map_err(|e| e.to_string())?;
    check!(
        c3d10.element_count() == tet4.element_count(),
        "element count mismatch"
    );
    check!(
        c3d10.node_count() == tet4.node_count() + c3d10.edges.len(),
        "node count mismatch"
    );
    check!(
        c3d10.dof_count() == c3d10.node_count() * 3,
        "dof count mismatch"
    );
    let emap = [
        (0usize, 1usize, 4usize),
        (1, 2, 5),
        (2, 0, 6),
        (0, 3, 7),
        (1, 3, 8),
        (2, 3, 9),
    ];
    for (ei, el) in c3d10.elements.iter().enumerate() {
        for (i0, i1, slot) in emap {
            let (v0, v1, vm) = (
                el.get(i0).copied().unwrap_or(0),
                el.get(i1).copied().unwrap_or(0),
                el.get(slot).copied().unwrap_or(0),
            );
            check!(
                c3d10.find_midside(v0, v1) == Some(vm),
                format!("elem {ei} slot {slot} midside mismatch")
            );
            let (p0, p1, pm) = (
                c3d10.nodes.get(v0).copied().ok_or("v0")?,
                c3d10.nodes.get(v1).copied().ok_or("v1")?,
                c3d10.nodes.get(vm).copied().ok_or("vm")?,
            );
            for ax in 0..3 {
                close(pm[ax], 0.5 * (p0[ax] + p1[ax]), 1.0e-14, "midside coord")?;
            }
        }
    }
    Ok(())
}

#[test]
fn stiffness_symmetry_rigid_modes_and_dense_equivalence() -> TestRes {
    let mat = SolidMaterial::steel_a36();
    let pts = sample_curved_pts();
    let ke = c3d10_stiffness(pts, mat, 0).map_err(|e| e.to_string())?;
    let ke_ref = reference_dense_stiffness(pts, mat).map_err(|e| e.to_string())?;
    let scale = frob30(&ke);
    check!(
        scale.is_finite() && scale > 0.0,
        "stiffness norm must be positive"
    );
    let (mut max_sym, mut max_ref) = (0.0_f64, 0.0_f64);
    for i in 0..30 {
        for j in 0..30 {
            let a = ke.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
            let b = ke.get(j).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
            let r = ke_ref
                .get(i)
                .and_then(|row| row.get(j))
                .copied()
                .unwrap_or(0.0);
            max_sym = max_sym.max((a - b).abs());
            max_ref = max_ref.max((a - r).abs());
        }
    }
    check!(
        max_sym / scale < 1.0e-12,
        format!("symmetry err {}", max_sym / scale)
    );
    check!(
        max_ref / scale < 1.0e-12,
        format!("dense ref err {}", max_ref / scale)
    );

    for mi in 0..6usize {
        let mut u = [0.0_f64; 30];
        for (ni, &[x, y, z]) in pts.iter().enumerate() {
            let disp = match mi {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                2 => [0.0, 0.0, 1.0],
                3 => [0.0, -z, y],
                4 => [z, 0.0, -x],
                _ => [-y, x, 0.0],
            };
            if let Some([u0, u1, u2]) = u.get_mut(3 * ni..3 * ni + 3) {
                *u0 = disp[0];
                *u1 = disp[1];
                *u2 = disp[2];
            }
        }
        let ku = mat_vec_30(&ke, &u);
        let rel = norm30(&ku) / (scale * norm30(&u));
        check!(rel < 1.0e-10, format!("rigid mode {mi} rel {rel}"));
    }
    let mut stretch = [0.0_f64; 30];
    for (ni, &[x, _, _]) in pts.iter().enumerate() {
        if let Some(u0) = stretch.get_mut(3 * ni) {
            *u0 = 0.01 * x;
        }
    }
    let energy: f64 = stretch
        .iter()
        .zip(mat_vec_30(&ke, &stretch))
        .map(|(&a, b)| a * b)
        .sum();
    check!(energy > 0.0, "positive strain energy expected");
    Ok(())
}

#[test]
fn uniaxial_tension_patch_test() -> TestRes {
    let (lx, ly, lz, sigma) = (2.0, 0.5, 0.4, 100.0e6);
    let tet4 =
        generate_box([lx, ly, lz], [2, 1, 1], HexSplitMode::FiveTet).map_err(|e| e.to_string())?;
    let mesh = upgrade_tet4_to_c3d10(&tet4).map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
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
    let tractions = apply_face_traction_on_plane(&tet4, DofAxis::X, lx, 1.0e-9, [sigma, 0.0, 0.0]);
    let loads = LoadCase {
        fixed,
        nodal_loads: Vec::new(),
        tractions,
        gravity: [0.0; 3],
    };
    let sol =
        solve_c3d10(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    check!(
        sol.converged && sol.equilibrium_rel_err < 1.0e-10 && sol.energy_rel_err < 1.0e-10,
        "patch convergence/balance"
    );
    for (&[x, y, z], &[ux, uy, uz]) in mesh.nodes.iter().zip(&sol.displacements) {
        check!(
            (ux - eps_x * x).abs() < 1.0e-10
                && (uy - eps_yz * y).abs() < 1.0e-10
                && (uz - eps_yz * z).abs() < 1.0e-10,
            "patch disp"
        );
    }
    for s in &sol.element_stress {
        check!(
            (s.xx - sigma).abs() / sigma < 1.0e-10
                && s.yy.abs() / sigma < 1.0e-10
                && s.zz.abs() / sigma < 1.0e-10,
            "patch normal stress"
        );
        check!(
            s.xy.abs() / sigma < 1.0e-10
                && s.yz.abs() / sigma < 1.0e-10
                && s.zx.abs() / sigma < 1.0e-10,
            "patch shear stress"
        );
    }
    for &vm in &sol.nodal_vm_pa {
        check!((vm - sigma).abs() / sigma < 1.0e-10, "patch nodal vm");
    }
    close(
        sol.min_safety_factor,
        mat.yield_strength_pa / sigma,
        1.0e-9,
        "fos",
    )
}

#[test]
fn cantilever_bending_eliminates_tet4_shear_locking() -> TestRes {
    let (length, height, width, total_load) = (1.0_f64, 0.1_f64, 0.1_f64, -10_000.0_f64);
    let tet4 = generate_box([length, height, width], [8, 2, 2], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let c3d10 = upgrade_tet4_to_c3d10(&tet4).map_err(|e| e.to_string())?;
    let mat = SolidMaterial::steel_a36();
    let (_, mu) = mat.lame_constants();
    let (inertia, area) = (width * height.powi(3) / 12.0, width * height);
    let kappa = 10.0 * (1.0 + mat.poisson_ratio) / (12.0 + 11.0 * mat.poisson_ratio);
    let w_timoshenko = total_load.abs() * length.powi(3) / (3.0 * mat.youngs_modulus_pa * inertia)
        + total_load.abs() * length / (kappa * mu * area);
    let tractions = apply_face_traction_on_plane(
        &tet4,
        DofAxis::X,
        length,
        1.0e-9,
        [0.0, total_load / area, 0.0],
    );
    let tet4_loads = LoadCase {
        fixed: fix_plane(&tet4, DofAxis::X, 0.0, 1.0e-9),
        nodal_loads: Vec::new(),
        tractions: tractions.clone(),
        gravity: [0.0; 3],
    };
    let tet4_sol = solve_linear_static(&tet4, mat, &tet4_loads, SolverConfig::default())
        .map_err(|e| e.to_string())?;
    let w_tet4 = (select_nodes_on_plane(&tet4, DofAxis::X, length, 1.0e-9)
        .into_iter()
        .filter_map(|ni| tet4_sol.displacements.get(ni).map(|d| d[1]))
        .sum::<f64>()
        / 9.0)
        .abs();

    let c3d10_loads = LoadCase {
        fixed: fixed_face_bcs(&c3d10.nodes, 0.0),
        nodal_loads: Vec::new(),
        tractions,
        gravity: [0.0; 3],
    };
    let c3d10_sol = solve_c3d10(&c3d10, mat, &c3d10_loads, SolverConfig::default())
        .map_err(|e| e.to_string())?;
    check!(
        c3d10_sol.converged
            && c3d10_sol.equilibrium_rel_err < 1.0e-8
            && c3d10_sol.energy_rel_err < 1.0e-8,
        "c3d10 balance"
    );
    let (mut tip_sum, mut tip_cnt) = (0.0_f64, 0.0_f64);
    for (&[x, _, _], d) in c3d10.nodes.iter().zip(&c3d10_sol.displacements) {
        if (x - length).abs() <= 1.0e-9 {
            tip_sum += d[1];
            tip_cnt += 1.0;
        }
    }
    let w_c3d10 = (tip_sum / tip_cnt).abs();
    let (err_c3d10, err_tet4) = (
        (w_c3d10 - w_timoshenko).abs() / w_timoshenko,
        (w_tet4 - w_timoshenko).abs() / w_timoshenko,
    );
    check!(
        err_c3d10 < 0.03,
        format!("C3D10 {w_c3d10} vs {w_timoshenko} (err {err_c3d10})")
    );
    check!(
        err_c3d10 < err_tet4,
        format!("C3D10 err {err_c3d10} vs locked TET4 err {err_tet4}")
    );

    let x_mid = 0.5 * length;
    let sigma_expected = total_load.abs() * (length - x_mid) * (0.5 * height) / inertia;
    let (mut fsum, mut fcnt) = (0.0_f64, 0.0_f64);
    for (&[x, y, _], s) in c3d10.nodes.iter().zip(&c3d10_sol.nodal_stress) {
        if (x - x_mid).abs() <= 1.0e-9 && (y - height).abs() <= 1.0e-9 {
            fsum += s.xx.abs();
            fcnt += 1.0;
        }
    }
    let stress_err = (fsum / fcnt - sigma_expected).abs() / sigma_expected;
    check!(
        stress_err < 0.03,
        format!(
            "fiber stress {} vs {sigma_expected} (err {stress_err})",
            fsum / fcnt
        )
    );
    Ok(())
}

#[test]
fn gravity_and_calculix_inp_export_valid() -> TestRes {
    let tet4 = generate_box([0.5, 0.2, 0.2], [2, 1, 1], HexSplitMode::FiveTet)
        .map_err(|e| e.to_string())?;
    let mesh = upgrade_tet4_to_c3d10(&tet4).map_err(|e| e.to_string())?;
    let mat = SolidMaterial::aluminum_6061_t6();
    let loads = LoadCase {
        fixed: fixed_face_bcs(&mesh.nodes, 0.0),
        nodal_loads: vec![NodalLoad {
            node: mesh.node_count() - 1,
            force: [0.0, -500.0, 0.0],
        }],
        tractions: Vec::new(),
        gravity: [0.0, -9.81, 0.0],
    };
    let sol =
        solve_c3d10(&mesh, mat, &loads, SolverConfig::default()).map_err(|e| e.to_string())?;
    let fy = -500.0 - mat.density_kg_m3 * (0.5 * 0.2 * 0.2) * 9.81;
    close(sol.total_applied_force[1], fy, 1.0e-10, "applied fy")?;
    close(sol.total_reaction_force[1], -fy, 1.0e-9, "reaction fy")?;
    check!(
        sol.min_safety_factor.is_finite()
            && sol.min_safety_factor > 0.0
            && norm3([sol.max_displacement_m, 0.0, 0.0]) > 0.0,
        "fos/disp"
    );

    let inp =
        export_calculix_inp(&mesh, mat, &loads, "Cantilever Oracle").map_err(|e| e.to_string())?;
    for card in [
        "*HEADING",
        "*NODE",
        "*ELEMENT, TYPE=C3D10, ELSET=EALL",
        "*MATERIAL, NAME=MAT1",
        "*ELASTIC",
        "*SOLID SECTION, ELSET=EALL, MATERIAL=MAT1",
        "*NSET, NSET=FIX",
        "*STEP",
        "*STATIC",
        "*BOUNDARY",
        "*CLOAD",
        "*NODE FILE",
        "*EL FILE",
        "*END STEP",
    ] {
        check!(inp.contains(card), format!("missing card {card}"));
    }
    let (mut sec, mut nn, mut ne, mut nc) = ("", 0usize, 0usize, 0usize);
    for line in inp.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with('*') {
            sec = line;
            continue;
        }
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        match sec {
            "*NODE" => {
                check!(parts.len() == 4, "NODE fields");
                nn += 1;
                check!(
                    parts
                        .first()
                        .ok_or("nid")?
                        .parse::<usize>()
                        .map_err(|_err| "nid")?
                        == nn,
                    "NODE id"
                );
            }
            "*ELEMENT, TYPE=C3D10, ELSET=EALL" => {
                check!(parts.len() == 11, "C3D10 fields");
                ne += 1;
                check!(
                    parts
                        .first()
                        .ok_or("eid")?
                        .parse::<usize>()
                        .map_err(|_err| "eid")?
                        == ne,
                    "ELEM id"
                );
                for s in parts.iter().skip(1) {
                    let nid: usize = s.parse().map_err(|_err| "enid")?;
                    check!(nid >= 1 && nid <= mesh.node_count(), "elem nid range");
                }
            }
            "*BOUNDARY" | "*CLOAD" => {
                let nid: usize = parts
                    .first()
                    .ok_or("bnid")?
                    .parse()
                    .map_err(|_err| "bnid")?;
                let dof: usize = parts.get(1).ok_or("bdof")?.parse().map_err(|_err| "bdof")?;
                check!(
                    nid >= 1 && nid <= mesh.node_count() && (1..=3).contains(&dof),
                    "bc/load range"
                );
                if sec == "*CLOAD" {
                    nc += 1;
                }
            }
            "*NSET, NSET=FIX" => check!(parts.len() <= 8, "NSET line width"),
            _ => {}
        }
    }
    check!(
        nn == mesh.node_count() && ne == mesh.element_count() && nc > 0,
        "exported counts"
    );
    Ok(())
}

#[test]
fn rejects_empty_degenerate_and_unconstrained() -> TestRes {
    check!(
        upgrade_tet4_to_c3d10(&TetMesh {
            nodes: Vec::new(),
            elements: Vec::new()
        }) == Err(TetError::EmptyMesh),
        "empty"
    );
    let mut inv =
        generate_box([1.0; 3], [1; 3], HexSplitMode::FiveTet).map_err(|e| e.to_string())?;
    if let Some(el) = inv.elements.first_mut() {
        el.swap(2, 3);
    }
    check!(
        matches!(
            upgrade_tet4_to_c3d10(&inv),
            Err(TetError::DegenerateElement { .. })
        ),
        "inverted"
    );
    let ok = upgrade_tet4_to_c3d10(
        &generate_box([1.0; 3], [1; 3], HexSplitMode::FiveTet).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    check!(
        solve_c3d10(
            &ok,
            SolidMaterial::steel_a36(),
            &LoadCase::default(),
            SolverConfig::default()
        ) == Err(TetError::NoFixedDofs),
        "no BCs"
    );
    Ok(())
}
