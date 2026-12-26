use super::mesh::{cross3, dot3, norm3, sub3};
use super::{LoadCase, SolidMaterial, SolverConfig, TetError, TetMesh, TetSolution};

#[derive(Clone, Debug, PartialEq)]
pub struct CsrMatrix {
    pub n: usize,
    pub row_ptr: Vec<usize>,
    pub col_idx: Vec<usize>,
    pub values: Vec<f64>,
    pub diag: Vec<f64>,
}

impl CsrMatrix {
    pub fn matvec(&self, x: &[f64], y: &mut [f64]) {
        for (row, out) in y.iter_mut().enumerate().take(self.n) {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(row), self.row_ptr.get(row + 1))
            else {
                *out = 0.0;
                continue;
            };
            let (Some(cols), Some(vals)) =
                (self.col_idx.get(start..end), self.values.get(start..end))
            else {
                *out = 0.0;
                continue;
            };
            *out = spmv_row(cols, vals, x);
        }
    }

    #[must_use]
    pub fn nnz(&self) -> usize {
        self.values.len()
    }
}

#[inline]
fn spmv_row(cols: &[usize], vals: &[f64], x: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let (c_chunks, c_rem) = cols.as_chunks::<4>();
    let (v_chunks, v_rem) = vals.as_chunks::<4>();
    for (&[c0, c1, c2, c3], &[v0, v1, v2, v3]) in c_chunks.iter().zip(v_chunks) {
        let x0 = x.get(c0).copied().unwrap_or(0.0);
        let x1 = x.get(c1).copied().unwrap_or(0.0);
        let x2 = x.get(c2).copied().unwrap_or(0.0);
        let x3 = x.get(c3).copied().unwrap_or(0.0);
        s0 = v0.mul_add(x0, s0);
        s1 = v1.mul_add(x1, s1);
        s2 = v2.mul_add(x2, s2);
        s3 = v3.mul_add(x3, s3);
    }
    let mut rem = 0.0_f64;
    for (&c, &v) in c_rem.iter().zip(v_rem) {
        rem = v.mul_add(x.get(c).copied().unwrap_or(0.0), rem);
    }
    ((s0 + s1) + (s2 + s3)) + rem
}

#[inline]
fn face_grad(pi: [f64; 3], pj: [f64; 3], pk: [f64; 3], pl: [f64; 3]) -> ([f64; 3], f64) {
    let mut n = cross3(sub3(pk, pj), sub3(pl, pj));
    let mut denom = dot3(n, sub3(pi, pj));
    if denom < 0.0 {
        n = [-n[0], -n[1], -n[2]];
        denom = -denom;
    }
    ([n[0] / denom, n[1] / denom, n[2] / denom], denom)
}

pub(crate) fn tet_grad_and_volume(
    pts: [[f64; 3]; 4],
    element: usize,
) -> Result<(f64, [[f64; 3]; 4]), TetError> {
    let [p0, p1, p2, p3] = pts;
    let vol = dot3(sub3(p1, p0), cross3(sub3(p2, p0), sub3(p3, p0))) / 6.0;
    if !vol.is_finite() || vol <= 0.0 {
        return Err(TetError::DegenerateElement {
            element,
            signed_volume: vol,
        });
    }
    let (g0, _) = face_grad(p0, p1, p2, p3);
    let (g1, _) = face_grad(p1, p0, p3, p2);
    let (g2, _) = face_grad(p2, p0, p1, p3);
    let (g3, _) = face_grad(p3, p0, p2, p1);
    Ok((vol, [g0, g1, g2, g3]))
}

pub(crate) fn element_nodes(
    mesh: &TetMesh,
    element: usize,
    elem: [usize; 4],
) -> Result<[[f64; 3]; 4], TetError> {
    let nc = mesh.nodes.len();
    let get_pt = |idx: usize| {
        mesh.nodes
            .get(idx)
            .copied()
            .ok_or(TetError::InvalidNodeIndex {
                element,
                node: idx,
                node_count: nc,
            })
    };
    Ok([
        get_pt(elem[0])?,
        get_pt(elem[1])?,
        get_pt(elem[2])?,
        get_pt(elem[3])?,
    ])
}

