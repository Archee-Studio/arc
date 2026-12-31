use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::calculix::{
    StaticFeaCase, StaticFeaReport, emit_calculix_inp, finalize_report, von_mises_stress,
};
use crate::calculix::cert::ResidualCert;
use crate::calculix::dat::{
    compute_reaction_moment, find_rf_total, parse_calculix_dat_rf_totals,
};
use crate::calculix::frd::parse_calculix_frd;
use crate::error::SimError;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct CsrMatrix {
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
    values: Vec<f64>,
    diag: Vec<f64>,
}

impl CsrMatrix {
    fn from_rows(rows: Vec<BTreeMap<usize, f64>>) -> Self {
        let n = rows.len();
        let mut row_ptr = Vec::with_capacity(n + 1);
        row_ptr.push(0);
        let (mut col_idx, mut values, mut diag) = (Vec::new(), Vec::new(), vec![0.0_f64; n]);
        for (ri, row) in rows.into_iter().enumerate() {
            for (ci, val) in row {
                if ri == ci
                    && let Some(d) = diag.get_mut(ri)
                {
                    *d = val;
                }
                col_idx.push(ci);
                values.push(val);
            }
            row_ptr.push(col_idx.len());
        }
        Self { row_ptr, col_idx, values, diag }
    }

    fn mul_vec(&self, x: &[f64], y: &mut [f64]) -> Result<(), SimError> {
        let bounds = || SimError::InvalidOutput {
            backend: "c3d4",
            detail: "csr index out of bounds".to_owned(),
        };
        for (ri, dst) in y.iter_mut().enumerate() {
            let start = *self.row_ptr.get(ri).ok_or_else(bounds)?;
            let end = *self.row_ptr.get(ri + 1).ok_or_else(bounds)?;
            let cols = self.col_idx.get(start..end).ok_or_else(bounds)?;
            let vals = self.values.get(start..end).ok_or_else(bounds)?;
            let mut sum = 0.0_f64;
            for (&ci, &val) in cols.iter().zip(vals.iter()) {
                sum += val * *x.get(ci).ok_or_else(bounds)?;
            }
            *dst = sum;
        }
        Ok(())
    }
}

struct TetKinematics {
    volume: f64,
    grads: [[f64; 3]; 4],
}

#[derive(Clone, Copy)]
struct Lame {
    c11: f64,
    lambda: f64,
    mu: f64,
}

impl Lame {
    fn new(youngs: f64, nu: f64) -> Self {
        let lambda = youngs * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = youngs / (2.0 * (1.0 + nu));
        Self { c11: lambda + 2.0 * mu, lambda, mu }
    }

    fn stress(self, [exx, eyy, ezz, gxy, gyz, gxz]: [f64; 6]) -> [f64; 6] {
        let trace = self.lambda * (exx + eyy + ezz);
        [
            trace + 2.0 * self.mu * exx,
            trace + 2.0 * self.mu * eyy,
            trace + 2.0 * self.mu * ezz,
            self.mu * gxy,
            self.mu * gyz,
            self.mu * gxz,
        ]
    }

    fn db_cols(self, [bx, by, bz]: [f64; 3]) -> [[f64; 6]; 3] {
        [
            [self.c11 * bx, self.lambda * bx, self.lambda * bx, self.mu * by, 0.0, self.mu * bz],
            [self.lambda * by, self.c11 * by, self.lambda * by, self.mu * bx, self.mu * bz, 0.0],
            [self.lambda * bz, self.lambda * bz, self.c11 * bz, 0.0, self.mu * by, self.mu * bx],
        ]
    }
}

