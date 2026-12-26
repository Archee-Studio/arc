use super::mesh::{cross3, dot3, norm3, sub3};
use super::solve::CsrMatrix;
use super::{CauchyStress, LoadCase, SolidMaterial, SolverConfig, TetError, TetMesh};
use std::{array::from_fn, fmt::Write};

pub const C3D10_GAUSS_WEIGHT: f64 = 1.0 / 24.0;
const EDGES: [(usize, usize, usize); 6] = [
    (0, 1, 4),
    (1, 2, 5),
    (2, 0, 6),
    (0, 3, 7),
    (1, 3, 8),
    (2, 3, 9),
];
const MIDS: [(usize, usize); 6] = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)];

#[derive(Clone, Debug, PartialEq)]
pub struct MeshC3d10 {
    pub nodes: Vec<[f64; 3]>,
    pub elements: Vec<[usize; 10]>,
    pub edges: Vec<(usize, usize, usize)>,
}

impl MeshC3d10 {
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    #[must_use]
    pub fn element_count(&self) -> usize {
        self.elements.len()
    }
    #[must_use]
    pub fn dof_count(&self) -> usize {
        self.nodes.len().saturating_mul(3)
    }
    #[must_use]
    pub fn find_midside(&self, a: usize, b: usize) -> Option<usize> {
        let i = self
            .edges
            .binary_search_by_key(&(a.min(b), a.max(b)), |&(u, v, _)| (u, v))
            .ok()?;
        self.edges.get(i).map(|&(_, _, m)| m)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct C3d10Solution {
    pub displacements: Vec<[f64; 3]>,
    pub reactions: Vec<[f64; 3]>,
    pub total_applied_force: [f64; 3],
    pub total_reaction_force: [f64; 3],
    pub equilibrium_rel_err: f64,
    pub strain_energy: f64,
    pub work_done: f64,
    pub energy_rel_err: f64,
    pub iterations: usize,
    pub relative_residual: f64,
    pub converged: bool,
    pub element_gauss_stresses: Vec<[CauchyStress; 4]>,
    pub element_stress: Vec<CauchyStress>,
    pub element_vm_pa: Vec<f64>,
    pub nodal_stress: Vec<CauchyStress>,
    pub nodal_vm_pa: Vec<f64>,
    pub max_displacement_m: f64,
    pub max_von_mises_pa: f64,
    pub min_safety_factor: f64,
}

fn bad_nd(element: usize, node: usize, node_count: usize) -> TetError {
    TetError::InvalidNodeIndex {
        element,
        node,
        node_count,
    }
}
pub fn upgrade_tet4_to_c3d10(m: &TetMesh) -> Result<MeshC3d10, TetError> {
    if m.nodes.is_empty() || m.elements.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    let (nc, ne) = (m.nodes.len(), m.elements.len());
    let (mut nodes, mut elements, mut refs) = (
        m.nodes.clone(),
        Vec::with_capacity(ne),
        Vec::with_capacity(ne * 6),
    );
    for (ei, &t) in m.elements.iter().enumerate() {
        let mut p = [[0.0; 3]; 4];
        for (&ni, d) in t.iter().zip(&mut p) {
            *d = m.nodes.get(ni).copied().ok_or_else(|| bad_nd(ei, ni, nc))?;
        }
        let v = dot3(sub3(p[1], p[0]), cross3(sub3(p[2], p[0]), sub3(p[3], p[0]))) / 6.0;
        if !v.is_finite() || v <= 0.0 {
            return Err(TetError::DegenerateElement {
                element: ei,
                signed_volume: v,
            });
        }
        elements.push([t[0], t[1], t[2], t[3], 0, 0, 0, 0, 0, 0]);
        for (i0, i1, sl) in EDGES {
            let (a, b) = (
                t.get(i0).copied().unwrap_or(0),
                t.get(i1).copied().unwrap_or(0),
            );
            refs.push((a.min(b), a.max(b), ei, sl));
        }
    }
    refs.sort_unstable_by_key(|&(u, v, _, _)| (u, v));
    let (mut edges, mut prev, mut mid) = (Vec::with_capacity(refs.len() / 3 + 1), None, 0usize);
    for (u, v, ei, sl) in refs {
        if prev != Some((u, v)) {
            let (a, b) = (
                nodes.get(u).copied().unwrap_or([0.0; 3]),
                nodes.get(v).copied().unwrap_or([0.0; 3]),
            );
            mid = nodes.len();
            nodes.push([
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ]);
            edges.push((u, v, mid));
            prev = Some((u, v));
        }
        if let Some(d) = elements.get_mut(ei).and_then(|e| e.get_mut(sl)) {
            *d = mid;
        }
    }
    Ok(MeshC3d10 {
        nodes,
        elements,
        edges,
    })
}

#[must_use]
pub fn c3d10_gauss_points() -> [[f64; 4]; 4] {
    let s5 = 5.0_f64.sqrt();
    let (a, b) = ((5.0 + 3.0 * s5) / 20.0, (5.0 - s5) / 20.0);
    [[a, b, b, b], [b, a, b, b], [b, b, a, b], [b, b, b, a]]
}

#[must_use]
pub fn c3d10_shape_and_nat_grads(l: [f64; 4]) -> ([f64; 10], [[f64; 3]; 10]) {
    let [l0, l1, l2, l3] = l;
    let g0 = 1.0 - 4.0 * l0;
    (
        [
            l0 * (2.0 * l0 - 1.0),
            l1 * (2.0 * l1 - 1.0),
            l2 * (2.0 * l2 - 1.0),
            l3 * (2.0 * l3 - 1.0),
            4.0 * l0 * l1,
            4.0 * l1 * l2,
            4.0 * l2 * l0,
            4.0 * l0 * l3,
            4.0 * l1 * l3,
            4.0 * l2 * l3,
        ],
        [
            [g0, g0, g0],
            [4.0 * l1 - 1.0, 0.0, 0.0],
            [0.0, 4.0 * l2 - 1.0, 0.0],
            [0.0, 0.0, 4.0 * l3 - 1.0],
            [4.0 * (l0 - l1), -4.0 * l1, -4.0 * l1],
            [4.0 * l2, 4.0 * l1, 0.0],
            [-4.0 * l2, 4.0 * (l0 - l2), -4.0 * l2],
            [-4.0 * l3, -4.0 * l3, 4.0 * (l0 - l3)],
            [4.0 * l3, 0.0, 4.0 * l1],
            [0.0, 4.0 * l3, 4.0 * l2],
        ],
    )
}

fn physical_grads_and_det(
    pts: &[[f64; 3]; 10],
    dn: &[[f64; 3]; 10],
    el: usize,
) -> Result<(f64, [[f64; 3]; 10]), TetError> {
    let mut j = [[0.0; 3]; 3];
    for (&p, &d) in pts.iter().zip(dn) {
        for (jr, di) in j.iter_mut().zip(d) {
            for (x, &a) in jr.iter_mut().zip(&p) {
                *x = di.mul_add(a, *x);
            }
        }
    }
    let c12 = cross3(j[1], j[2]);
    let det = dot3(j[0], c12);
    if !det.is_finite() || det <= 0.0 {
        return Err(TetError::DegenerateElement {
            element: el,
            signed_volume: det / 6.0,
        });
    }
    let r = [c12, cross3(j[2], j[0]), cross3(j[0], j[1])].map(|v| v.map(|x| x / det));
    let mut g = [[0.0; 3]; 10];
    for (o, &[a, b, c]) in g.iter_mut().zip(dn) {
        for (t, ((&x, &y), &z)) in o.iter_mut().zip(r[0].iter().zip(&r[1]).zip(&r[2])) {
            *t = x.mul_add(a, y.mul_add(b, z * c));
        }
    }
    Ok((det, g))
}
#[inline]
fn accum_lame(ke: &mut [f64; 900], g: &[[f64; 3]; 10], lv: f64, mv: f64, cv: f64) {
    let mut rows = ke.as_mut_slice();
    for (a, &[bx, by, bz]) in g.iter().enumerate() {
        let Some((band, rest)) = rows.split_at_mut_checked(90) else {
            return;
        };
        rows = rest;
        let (r0, r12) = band.split_at_mut(30);
        let (r1, r2) = r12.split_at_mut(30);
        let (lx, ly, lz, mx, my, mz, qx, qy, qz) = (
            lv * bx,
            lv * by,
            lv * bz,
            mv * bx,
            mv * by,
            mv * bz,
            cv * bx,
            cv * by,
            cv * bz,
        );
        for (b, &[cx, cy, cz]) in g.iter().enumerate().skip(a) {
            let (rb, xx, yy, zz) = (3 * b, bx * cx, by * cy, bz * cz);
            if let (Some([a0, a1, a2]), Some([b0, b1, b2]), Some([c0, c1, c2])) = (
                r0.get_mut(rb..rb + 3),
                r1.get_mut(rb..rb + 3),
                r2.get_mut(rb..rb + 3),
            ) {
                *a0 = qx.mul_add(cx, mv.mul_add(yy + zz, *a0));
                *a1 = lx.mul_add(cy, my.mul_add(cx, *a1));
                *a2 = lx.mul_add(cz, mz.mul_add(cx, *a2));
                *b0 = ly.mul_add(cx, mx.mul_add(cy, *b0));
                *b1 = qy.mul_add(cy, mv.mul_add(xx + zz, *b1));
                *b2 = ly.mul_add(cz, mz.mul_add(cy, *b2));
                *c0 = lz.mul_add(cx, mx.mul_add(cz, *c0));
                *c1 = lz.mul_add(cy, my.mul_add(cz, *c1));
                *c2 = qz.mul_add(cz, mv.mul_add(xx + yy, *c2));
            }
        }
    }
}

fn upper_flat(pts: &[[f64; 3]; 10], lam: f64, mu: f64, el: usize) -> Result<[f64; 900], TetError> {
    let (c1, mut ke) = (lam + 2.0 * mu, [0.0; 900]);
    for l in c3d10_gauss_points() {
        let (det, g) = physical_grads_and_det(pts, &c3d10_shape_and_nat_grads(l).1, el)?;
        let dv = C3D10_GAUSS_WEIGHT * det;
        accum_lame(&mut ke, &g, lam * dv, mu * dv, c1 * dv);
    }
    Ok(ke)
}
pub fn c3d10_stiffness(
    pts: [[f64; 3]; 10],
    mat: SolidMaterial,
    el: usize,
) -> Result<[[f64; 30]; 30], TetError> {
    mat.validate()?;
    let (lam, mu) = mat.lame_constants();
    let mut f = upper_flat(&pts, lam, mu, el)?;
    for a in 0..10 {
        for b in (a + 1)..10 {
            for i in 0..3 {
                for j in 0..3 {
                    let v = f.get((3 * a + i) * 30 + 3 * b + j).copied().unwrap_or(0.0);
                    if let Some(d) = f.get_mut((3 * b + j) * 30 + 3 * a + i) {
                        *d = v;
                    }
                }
            }
        }
    }
    let mut out = [[0.0; 30]; 30];
    for (d, s) in out.iter_mut().zip(f.as_chunks::<30>().0) {
        *d = *s;
    }
    Ok(out)
}

fn elem_pts(m: &MeshC3d10, el: usize, conn: [usize; 10]) -> Result<[[f64; 3]; 10], TetError> {
    let (nc, mut p) = (m.nodes.len(), [[0.0; 3]; 10]);
    for (&ni, d) in conn.iter().zip(&mut p) {
        *d = m.nodes.get(ni).copied().ok_or_else(|| bad_nd(el, ni, nc))?;
    }
    Ok(p)
}

fn put_blk(rp: &[usize], ci: &[usize], bv: &mut [[f64; 9]], r: usize, c: usize, b: [f64; 9]) {
    if let Some(d) = rp
        .get(r)
        .and_then(|&s| {
            ci.get(s..*rp.get(r + 1)?)
                .and_then(|sl| sl.binary_search(&c).ok())
                .map(|p| s + p)
        })
        .and_then(|i| bv.get_mut(i))
    {
        for (x, v) in d.iter_mut().zip(b) {
            *x += v;
        }
    }
}
pub fn assemble_c3d10_stiffness(m: &MeshC3d10, mat: SolidMaterial) -> Result<CsrMatrix, TetError> {
    mat.validate()?;
    if m.nodes.is_empty() || m.elements.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    let (nn, ndof, mut adj) = (
        m.nodes.len(),
        m.nodes.len() * 3,
        vec![Vec::new(); m.nodes.len()],
    );
    for (ei, &el) in m.elements.iter().enumerate() {
        for &na in &el {
            let ls = adj.get_mut(na).ok_or_else(|| bad_nd(ei, na, nn))?;
            for &nb in &el {
                if nb >= nn {
                    return Err(bad_nd(ei, nb, nn));
                }
                ls.push(nb);
            }
        }
    }
    let (mut brp, mut bci) = (vec![0], Vec::new());
    for ls in &mut adj {
        ls.sort_unstable();
        ls.dedup();
        bci.extend_from_slice(ls);
        brp.push(bci.len());
    }
    let (mut bv, (lam, mu)) = (vec![[0.0; 9]; bci.len()], mat.lame_constants());
    for (ei, &el) in m.elements.iter().enumerate() {
        let ke = upper_flat(&elem_pts(m, ei, el)?, lam, mu, ei)?;
        for (a, &na) in el.iter().enumerate() {
            for (b, &nb) in el.iter().enumerate().skip(a) {
                let blk = from_fn(|t| {
                    ke.get((3 * a + t / 3) * 30 + 3 * b + t % 3)
                        .copied()
                        .unwrap_or(0.0)
                });
                put_blk(&brp, &bci, &mut bv, na, nb, blk);
                if a != b {
                    put_blk(
                        &brp,
                        &bci,
                        &mut bv,
                        nb,
                        na,
                        from_fn(|t| blk.get((t % 3) * 3 + t / 3).copied().unwrap_or(0.0)),
                    );
                }
            }
        }
    }
    let (mut rp, mut ci, mut vals, mut diag) = (
        vec![0],
        Vec::with_capacity(bci.len() * 9),
        Vec::with_capacity(bci.len() * 9),
        vec![0.0; ndof],
    );
    for nd in 0..nn {
        let (s, e) = (
            brp.get(nd).copied().unwrap_or(0),
            brp.get(nd + 1).copied().unwrap_or(0),
        );
        for r in 0..3 {
            for (&cn, blk) in bci
                .get(s..e)
                .unwrap_or(&[])
                .iter()
                .zip(bv.get(s..e).unwrap_or(&[]))
            {
                for c in 0..3 {
                    let v = blk.get(3 * r + c).copied().unwrap_or(0.0);
                    if !v.is_finite() {
                        return Err(TetError::NonFiniteResult);
                    }
                    if 3 * cn + c == 3 * nd + r
                        && let Some(d) = diag.get_mut(3 * nd + r)
                    {
                        *d = v;
                    }
                    ci.push(3 * cn + c);
                    vals.push(v);
                }
            }
            rp.push(ci.len());
        }
    }
    Ok(CsrMatrix {
        n: ndof,
        row_ptr: rp,
        col_idx: ci,
        values: vals,
        diag,
    })
}

fn bc_err(s: &'static str) -> TetError {
    TetError::InvalidBoundaryCondition(s)
}
fn add_f(rhs: &mut [f64], nn: usize, nd: usize, f: [f64; 3]) -> Result<(), TetError> {
    if nd >= nn {
        return Err(bc_err("load node"));
    }
    if f.iter().any(|v| !v.is_finite()) {
        return Err(bc_err("load nan"));
    }
    for (ax, &fv) in f.iter().enumerate() {
        if let Some(s) = rhs.get_mut(3 * nd + ax) {
            *s += fv;
        }
    }
    Ok(())
}
fn assemble_rhs(m: &MeshC3d10, mat: SolidMaterial, lds: &LoadCase) -> Result<Vec<f64>, TetError> {
    let (nn, mut rhs) = (m.nodes.len(), vec![0.0; m.nodes.len() * 3]);
    for ld in &lds.nodal_loads {
        add_f(&mut rhs, nn, ld.node, ld.force)?;
    }
    for tr in &lds.tractions {
        let [n0, n1, n2] = tr.face_nodes;
        let (Some(&p0), Some(&p1), Some(&p2)) = (m.nodes.get(n0), m.nodes.get(n1), m.nodes.get(n2))
        else {
            return Err(bc_err("tr node"));
        };
        let (Some(m0), Some(m1), Some(m2)) = (
            m.find_midside(n0, n1),
            m.find_midside(n1, n2),
            m.find_midside(n2, n0),
        ) else {
            return Err(bc_err("tr edge"));
        };
        let a = 0.5 * norm3(cross3(sub3(p1, p0), sub3(p2, p0)));
        if !a.is_finite() {
            return Err(bc_err("tr area"));
        }
        for mid in [m0, m1, m2] {
            add_f(&mut rhs, nn, mid, tr.traction_pa.map(|v| v * a / 3.0))?;
        }
    }
    if lds.gravity.iter().any(|v| !v.is_finite()) {
        return Err(bc_err("gravity"));
    }
    if mat.density_kg_m3 > 0.0 && lds.gravity.iter().any(|&v| v.abs() > 0.0) {
        for (ei, &el) in m.elements.iter().enumerate() {
            let pts = elem_pts(m, ei, el)?;
            for l in c3d10_gauss_points() {
                let (sh, dn) = c3d10_shape_and_nat_grads(l);
                let sc = mat.density_kg_m3
                    * C3D10_GAUSS_WEIGHT
                    * physical_grads_and_det(&pts, &dn, ei)?.0;
                for (&ni, &nv) in el.iter().zip(&sh) {
                    add_f(&mut rhs, nn, ni, lds.gravity.map(|g| sc * nv * g))?;
                }
            }
        }
    }
    Ok(rhs)
}
fn build_fixed(nn: usize, loads: &LoadCase) -> Result<Vec<Option<f64>>, TetError> {
    let (mut fix, mut cnt) = (vec![None; nn * 3], 0usize);
    for bc in &loads.fixed {
        if bc.node >= nn {
            return Err(bc_err("bc node"));
        }
        if !bc.value.is_finite() {
            return Err(bc_err("bc nan"));
        }
        if let Some(s) = fix.get_mut(3 * bc.node + bc.dof.index()) {
            if s.is_none() {
                cnt += 1;
            }
            *s = Some(bc.value);
        }
    }
    if cnt == 0 {
        return Err(TetError::NoFixedDofs);
    }
    Ok(fix)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    let (mut s, mut rm) = ([0.0; 4], 0.0);
    let ((ac, ar), (bc, br)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    for (x, y) in ac.iter().zip(bc) {
        for ((sk, &xk), &yk) in s.iter_mut().zip(x).zip(y) {
            *sk = xk.mul_add(yk, *sk);
        }
    }
    for (&x, &y) in ar.iter().zip(br) {
        rm = x.mul_add(y, rm);
    }
    ((s[0] + s[1]) + (s[2] + s[3])) + rm
}
fn pcg(
    k: &CsrMatrix,
    f: &[f64],
    fix: &[Option<f64>],
    cfg: SolverConfig,
) -> Result<(Vec<f64>, usize, f64), TetError> {
    let (mut u, mut id, mut r) = (vec![0.0; k.n], vec![0.0; k.n], vec![0.0; k.n]);
    for (i, (&fx, &d)) in fix.iter().zip(&k.diag).enumerate() {
        if let Some(v) = fx {
            if let Some(x) = u.get_mut(i) {
                *x = v;
            }
        } else if !d.is_finite() || d <= 0.0 {
            return Err(TetError::NonPositiveDiagonal { dof: i });
        } else if let Some(x) = id.get_mut(i) {
            *x = 1.0 / d;
        }
    }
    k.matvec(&u, &mut r);
    let mut fn2 = 0.0_f64;
    for ((ri, &fi), fx) in r.iter_mut().zip(f).zip(fix) {
        if fx.is_some() {
            *ri = 0.0;
        } else {
            *ri = fi - *ri;
            fn2 = fi.mul_add(fi, fn2);
        }
    }
    let (r0, rn) = (dot(&r, &r).sqrt(), dot(&r, &r).sqrt().max(fn2.sqrt()));
    let tol = cfg.abs_tol.max(cfg.rel_tol * rn);
    if r0 <= tol {
        return Ok((u, 0, if rn > 0.0 { r0 / rn } else { 0.0 }));
    }
    let mut z: Vec<f64> = r.iter().zip(&id).map(|(&a, &b)| a * b).collect();
    let (mut p, mut ap, mut rz) = (z.clone(), vec![0.0; k.n], dot(&r, &z));
    for it in 1..=cfg.max_iterations {
        k.matvec(&p, &mut ap);
        for (a, fx) in ap.iter_mut().zip(fix) {
            if fx.is_some() {
                *a = 0.0;
            }
        }
        let pap = dot(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 {
            return Err(TetError::NonPositiveDiagonal { dof: it });
        }
        let al = rz / pap;
        for ((ui, &pi), (ri, &ai)) in u.iter_mut().zip(&p).zip(r.iter_mut().zip(&ap)) {
            *ui = al.mul_add(pi, *ui);
            *ri = (-al).mul_add(ai, *ri);
        }
        let rn2 = dot(&r, &r).sqrt();
        if !rn2.is_finite() {
            return Err(TetError::NonFiniteResult);
        }
        if rn2 <= tol {
            return Ok((u, it, if rn > 0.0 { rn2 / rn } else { rn2 }));
        }
        for (zi, (&ri, &di)) in z.iter_mut().zip(r.iter().zip(&id)) {
            *zi = ri * di;
        }
        let rzn = dot(&r, &z);
        let be = if rz.abs() > 0.0 { rzn / rz } else { 0.0 };
        for (pi, &zi) in p.iter_mut().zip(&z) {
            *pi = be.mul_add(*pi, zi);
        }
        rz = rzn;
    }
    Err(TetError::DidNotConverge {
        iterations: cfg.max_iterations,
        relative_residual: dot(&r, &r).sqrt() / rn.max(1.0e-30),
    })
}

struct Rec {
    gp: Vec<[CauchyStress; 4]>,
    avg: Vec<CauchyStress>,
    evm: Vec<f64>,
    nd: Vec<CauchyStress>,
    nvm: Vec<f64>,
}

fn add_s(ns: &mut [[f64; 6]], nc: &mut [f64], ni: usize, v: [f64; 6]) {
    if let (Some(s), Some(c)) = (ns.get_mut(ni), nc.get_mut(ni)) {
        for (d, x) in s.iter_mut().zip(v) {
            *d += x;
        }
        *c += 1.0;
    }
}

fn recover(m: &MeshC3d10, disps: &[[f64; 3]], lam: f64, mu: f64) -> Result<Rec, TetError> {
    let (nn, ne, gps, s5) = (
        m.nodes.len(),
        m.elements.len(),
        c3d10_gauss_points(),
        5.0_f64.sqrt(),
    );
    let (ws, wo, mu2) = ((3.0 * s5 + 1.0) / 4.0, (1.0 - s5) / 4.0, 2.0 * mu);
    let (mut gp, mut avg, mut evm, mut ns, mut nc) = (
        Vec::with_capacity(ne),
        Vec::with_capacity(ne),
        Vec::with_capacity(ne),
        vec![[0.0; 6]; nn],
        vec![0.0; nn],
    );
    for (ei, &el) in m.elements.iter().enumerate() {
        let (pts, ue) = (
            elem_pts(m, ei, el)?,
            el.map(|ni| disps.get(ni).copied().unwrap_or([0.0; 3])),
        );
        let (mut gs, mut aa) = ([CauchyStress::default(); 4], [0.0; 6]);
        for (dst, &l) in gs.iter_mut().zip(&gps) {
            let (_, g) = physical_grads_and_det(&pts, &c3d10_shape_and_nat_grads(l).1, ei)?;
            let mut e = [0.0; 6];
            for (&[bx, by, bz], &[ux, uy, uz]) in g.iter().zip(&ue) {
                e[0] = bx.mul_add(ux, e[0]);
                e[1] = by.mul_add(uy, e[1]);
                e[2] = bz.mul_add(uz, e[2]);
                e[3] = by.mul_add(ux, bx.mul_add(uy, e[3]));
                e[4] = bz.mul_add(uy, by.mul_add(uz, e[4]));
                e[5] = bz.mul_add(ux, bx.mul_add(uz, e[5]));
            }
            let tr = e[0] + e[1] + e[2];
            *dst = CauchyStress {
                xx: lam.mul_add(tr, mu2 * e[0]),
                yy: lam.mul_add(tr, mu2 * e[1]),
                zz: lam.mul_add(tr, mu2 * e[2]),
                xy: mu * e[3],
                yz: mu * e[4],
                zx: mu * e[5],
            };
            for (a, v) in aa.iter_mut().zip(dst.as_array()) {
                *a += 0.25 * v;
            }
        }
        let a_s = CauchyStress::from_array(aa);
        evm.push(a_s.von_mises());
        avg.push(a_s);
        gp.push(gs);
        let cs: [[f64; 6]; 4] = std::array::from_fn(|ci| {
            let mut ca = [0.0; 6];
            for (gi, gsi) in gs.iter().enumerate() {
                for (a, v) in ca.iter_mut().zip(gsi.as_array()) {
                    *a = (if gi == ci { ws } else { wo }).mul_add(v, *a);
                }
            }
            if let Some(&ni) = el.get(ci) {
                add_s(&mut ns, &mut nc, ni, ca);
            }
            ca
        });
        for (mi, &(c0, c1)) in MIDS.iter().enumerate() {
            if let (Some(&ni), Some(s0), Some(s1)) = (el.get(4 + mi), cs.get(c0), cs.get(c1)) {
                let mut md = [0.0; 6];
                for ((d, &x), &y) in md.iter_mut().zip(s0).zip(s1) {
                    *d = 0.5 * (x + y);
                }
                add_s(&mut ns, &mut nc, ni, md);
            }
        }
    }
    let (mut nd, mut nvm) = (Vec::with_capacity(nn), Vec::with_capacity(nn));
    for (s, &c) in ns.iter().zip(&nc) {
        let cs = CauchyStress::from_array(s.map(|x| if c > 0.0 { x / c } else { 0.0 }));
        nvm.push(cs.von_mises());
        nd.push(cs);
    }
    Ok(Rec {
        gp,
        avg,
        evm,
        nd,
        nvm,
    })
}

pub fn solve_c3d10(
    m: &MeshC3d10,
    mat: SolidMaterial,
    lds: &LoadCase,
    cfg: SolverConfig,
) -> Result<C3d10Solution, TetError> {
    let (fix, f_ext, k) = (
        build_fixed(m.nodes.len(), lds)?,
        assemble_rhs(m, mat, lds)?,
        assemble_c3d10_stiffness(m, mat)?,
    );
    let (u, iterations, relative_residual) = pcg(&k, &f_ext, &fix, cfg)?;
    let (mut ku, mut rf) = (vec![0.0; k.n], vec![0.0; k.n]);
    k.matvec(&u, &mut ku);
    for ((r, &kui), ((&fi, &fx), &ui)) in rf.iter_mut().zip(&ku).zip(f_ext.iter().zip(&fix).zip(&u))
    {
        if fx.is_some() {
            *r = kui - fi;
        }
        if !kui.is_finite() || !ui.is_finite() {
            return Err(TetError::NonFiniteResult);
        }
    }
    let sum3 = |v: &[f64]| {
        v.as_chunks::<3>()
            .0
            .iter()
            .fold([0.0; 3], |t, &x| [t[0] + x[0], t[1] + x[1], t[2] + x[2]])
    };
    let (fa, fr) = (sum3(&f_ext), sum3(&rf));
    let fsc = norm3(fa).max(norm3(fr));
    let equilibrium_rel_err = if fsc > 0.0 {
        norm3([fa[0] + fr[0], fa[1] + fr[1], fa[2] + fr[2]]) / fsc
    } else {
        0.0
    };
    let (strain_energy, work_done) = (0.5 * dot(&u, &ku), 0.5 * (dot(&u, &f_ext) + dot(&u, &rf)));
    let esc = strain_energy.abs().max(work_done.abs());
    let energy_rel_err = if esc > 0.0 {
        (strain_energy - work_done).abs() / esc
    } else {
        0.0
    };
    let (displacements, reactions) = (
        u.as_chunks::<3>().0.to_vec(),
        rf.as_chunks::<3>().0.to_vec(),
    );
    let max_displacement_m = displacements.iter().map(|&d| norm3(d)).fold(0.0, f64::max);
    let (lam, mu) = mat.lame_constants();
    let rec = recover(m, &displacements, lam, mu)?;
    let max_von_mises_pa = rec.nvm.iter().copied().fold(0.0, f64::max);
    let min_safety_factor = if max_von_mises_pa > 0.0 {
        mat.yield_strength_pa / max_von_mises_pa
    } else {
        f64::INFINITY
    };
    Ok(C3d10Solution {
        displacements,
        reactions,
        total_applied_force: fa,
        total_reaction_force: fr,
        equilibrium_rel_err,
        strain_energy,
        work_done,
        energy_rel_err,
        iterations,
        relative_residual,
        converged: true,
        element_gauss_stresses: rec.gp,
        element_stress: rec.avg,
        element_vm_pa: rec.evm,
        nodal_stress: rec.nd,
        nodal_vm_pa: rec.nvm,
        max_displacement_m,
        max_von_mises_pa,
        min_safety_factor,
    })
}

pub fn export_calculix_inp(
    m: &MeshC3d10,
    mat: SolidMaterial,
    lds: &LoadCase,
    title: &str,
) -> Result<String, TetError> {
    mat.validate()?;
    if m.nodes.is_empty() || m.elements.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    let (fix, rhs, e) = (
        build_fixed(m.nodes.len(), lds)?,
        assemble_rhs(m, mat, lds)?,
        |_err| TetError::NonFiniteResult,
    );
    let mut o = format!(
        "*HEADING\n{}\n*NODE\n",
        if title.trim().is_empty() {
            "ARC C3D10 STUDY"
        } else {
            title.trim()
        }
    );
    for (i, &[x, y, z]) in m.nodes.iter().enumerate() {
        writeln!(o, "{}, {x:.12e}, {y:.12e}, {z:.12e}", i + 1).map_err(e)?;
    }
    o.push_str("*ELEMENT, TYPE=C3D10, ELSET=EALL\n");
    let join = |s: &[usize]| {
        s.iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    for (ei, el) in m.elements.iter().enumerate() {
        writeln!(o, "{}, {}", ei + 1, join(&el.map(|n| n + 1))).map_err(e)?;
    }
    writeln!(o,"*MATERIAL, NAME=MAT1\n*ELASTIC\n{:.12e}, {:.12e}\n*SOLID SECTION, ELSET=EALL, MATERIAL=MAT1\n*NSET, NSET=FIX",mat.youngs_modulus_pa,mat.poisson_ratio).map_err(e)?;
    let mut fnids: Vec<usize> = lds.fixed.iter().map(|b| b.node + 1).collect();
    fnids.sort_unstable();
    fnids.dedup();
    for ch in fnids.chunks(8) {
        writeln!(o, "{}", join(ch)).map_err(e)?;
    }
    o.push_str("*STEP\n*STATIC\n*BOUNDARY\n");
    for b in &lds.fixed {
        writeln!(
            o,
            "{}, {d}, {d}, {:.12e}",
            b.node + 1,
            b.value,
            d = b.dof.index() + 1
        )
        .map_err(e)?;
    }
    o.push_str("*CLOAD\n");
    for (i, &fv) in rhs.iter().enumerate() {
        if fix.get(i).copied().flatten().is_none() && fv.abs() > 0.0 {
            writeln!(o, "{}, {}, {fv:.12e}", i / 3 + 1, i % 3 + 1).map_err(e)?;
        }
    }
    o.push_str("*NODE FILE\nU\n*EL FILE\nS\n*END STEP\n");
    Ok(o)
}

#[cfg(test)]
#[path = "c3d10.test.rs"]
mod tests;