#[inline]
fn block_3x3(vol: f64, c1: f64, c2: f64, mu: f64, ga: [f64; 3], gb: [f64; 3]) -> [[f64; 3]; 3] {
    let [bx, by, bz] = ga;
    let [cx, cy, cz] = gb;
    [
        [
            vol * (c1 * bx * cx + mu * (by * cy + bz * cz)),
            vol * (c2 * bx * cy + mu * by * cx),
            vol * (c2 * bx * cz + mu * bz * cx),
        ],
        [
            vol * (c2 * by * cx + mu * bx * cy),
            vol * (c1 * by * cy + mu * (bx * cx + bz * cz)),
            vol * (c2 * by * cz + mu * bz * cy),
        ],
        [
            vol * (c2 * bz * cx + mu * bx * cz),
            vol * (c2 * bz * cy + mu * by * cz),
            vol * (c1 * bz * cz + mu * (bx * cx + by * cy)),
        ],
    ]
}

pub fn element_stiffness_12x12(
    pts: [[f64; 3]; 4],
    material: SolidMaterial,
    element: usize,
) -> Result<[[f64; 12]; 12], TetError> {
    material.validate()?;
    let (vol, grads) = tet_grad_and_volume(pts, element)?;
    let (lambda, mu) = material.lame_constants();
    let c1 = lambda + 2.0 * mu;
    let mut ke = [[0.0_f64; 12]; 12];
    for (a, &ga) in grads.iter().enumerate() {
        for (b, &gb) in grads.iter().enumerate().skip(a) {
            let blk = block_3x3(vol, c1, lambda, mu, ga, gb);
            for (i, blk_row) in blk.iter().enumerate() {
                for (j, &val) in blk_row.iter().enumerate() {
                    if let Some(row) = ke.get_mut(3 * a + i)
                        && let Some(cell) = row.get_mut(3 * b + j)
                    {
                        *cell = val;
                    }
                    if a != b
                        && let Some(row) = ke.get_mut(3 * b + j)
                        && let Some(cell) = row.get_mut(3 * a + i)
                    {
                        *cell = val;
                    }
                }
            }
        }
    }
    Ok(ke)
}

fn build_node_pattern(mesh: &TetMesh) -> Result<(Vec<usize>, Vec<usize>), TetError> {
    let n_nodes = mesh.nodes.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
    for (ei, &elem) in mesh.elements.iter().enumerate() {
        for &na in &elem {
            let list = adj.get_mut(na).ok_or(TetError::InvalidNodeIndex {
                element: ei,
                node: na,
                node_count: n_nodes,
            })?;
            for &nb in &elem {
                if nb >= n_nodes {
                    return Err(TetError::InvalidNodeIndex {
                        element: ei,
                        node: nb,
                        node_count: n_nodes,
                    });
                }
                list.push(nb);
            }
        }
    }
    let mut b_row_ptr = Vec::with_capacity(n_nodes + 1);
    b_row_ptr.push(0);
    let mut b_col_idx = Vec::new();
    for list in &mut adj {
        list.sort_unstable();
        list.dedup();
        b_col_idx.extend_from_slice(list);
        b_row_ptr.push(b_col_idx.len());
    }
    Ok((b_row_ptr, b_col_idx))
}

#[inline]
fn find_block_slot(
    b_row_ptr: &[usize],
    b_col_idx: &[usize],
    row_node: usize,
    col_node: usize,
) -> Option<usize> {
    let start = *b_row_ptr.get(row_node)?;
    let end = *b_row_ptr.get(row_node + 1)?;
    let rel = b_col_idx.get(start..end)?.binary_search(&col_node).ok()?;
    Some(start + rel)
}