fn bt_vec([ax, ay, az]: [f64; 3], [s0, s1, s2, s3, s4, s5]: [f64; 6]) -> [f64; 3] {
    [
        ax * s0 + ay * s3 + az * s5,
        ay * s1 + ax * s3 + az * s4,
        az * s2 + ay * s4 + ax * s5,
    ]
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

fn add_entry(
    rows: &mut [BTreeMap<usize, f64>],
    fixed_mask: &[bool],
    ri: usize,
    cj: usize,
    val: f64,
) -> Result<(), SimError> {
    if fixed_mask.get(ri).copied().unwrap_or(true) || fixed_mask.get(cj).copied().unwrap_or(true) {
        return Ok(());
    }
    let row = rows.get_mut(ri).ok_or_else(|| SimError::InvalidOutput {
        backend: "c3d4",
        detail: "row index out of bounds".to_owned(),
    })?;
    *row.entry(cj).or_insert(0.0) += val;
    Ok(())
}

fn dot_slice(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn solve_pcg(k: &CsrMatrix, rhs: &[f64], tol: f64) -> Result<Vec<f64>, SimError> {
    let n = rhs.len();
    let mut inv_diag = Vec::with_capacity(n);
    for &d in &k.diag {
        if !d.is_finite() || d <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "fixed",
                detail: "non-positive stiffness diagonal or unconnected node".to_owned(),
            });
        }
        inv_diag.push(1.0 / d);
    }
    let mut x = vec![0.0_f64; n];
    let rhs_norm = dot_slice(rhs, rhs).sqrt();
    if rhs_norm == 0.0 {
        return Ok(x);
    }
    let mut r = rhs.to_vec();
    let mut z: Vec<f64> = r.iter().zip(inv_diag.iter()).map(|(a, b)| a * b).collect();
    let mut p = z.clone();
    let mut rz_old = dot_slice(&r, &z);
    if !rz_old.is_finite() {
        return Err(SimError::InvalidOutput {
            backend: "c3d4",
            detail: "non-finite initial PCG residual".to_owned(),
        });
    }
    let mut ap = vec![0.0_f64; n];
    let target = tol * rhs_norm;
    let max_iter = n.saturating_mul(6).max(2000);
    for _ in 0..max_iter {
        k.mul_vec(&p, &mut ap)?;
        let pap = dot_slice(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "fixed",
                detail: "stiffness matrix not positive definite (check constraints)".to_owned(),
            });
        }
        let alpha = rz_old / pap;
        for (xi, &pi) in x.iter_mut().zip(p.iter()) {
            *xi += alpha * pi;
        }
        for (ri, &api) in r.iter_mut().zip(ap.iter()) {
            *ri -= alpha * api;
        }
        let r_norm = dot_slice(&r, &r).sqrt();
        if !r_norm.is_finite() {
            return Err(SimError::InvalidOutput {
                backend: "c3d4",
                detail: "PCG residual became non-finite".to_owned(),
            });
        }
        if r_norm <= target {
            return Ok(x);
        }
        for ((zi, &ri), &iv) in z.iter_mut().zip(r.iter()).zip(inv_diag.iter()) {
            *zi = ri * iv;
        }
        let rz_new = dot_slice(&r, &z);
        if !rz_new.is_finite() || rz_old == 0.0 {
            return Err(SimError::InvalidOutput {
                backend: "c3d4",
                detail: "PCG breakdown".to_owned(),
            });
        }
        let beta = rz_new / rz_old;
        for (pi, &zi) in p.iter_mut().zip(z.iter()) {
            *pi = zi + beta * *pi;
        }
        rz_old = rz_new;
    }
    Err(SimError::InvalidOutput {
        backend: "c3d4",
        detail: format!("PCG did not converge within {max_iter} iterations"),
    })
}

pub fn solve_tet4_static(case: &StaticFeaCase) -> Result<StaticFeaReport, SimError> {
    case.validate()?;
    let n_nodes = case.mesh.nodes.len();
    let ndof = n_nodes.checked_mul(3).ok_or_else(|| SimError::InvalidSpec {
        field: "mesh.nodes",
        detail: "degree of freedom count overflow".to_owned(),
    })?;
    let mut fixed_mask = vec![false; ndof];
    for c in &case.fixed {
        let base = c.node_index * 3;
        for (d, on) in [(0, c.fix_x), (1, c.fix_y), (2, c.fix_z)] {
            if on
                && let Some(slot) = fixed_mask.get_mut(base + d)
            {
                *slot = true;
            }
        }
    }
    let mut rhs = vec![0.0_f64; ndof];
    for load in &case.loads {
        let base = load.node_index * 3;
        for (d, &fv) in load.force_n.iter().enumerate() {
            if !fixed_mask.get(base + d).copied().unwrap_or(true)
                && let Some(slot) = rhs.get_mut(base + d)
            {
                *slot += fv;
            }
        }
    }
    let lame = Lame::new(case.material.youngs_modulus_pa, case.material.poisson_ratio);
    let mut rows: Vec<BTreeMap<usize, f64>> = (0..ndof).map(|_| BTreeMap::new()).collect();
    let mut kinematics = Vec::with_capacity(case.mesh.tets.len());
    for &tet in &case.mesh.tets {
        let kin = tet_kinematics(&case.mesh.nodes, tet)?;
        let node_dofs = tet.map(|ni| ni * 3);
        for (&ri_base, &gi) in node_dofs.iter().zip(kin.grads.iter()) {
            for (&cj_base, &gj) in node_dofs.iter().zip(kin.grads.iter()) {
                let s_cols = lame.db_cols(gj);
                for (dc, s_col) in s_cols.iter().enumerate() {
                    let col_vec = bt_vec(gi, *s_col);
                    for (dr, &val) in col_vec.iter().enumerate() {
                        add_entry(&mut rows, &fixed_mask, ri_base + dr, cj_base + dc, val * kin.volume)?;
                    }
                }
            }
        }
        kinematics.push(kin);
    }
    for (dof, &is_fixed) in fixed_mask.iter().enumerate() {
        if is_fixed
            && let Some(row) = rows.get_mut(dof)
        {
            let _prev = row.insert(dof, 1.0);
        }
    }
    let u = solve_pcg(&CsrMatrix::from_rows(rows), &rhs, 1e-10)?;
    let mut node_displacements = Vec::with_capacity(n_nodes);
    let mut max_deflection_m = 0.0_f64;
    for ni in 0..n_nodes {
        let base = ni * 3;
        let ux = u.get(base).copied().unwrap_or(0.0);
        let uy = u.get(base + 1).copied().unwrap_or(0.0);
        let uz = u.get(base + 2).copied().unwrap_or(0.0);
        let mag = (ux * ux + uy * uy + uz * uz).sqrt();
        if mag > max_deflection_m {
            max_deflection_m = mag;
        }
        node_displacements.push([ux, uy, uz]);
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
