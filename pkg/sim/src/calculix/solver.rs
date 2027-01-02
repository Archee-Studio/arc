use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::calculix::block_solver::{BlockCsr, solve_ssor_pcg};
use crate::calculix::c3d10_elem::LameParams;
use crate::calculix::cert::ResidualCert;
use crate::calculix::dat::{
    compute_reaction_moment, find_rf_total, parse_calculix_dat_rf_totals,
};
use crate::calculix::frd::parse_calculix_frd;
use crate::calculix::{
    StaticFeaCase, StaticFeaReport, emit_calculix_inp, finalize_report, von_mises_stress,
};
use crate::error::SimError;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TetKinematics {
    volume: f64,
    grads: [[f64; 3]; 4],
}

fn invert_3x3(m: [[f64; 3]; 3]) -> Result<(f64, [[f64; 3]; 3]), SimError> {
    let [[a00, a01, a02], [a10, a11, a12], [a20, a21, a22]] = m;
    let c00 = a11 * a22 - a12 * a21;
    let c01 = -(a10 * a22 - a12 * a20);
    let c02 = a10 * a21 - a11 * a20;
    let det = a00 * c00 + a01 * c01 + a02 * c02;
    if !det.is_finite() || det <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "mesh.tets",
            detail: format!("degenerate or inverted tetrahedron (det={det})"),
        });
    }
    let inv = 1.0 / det;
    let c10 = -(a01 * a22 - a02 * a21);
    let c11 = a00 * a22 - a02 * a20;
    let c12 = -(a00 * a21 - a01 * a20);
    let c20 = a01 * a12 - a02 * a11;
    let c21 = -(a00 * a12 - a02 * a10);
    let c22 = a00 * a11 - a01 * a10;
    Ok((
        det,
        [
            [c00 * inv, c10 * inv, c20 * inv],
            [c01 * inv, c11 * inv, c21 * inv],
            [c02 * inv, c12 * inv, c22 * inv],
        ],
    ))
}

fn tet_kinematics(nodes: &[[f64; 3]], [i0, i1, i2, i3]: [usize; 4]) -> Result<TetKinematics, SimError> {
    let oob = || SimError::InvalidSpec {
        field: "mesh.tets",
        detail: "node index out of bounds".to_owned(),
    };
    let [x0, y0, z0] = *nodes.get(i0).ok_or_else(oob)?;
    let [x1, y1, z1] = *nodes.get(i1).ok_or_else(oob)?;
    let [x2, y2, z2] = *nodes.get(i2).ok_or_else(oob)?;
    let [x3, y3, z3] = *nodes.get(i3).ok_or_else(oob)?;
    let jac = [
        [x1 - x0, x2 - x0, x3 - x0],
        [y1 - y0, y2 - y0, y3 - y0],
        [z1 - z0, z2 - z0, z3 - z0],
    ];
    let (det, [g1, g2, g3]) = invert_3x3(jac)?;
    let g0 = [
        -(g1[0] + g2[0] + g3[0]),
        -(g1[1] + g2[1] + g3[1]),
        -(g1[2] + g2[2] + g3[2]),
    ];
    Ok(TetKinematics { volume: det / 6.0, grads: [g0, g1, g2, g3] })
}

pub fn solve_tet4_static(case: &StaticFeaCase) -> Result<StaticFeaReport, SimError> {
    case.validate()?;
    let n_nodes = case.mesh.nodes.len();
    let mut fixed = vec![[false; 3]; n_nodes];
    for c in &case.fixed {
        if let Some(slot) = fixed.get_mut(c.node_index) {
            slot[0] |= c.fix_x;
            slot[1] |= c.fix_y;
            slot[2] |= c.fix_z;
        }
    }
    let mut rhs = vec![[0.0_f64; 3]; n_nodes];
    for load in &case.loads {
        let fr = fixed.get(load.node_index).copied().unwrap_or([true; 3]);
        if let Some(dst) = rhs.get_mut(load.node_index) {
            for (d, (&fv, &is_fixed)) in load.force_n.iter().zip(fr.iter()).enumerate() {
                if !is_fixed
                    && let Some(cell) = dst.get_mut(d)
                {
                    *cell += fv;
                }
            }
        }
    }
    let lame = LameParams::new(case.material.youngs_modulus_pa, case.material.poisson_ratio);
    let mut k = BlockCsr::from_tets(n_nodes, &case.mesh.tets);
    let mut kinematics = Vec::with_capacity(case.mesh.tets.len());
    for &tet in &case.mesh.tets {
        let kin = tet_kinematics(&case.mesh.nodes, tet)?;
        for (i, (&ni, &gi)) in tet.iter().zip(kin.grads.iter()).enumerate() {
            for (&nj, &gj) in tet.iter().zip(kin.grads.iter()).skip(i) {
                let raw = lame.stiffness_block_3x3(gi, gj);
                let scaled = raw.map(|row| row.map(|v| v * kin.volume));
                k.add_block(&fixed, ni, nj, scaled);
            }
        }
        kinematics.push(kin);
    }
    k.apply_fixed_diag(&fixed);
    let node_displacements = solve_ssor_pcg(&k, &case.mesh.nodes, &fixed, &rhs, 1e-10, "c3d4")?;
    let mut max_deflection_m = 0.0_f64;
    for &[ux, uy, uz] in &node_displacements {
        let mag = (ux * ux + uy * uy + uz * uz).sqrt();
        if mag > max_deflection_m {
            max_deflection_m = mag;
        }
    }
    let mut tet_vm = Vec::with_capacity(case.mesh.tets.len());
    for (tet, kin) in case.mesh.tets.iter().zip(kinematics.iter()) {
        let mut strain = [0.0_f64; 6];
        for (&ni, &[bx, by, bz]) in tet.iter().zip(kin.grads.iter()) {
            let [ux, uy, uz] = node_displacements.get(ni).copied().unwrap_or([0.0; 3]);
            let inc = [
                bx * ux,
                by * uy,
                bz * uz,
                by * ux + bx * uy,
                bz * uy + by * uz,
                bz * ux + bx * uz,
            ];
            for (dst, &src) in strain.iter_mut().zip(inc.iter()) {
                *dst += src;
            }
        }
        let [sxx, syy, szz, sxy, syz, sxz] = lame.stress(strain);
        tet_vm.push(von_mises_stress(sxx, syy, szz, sxy, syz, sxz));
    }
    Ok(finalize_report(case, "arc-c3d4", node_displacements, tet_vm, 0.0, max_deflection_m))
}