pub fn assemble_stiffness(mesh: &TetMesh, material: SolidMaterial) -> Result<CsrMatrix, TetError> {
    material.validate()?;
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    let n_nodes = mesh.nodes.len();
    let ndof = n_nodes.saturating_mul(3);
    let (b_row_ptr, b_col_idx) = build_node_pattern(mesh)?;
    let mut b_vals = vec![[0.0_f64; 9]; b_col_idx.len()];
    let (lambda, mu) = material.lame_constants();
    let c1 = lambda + 2.0 * mu;

    for (ei, &elem) in mesh.elements.iter().enumerate() {
        let pts = element_nodes(mesh, ei, elem)?;
        let (vol, grads) = tet_grad_and_volume(pts, ei)?;
        for (a, (&na, &ga)) in elem.iter().zip(&grads).enumerate() {
            for (b, (&nb, &gb)) in elem.iter().zip(&grads).enumerate().skip(a) {
                let blk = block_3x3(vol, c1, lambda, mu, ga, gb);
                if let Some(slot_idx) = find_block_slot(&b_row_ptr, &b_col_idx, na, nb)
                    && let Some(dst) = b_vals.get_mut(slot_idx)
                {
                    dst[0] += blk[0][0];
                    dst[1] += blk[0][1];
                    dst[2] += blk[0][2];
                    dst[3] += blk[1][0];
                    dst[4] += blk[1][1];
                    dst[5] += blk[1][2];
                    dst[6] += blk[2][0];
                    dst[7] += blk[2][1];
                    dst[8] += blk[2][2];
                }
                if a != b
                    && let Some(slot_idx) = find_block_slot(&b_row_ptr, &b_col_idx, nb, na)
                    && let Some(dst) = b_vals.get_mut(slot_idx)
                {
                    dst[0] += blk[0][0];
                    dst[1] += blk[1][0];
                    dst[2] += blk[2][0];
                    dst[3] += blk[0][1];
                    dst[4] += blk[1][1];
                    dst[5] += blk[2][1];
                    dst[6] += blk[0][2];
                    dst[7] += blk[1][2];
                    dst[8] += blk[2][2];
                }
            }
        }
    }

    expand_block_csr(n_nodes, ndof, &b_row_ptr, &b_col_idx, &b_vals)
}

fn expand_block_csr(
    n_nodes: usize,
    ndof: usize,
    b_row_ptr: &[usize],
    b_col_idx: &[usize],
    b_vals: &[[f64; 9]],
) -> Result<CsrMatrix, TetError> {
    let nnz = b_col_idx.len().saturating_mul(9);
    let mut row_ptr = Vec::with_capacity(ndof + 1);
    let mut col_idx = Vec::with_capacity(nnz);
    let mut values = Vec::with_capacity(nnz);
    let mut diag = vec![0.0_f64; ndof];
    row_ptr.push(0);
    for node in 0..n_nodes {
        let start = b_row_ptr.get(node).copied().unwrap_or(0);
        let end = b_row_ptr.get(node + 1).copied().unwrap_or(0);
        let cols = b_col_idx.get(start..end).unwrap_or(&[]);
        let vals = b_vals.get(start..end).unwrap_or(&[]);
        for r in 0..3 {
            let dof_r = 3 * node + r;
            for (&c_node, blk) in cols.iter().zip(vals) {
                for c in 0..3 {
                    let dof_c = 3 * c_node + c;
                    let v = blk.get(3 * r + c).copied().unwrap_or(0.0);
                    if !v.is_finite() {
                        return Err(TetError::NonFiniteResult);
                    }
                    if dof_c == dof_r
                        && let Some(d) = diag.get_mut(dof_r)
                    {
                        *d = v;
                    }
                    col_idx.push(dof_c);
                    values.push(v);
                }
            }
            row_ptr.push(col_idx.len());
        }
    }
    Ok(CsrMatrix {
        n: ndof,
        row_ptr,
        col_idx,
        values,
        diag,
    })
}

fn assemble_rhs(
    mesh: &TetMesh,
    material: SolidMaterial,
    loads: &LoadCase,
) -> Result<Vec<f64>, TetError> {
    let n_nodes = mesh.nodes.len();
    let mut rhs = vec![0.0_f64; n_nodes.saturating_mul(3)];
    let add_nodal = |rhs: &mut [f64], node: usize, f: [f64; 3]| -> Result<(), TetError> {
        if node >= n_nodes {
            return Err(TetError::InvalidBoundaryCondition(
                "load references invalid node",
            ));
        }
        if f.iter().any(|v| !v.is_finite()) {
            return Err(TetError::InvalidBoundaryCondition(
                "load component is not finite",
            ));
        }
        for (axis, &fv) in f.iter().enumerate() {
            if let Some(slot) = rhs.get_mut(3 * node + axis) {
                *slot += fv;
            }
        }
        Ok(())
    };
    for load in &loads.nodal_loads {
        add_nodal(&mut rhs, load.node, load.force)?;
    }
    for tr in &loads.tractions {
        let [n0, n1, n2] = tr.face_nodes;
        let (Some(&p0), Some(&p1), Some(&p2)) =
            (mesh.nodes.get(n0), mesh.nodes.get(n1), mesh.nodes.get(n2))
        else {
            return Err(TetError::InvalidBoundaryCondition(
                "traction references invalid node",
            ));
        };
        let area = 0.5 * norm3(cross3(sub3(p1, p0), sub3(p2, p0)));
        if !area.is_finite() {
            return Err(TetError::InvalidBoundaryCondition(
                "traction face has non-finite area",
            ));
        }
        let f = [
            tr.traction_pa[0] * area / 3.0,
            tr.traction_pa[1] * area / 3.0,
            tr.traction_pa[2] * area / 3.0,
        ];
        add_nodal(&mut rhs, n0, f)?;
        add_nodal(&mut rhs, n1, f)?;
        add_nodal(&mut rhs, n2, f)?;
    }
    if loads.gravity.iter().any(|v| !v.is_finite()) {
        return Err(TetError::InvalidBoundaryCondition(
            "gravity vector is not finite",
        ));
    }
    if material.density_kg_m3 > 0.0
        && (loads.gravity[0] != 0.0 || loads.gravity[1] != 0.0 || loads.gravity[2] != 0.0)
    {
        for (ei, &elem) in mesh.elements.iter().enumerate() {
            let pts = element_nodes(mesh, ei, elem)?;
            let vol = dot3(
                sub3(pts[1], pts[0]),
                cross3(sub3(pts[2], pts[0]), sub3(pts[3], pts[0])),
            ) / 6.0;
            let scale = 0.25 * material.density_kg_m3 * vol;
            let f = [
                scale * loads.gravity[0],
                scale * loads.gravity[1],
                scale * loads.gravity[2],
            ];
            for &ni in &elem {
                add_nodal(&mut rhs, ni, f)?;
            }
        }
    }
    Ok(rhs)
}

fn build_fixed_mask(
    n_nodes: usize,
    loads: &LoadCase,
) -> Result<(Vec<Option<f64>>, usize), TetError> {
    let mut fixed = vec![None; n_nodes.saturating_mul(3)];
    let mut count = 0usize;
    for bc in &loads.fixed {
        if bc.node >= n_nodes {
            return Err(TetError::InvalidBoundaryCondition(
                "Dirichlet BC references invalid node",
            ));
        }
        if !bc.value.is_finite() {
            return Err(TetError::InvalidBoundaryCondition(
                "Dirichlet BC value is not finite",
            ));
        }
        let dof = 3 * bc.node + bc.dof.index();
        if let Some(slot) = fixed.get_mut(dof) {
            if slot.is_none() {
                count += 1;
            }
            *slot = Some(bc.value);
        }
    }
    if count == 0 {
        return Err(TetError::NoFixedDofs);
    }
    Ok((fixed, count))
}