pub fn solve_tet4_static_elements(
    case: &StaticFeaCase,
) -> Result<(StaticFeaReport, Vec<f64>), SimError> {
    let report = solve_tet4_static(case)?;
    let tet_vm_mpa: Vec<f64> = report.tet_von_mises_pa.iter().map(|&pa| pa * 1e-6).collect();
    Ok((report, tet_vm_mpa))
}

fn make_temp_dir() -> Result<PathBuf, SimError> {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("arc-ccx-{}-{seq}", std::process::id()));
    fs::create_dir_all(&dir)
        .map_err(|e| SimError::SubprocessIo { backend: "calculix", detail: e.to_string() })?;
    Ok(dir)
}

pub fn run_calculix(case: &StaticFeaCase, ccx_cmd: &str) -> Result<StaticFeaReport, SimError> {
    let inp = emit_calculix_inp(case)?;
    if ccx_cmd.trim().is_empty() || ccx_cmd.contains('\0') {
        return Err(SimError::InvalidSpec {
            field: "ccx_cmd",
            detail: "must be a non-empty executable path without NUL bytes".to_owned(),
        });
    }
    let dir = make_temp_dir()?;
    if let Err(e) = fs::write(dir.join("job.inp"), inp.as_bytes()) {
        let _rm = fs::remove_dir_all(&dir);
        return Err(SimError::SubprocessIo { backend: "calculix", detail: e.to_string() });
    }
    let out = match Command::new(ccx_cmd)
        .args(["-i", "job"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            let _rm = fs::remove_dir_all(&dir);
            return if e.kind() == ErrorKind::NotFound {
                Err(SimError::BackendUnavailable {
                    backend: "calculix",
                    hint: format!("'{ccx_cmd}' not found; install ccx or use solve_tet4_static"),
                })
            } else {
                Err(SimError::SubprocessIo { backend: "calculix", detail: e.to_string() })
            };
        }
    };
    if !out.status.success() {
        let _rm = fs::remove_dir_all(&dir);
        return Err(SimError::SubprocessFailed {
            backend: "calculix",
            exit_code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let frd_res = fs::read_to_string(dir.join("job.frd"));
    let dat_res = fs::read_to_string(dir.join("job.dat"));
    let _rm = fs::remove_dir_all(&dir);
    let frd_text = frd_res.map_err(|e| SimError::InvalidOutput {
        backend: "calculix",
        detail: format!("failed to read job.frd: {e}"),
    })?;
    let report = parse_calculix_frd(&frd_text, case)?;
    let _cert = verify_calculix_equilibrium(case, dat_res)?;
    Ok(report)
}

fn verify_calculix_equilibrium(
    case: &StaticFeaCase,
    dat_res: Result<String, std::io::Error>,
) -> Result<ResidualCert, SimError> {
    let mut f_ext = [0.0_f64; 3];
    let mut m_ext = [0.0_f64; 3];
    for load in &case.loads {
        f_ext[0] += load.force_n[0];
        f_ext[1] += load.force_n[1];
        f_ext[2] += load.force_n[2];
        if let Some(&r) = case.mesh.nodes.get(load.node_index) {
            let f = load.force_n;
            m_ext[0] += r[1] * f[2] - r[2] * f[1];
            m_ext[1] += r[2] * f[0] - r[0] * f[2];
            m_ext[2] += r[0] * f[1] - r[1] * f[0];
        }
    }
    let has_bc = case.fixed.iter().any(|c| c.fix_x || c.fix_y || c.fix_z);
    if !has_bc {
        return ResidualCert::certify_static_force_only([0.0; 3], f_ext);
    }
    let dat_text = dat_res.map_err(|e| SimError::InvalidOutput {
        backend: "calculix",
        detail: format!("failed to read job.dat for reaction equilibrium check: {e}"),
    })?;
    let totals = parse_calculix_dat_rf_totals(&dat_text)?;
    let rf_entry = find_rf_total(&totals, "ARC_BC").ok_or_else(|| SimError::InvalidOutput {
        backend: "calculix",
        detail: "missing ARC_BC reaction force total in job.dat".to_owned(),
    })?;
    let rm_sum = compute_reaction_moment(rf_entry, &case.mesh.nodes)?;
    let m_ext_opt = rm_sum.map(|_rm| m_ext);
    ResidualCert::certify_static(rf_entry.total_n, f_ext, rm_sum, m_ext_opt)
}