#[inline]
fn dot_free(a: &[f64], b: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let (ac, ar) = a.as_chunks::<4>();
    let (bc, br) = b.as_chunks::<4>();
    for (&[a0, a1, a2, a3], &[b0, b1, b2, b3]) in ac.iter().zip(bc) {
        s0 = a0.mul_add(b0, s0);
        s1 = a1.mul_add(b1, s1);
        s2 = a2.mul_add(b2, s2);
        s3 = a3.mul_add(b3, s3);
    }
    let mut rem = 0.0_f64;
    for (&ai, &bi) in ar.iter().zip(br) {
        rem = ai.mul_add(bi, rem);
    }
    ((s0 + s1) + (s2 + s3)) + rem
}

fn sum_nodal_vec(vec: &[f64], n_nodes: usize) -> [f64; 3] {
    let mut total = [0.0_f64; 3];
    for node in 0..n_nodes {
        total[0] += vec.get(3 * node).copied().unwrap_or(0.0);
        total[1] += vec.get(3 * node + 1).copied().unwrap_or(0.0);
        total[2] += vec.get(3 * node + 2).copied().unwrap_or(0.0);
    }
    total
}

fn pcg_solve(
    k: &CsrMatrix,
    f_ext: &[f64],
    fixed: &[Option<f64>],
    config: SolverConfig,
) -> Result<(Vec<f64>, usize, f64), TetError> {
    let n = k.n;
    let mut u = vec![0.0_f64; n];
    let mut inv_diag = vec![0.0_f64; n];
    for (i, (&fx, &d)) in fixed.iter().zip(&k.diag).enumerate() {
        if let Some(val) = fx {
            if let Some(ui) = u.get_mut(i) {
                *ui = val;
            }
        } else {
            if !d.is_finite() || d <= 0.0 {
                return Err(TetError::NonPositiveDiagonal { dof: i });
            }
            if let Some(di) = inv_diag.get_mut(i) {
                *di = 1.0 / d;
            }
        }
    }
    let mut r = vec![0.0_f64; n];
    k.matvec(&u, &mut r);
    let mut f_norm2 = 0.0_f64;
    for (i, (ri, &fi)) in r.iter_mut().zip(f_ext).enumerate() {
        if fixed.get(i).copied().flatten().is_some() {
            *ri = 0.0;
        } else {
            *ri = fi - *ri;
            f_norm2 = fi.mul_add(fi, f_norm2);
        }
    }
    let r0_norm = dot_free(&r, &r).sqrt();
    let ref_norm = r0_norm.max(f_norm2.sqrt());
    let tol = config.abs_tol.max(config.rel_tol * ref_norm);
    if r0_norm <= tol {
        let rel = if ref_norm > 0.0 {
            r0_norm / ref_norm
        } else {
            0.0
        };
        return Ok((u, 0, rel));
    }
    let mut z: Vec<f64> = r.iter().zip(&inv_diag).map(|(&ri, &di)| ri * di).collect();
    let mut p = z.clone();
    let mut ap = vec![0.0_f64; n];
    let mut rz_old = dot_free(&r, &z);

    for iter in 1..=config.max_iterations {
        k.matvec(&p, &mut ap);
        for (api, fx) in ap.iter_mut().zip(fixed) {
            if fx.is_some() {
                *api = 0.0;
            }
        }
        let pap = dot_free(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err(TetError::NonPositiveDiagonal { dof: iter });
        }
        let alpha = rz_old / pap;
        for ((ui, &pi), (ri, &api)) in u.iter_mut().zip(&p).zip(r.iter_mut().zip(&ap)) {
            *ui = alpha.mul_add(pi, *ui);
            *ri = (-alpha).mul_add(api, *ri);
        }
        let r_norm = dot_free(&r, &r).sqrt();
        let rel = if ref_norm > 0.0 {
            r_norm / ref_norm
        } else {
            r_norm
        };
        if !r_norm.is_finite() {
            return Err(TetError::NonFiniteResult);
        }
        if r_norm <= tol {
            return Ok((u, iter, rel));
        }
        for (zi, (&ri, &di)) in z.iter_mut().zip(r.iter().zip(&inv_diag)) {
            *zi = ri * di;
        }
        let rz_new = dot_free(&r, &z);
        let beta = if rz_old.abs() > 0.0 {
            rz_new / rz_old
        } else {
            0.0
        };
        for (pi, &zi) in p.iter_mut().zip(&z) {
            *pi = beta.mul_add(*pi, zi);
        }
        rz_old = rz_new;
    }
    let final_rel = if ref_norm > 0.0 {
        dot_free(&r, &r).sqrt() / ref_norm
    } else {
        dot_free(&r, &r).sqrt()
    };
    Err(TetError::DidNotConverge {
        iterations: config.max_iterations,
        relative_residual: final_rel,
    })
}

pub fn solve_linear_static(
    mesh: &TetMesh,
    material: SolidMaterial,
    loads: &LoadCase,
    config: SolverConfig,
) -> Result<TetSolution, TetError> {
    let n_nodes = mesh.nodes.len();
    let (fixed, _) = build_fixed_mask(n_nodes, loads)?;
    let f_ext = assemble_rhs(mesh, material, loads)?;
    let k = assemble_stiffness(mesh, material)?;
    let (u, iterations, relative_residual) = pcg_solve(&k, &f_ext, &fixed, config)?;

    let mut ku = vec![0.0_f64; k.n];
    k.matvec(&u, &mut ku);
    let mut r_fixed = vec![0.0_f64; k.n];
    for (i, ((rf, &kui), (&fi, &fx))) in r_fixed
        .iter_mut()
        .zip(&ku)
        .zip(f_ext.iter().zip(&fixed))
        .enumerate()
    {
        if fx.is_some() {
            *rf = kui - fi;
        }
        if !kui.is_finite() || u.get(i).is_some_and(|v| !v.is_finite()) {
            return Err(TetError::NonFiniteResult);
        }
    }
    let total_applied_force = sum_nodal_vec(&f_ext, n_nodes);
    let total_reaction_force = sum_nodal_vec(&r_fixed, n_nodes);
    let sum_f = [
        total_applied_force[0] + total_reaction_force[0],
        total_applied_force[1] + total_reaction_force[1],
        total_applied_force[2] + total_reaction_force[2],
    ];
    let f_scale = norm3(total_applied_force).max(norm3(total_reaction_force));
    let equilibrium_rel_err = if f_scale > 0.0 {
        norm3(sum_f) / f_scale
    } else {
        0.0
    };
    let strain_energy = 0.5 * dot_free(&u, &ku);
    let work_done = 0.5 * (dot_free(&u, &f_ext) + dot_free(&u, &r_fixed));
    let e_scale = strain_energy.abs().max(work_done.abs());
    let energy_rel_err = if e_scale > 0.0 {
        (strain_energy - work_done).abs() / e_scale
    } else {
        0.0
    };

    let pack = |flat: &[f64]| -> Vec<[f64; 3]> {
        (0..n_nodes)
            .map(|ni| {
                [
                    flat.get(3 * ni).copied().unwrap_or(0.0),
                    flat.get(3 * ni + 1).copied().unwrap_or(0.0),
                    flat.get(3 * ni + 2).copied().unwrap_or(0.0),
                ]
            })
            .collect()
    };

    Ok(TetSolution {
        displacements: pack(&u),
        reactions: pack(&r_fixed),
        total_applied_force,
        total_reaction_force,
        equilibrium_rel_err,
        strain_energy,
        work_done,
        energy_rel_err,
        iterations,
        relative_residual,
        converged: true,
    })
}
