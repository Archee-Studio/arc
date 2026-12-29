use arc_kernel::physics::{
    ConservationNetwork, CsrMatrix, DirichletNode, FlowSource, NetworkBranch, PortPair,
    solve_modes, solve_network,
};
use arc_kernel::units::Dims;

use crate::error::SimError;
use crate::solver_ir::{
    CandidateSolution, ProblemForm, ProblemIr, ProblemPayload, SolverBackend, check_row, f_le,
    fin, fin1, fs_le, norm_f, oe, spec, u_le, us_le, we,
};
pub use crate::solver_subprocess::{SUBPROCESS_STDOUT_LIMIT, SubprocessSolverBackend};
use crate::solver_wire::{csv, parse_csv_f64, parse_csv_usize};

pub const BUILTIN_FLOW_KIND: &str = "arc.builtin.flow";
pub const BUILTIN_EIGEN_KIND: &str = "arc.builtin.eigen";

#[derive(Debug, Clone, PartialEq)]
pub struct FlowNetworkSystem {
    pub n_nodes: usize,
    pub port_pair: PortPair,
    pub branches: Vec<NetworkBranch>,
    pub fixed_nodes: Vec<DirichletNode>,
    pub flow_sources: Vec<FlowSource>,
}

impl FlowNetworkSystem {
    pub fn check(&self) -> Result<(), SimError> {
        if self.n_nodes == 0 { return Err(spec("n_nodes", "empty")); }
        if !self.port_pair.is_power_conjugate() { return Err(spec("port_pair", "non_conjugate")); }
        for b in &self.branches {
            if b.n0 >= self.n_nodes || b.n1 >= self.n_nodes { return Err(spec("branches", "oob")); }
            if !b.conductance.is_finite() || b.conductance <= 0.0 { return Err(spec("conductance", "invalid")); }
        }
        let mut seen = vec![None::<f64>; self.n_nodes];
        for bc in &self.fixed_nodes {
            if bc.node >= self.n_nodes { return Err(spec("fixed_nodes", "oob")); }
            fin1(bc.effort, "effort")?;
            let slot = seen.get_mut(bc.node).ok_or_else(|| spec("fixed_nodes", "oob"))?;
            if slot.is_some() { return Err(spec("fixed_nodes", "duplicate node")); }
            *slot = Some(bc.effort);
        }
        for src in &self.flow_sources {
            if src.node >= self.n_nodes { return Err(spec("flow_sources", "oob")); }
            fin1(src.flow, "flow")?;
        }
        Ok(())
    }

    pub fn to_network(&self) -> Result<ConservationNetwork, SimError> {
        self.check()?;
        Ok(ConservationNetwork {
            n_nodes: self.n_nodes,
            port_pair: self.port_pair,
            branches: self.branches.clone(),
            fixed_nodes: self.fixed_nodes.clone(),
            flow_sources: self.flow_sources.clone(),
        })
    }

    pub fn verify_solution(&self, efforts: &[f64]) -> Result<(f64, f64), SimError> {
        self.check()?;
        if efforts.len() != self.n_nodes { return Err(spec("values", "len")); }
        fin(efforts, "values")?;
        let (mut is_fixed, mut fixed_val) = (vec![false; self.n_nodes], vec![0.0_f64; self.n_nodes]);
        for bc in &self.fixed_nodes {
            if let Some(flag) = is_fixed.get_mut(bc.node) { *flag = true; }
            if let Some(val) = fixed_val.get_mut(bc.node) { *val = bc.effort; }
        }
        let (mut bc_err, mut fixed_scale) = (0.0_f64, 0.0_f64);
        for (node, (&fixed, &target)) in is_fixed.iter().zip(&fixed_val).enumerate() {
            if fixed {
                let got = efforts.get(node).copied().ok_or_else(|| spec("values", "oob"))?;
                bc_err = bc_err.max((got - target).abs());
                fixed_scale = fixed_scale.max(target.abs());
            }
        }
        let mut injected = vec![0.0_f64; self.n_nodes];
        for src in &self.flow_sources {
            if let Some(slot) = injected.get_mut(src.node) { *slot += src.flow; }
        }
        let (mut rhs, mut net_flow) = (injected.clone(), injected);
        for b in &self.branches {
            let e0 = efforts.get(b.n0).copied().ok_or_else(|| spec("values", "oob"))?;
            let e1 = efforts.get(b.n1).copied().ok_or_else(|| spec("values", "oob"))?;
            let flow = b.conductance * (e0 - e1);
            if let Some(s) = net_flow.get_mut(b.n0) { *s -= flow; }
            if let Some(s) = net_flow.get_mut(b.n1) { *s += flow; }
            let f0 = is_fixed.get(b.n0).copied().unwrap_or(false);
            let f1 = is_fixed.get(b.n1).copied().unwrap_or(false);
            if !f0 && f1
                && let Some(r) = rhs.get_mut(b.n0)
            {
                *r += b.conductance * fixed_val.get(b.n1).copied().unwrap_or(0.0);
            } else if f0 && !f1
                && let Some(r) = rhs.get_mut(b.n1)
            {
                *r += b.conductance * fixed_val.get(b.n0).copied().unwrap_or(0.0);
            }
        }
        let (mut res_norm, mut rhs_norm, mut max_cons) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (node, &fixed) in is_fixed.iter().enumerate() {
            if fixed { continue; }
            let nf = net_flow.get(node).copied().unwrap_or(0.0);
            res_norm = res_norm.hypot(nf);
            rhs_norm = rhs_norm.hypot(rhs.get(node).copied().unwrap_or(0.0));
            max_cons = max_cons.max(nf.abs());
        }
        let lin_res = (res_norm / rhs_norm.max(1.0)).max(bc_err / fixed_scale.max(1.0));
        fin1(lin_res, "residual")?;
        fin1(max_cons, "conservation_error")?;
        Ok((lin_res, max_cons))
    }

    pub(crate) fn write_canonical(&self, out: &mut Vec<u8>) {
        out.push(2);
        u_le(out, self.n_nodes);
        out.extend_from_slice(&self.port_pair.effort.to_le_bytes());
        out.extend_from_slice(&self.port_pair.flow.to_le_bytes());
        u_le(out, self.branches.len());
        for b in &self.branches { u_le(out, b.n0); u_le(out, b.n1); f_le(out, b.conductance); }
        u_le(out, self.fixed_nodes.len());
        for bc in &self.fixed_nodes { u_le(out, bc.node); f_le(out, bc.effort); }
        u_le(out, self.flow_sources.len());
        for src in &self.flow_sources { u_le(out, src.node); f_le(out, src.flow); }
    }

    pub(crate) fn encode_wire(&self) -> Result<String, SimError> {
        self.check()?;
        let branches = self.branches.iter()
            .map(|b| Ok(format!("{}:{}:{}", b.n0, b.n1, norm_f(b.conductance, "conductance")?)))
            .collect::<Result<Vec<_>, SimError>>()?.join(",");
        let fixed = self.fixed_nodes.iter()
            .map(|bc| Ok(format!("{}:{}", bc.node, norm_f(bc.effort, "effort")?)))
            .collect::<Result<Vec<_>, SimError>>()?.join(",");
        let sources = self.flow_sources.iter()
            .map(|s| Ok(format!("{}:{}", s.node, norm_f(s.flow, "flow")?)))
            .collect::<Result<Vec<_>, SimError>>()?.join(",");
        Ok(format!(
            "payload_kind=conservation_flow\nn_nodes={}\nport_effort={}\nport_flow={}\nbranches={branches}\nfixed_nodes={fixed}\nflow_sources={sources}\n",
            self.n_nodes, csv(&self.port_pair.effort.0), csv(&self.port_pair.flow.0),
        ))
    }
}

pub(crate) fn parse_flow_wire(
    n_nodes: Option<usize>, port_effort: Option<Dims>, port_flow: Option<Dims>,
    branches: Option<Vec<NetworkBranch>>, fixed_nodes: Option<Vec<DirichletNode>>, flow_sources: Option<Vec<FlowSource>>,
) -> Result<FlowNetworkSystem, SimError> {
    let port_pair = PortPair::new(port_effort.ok_or_else(|| we("port_effort"))?, port_flow.ok_or_else(|| we("port_flow"))?)
        .map_err(|e| we(e.to_string()))?;
    let sys = FlowNetworkSystem {
        n_nodes: n_nodes.ok_or_else(|| we("n_nodes"))?, port_pair,
        branches: branches.ok_or_else(|| we("branches"))?,
        fixed_nodes: fixed_nodes.ok_or_else(|| we("fixed_nodes"))?,
        flow_sources: flow_sources.ok_or_else(|| we("flow_sources"))?,
    };
    sys.check()?;
    Ok(sys)
}

#[derive(Debug, Clone, PartialEq)]
pub struct EigenSystem {
    pub n: usize,
    pub k_row_ptr: Vec<usize>,
    pub k_col_idx: Vec<usize>,
    pub k_values: Vec<f64>,
    pub m_diag: Vec<f64>,
    pub constrained_dofs: Vec<usize>,
    pub n_modes: usize,
}

impl EigenSystem {
    pub fn check(&self) -> Result<(), SimError> {
        if self.n == 0 { return Err(spec("n", "empty")); }
        let p = self.n.checked_add(1).ok_or_else(|| spec("n", "overflow"))?;
        if self.k_row_ptr.len() != p
            || self.k_row_ptr.first().copied() != Some(0)
            || self.k_row_ptr.last().copied() != Some(self.k_values.len())
            || self.k_col_idx.len() != self.k_values.len()
            || self.m_diag.len() != self.n
        { return Err(spec("eigen", "len")); }
        fin(&self.k_values, "k_values")?;
        fin(&self.m_diag, "m_diag")?;
        let mut is_fixed = vec![false; self.n];
        for &d in &self.constrained_dofs {
            if d >= self.n { return Err(spec("constrained_dofs", "oob")); }
            if let Some(flag) = is_fixed.get_mut(d) { *flag = true; }
        }
        let mut n_free = 0_usize;
        for (&fixed, &m) in is_fixed.iter().zip(&self.m_diag) {
            if !fixed {
                if m <= 0.0 { return Err(spec("m_diag", "non_positive")); }
                n_free = n_free.saturating_add(1);
            }
        }
        if self.n_modes == 0 || self.n_modes > n_free { return Err(spec("n_modes", "range")); }
        if !self.to_csr()?.is_symmetric(1e-9).map_err(|e| spec("eigen", e.to_string()))? {
            return Err(spec("eigen", "asymmetric"));
        }
        Ok(())
    }

    fn row(&self, r: usize) -> Result<(&[usize], &[f64]), SimError> {
        let (s, e) = check_row(&self.k_row_ptr, r, self.k_values.len())?;
        self.k_col_idx.get(s..e).zip(self.k_values.get(s..e)).ok_or_else(|| spec("k_col_idx", "oob"))
    }

    pub fn to_csr(&self) -> Result<CsrMatrix, SimError> {
        let mut t = Vec::with_capacity(self.k_values.len());
        for r in 0..self.n {
            let (cs, vs) = self.row(r)?;
            for (&c, &v) in cs.iter().zip(vs) {
                if c >= self.n { return Err(spec("k_col_idx", "oob")); }
                t.push((r, c, v));
            }
        }
        CsrMatrix::from_triplets(self.n, self.n, &t).map_err(|e| spec("eigen", e.to_string()))
    }

    pub fn verify_solution(&self, values: &[f64]) -> Result<(f64, f64), SimError> {
        self.check()?;
        let stride = self.n.checked_add(1).ok_or_else(|| spec("n", "overflow"))?;
        let expected = self.n_modes.checked_mul(stride).ok_or_else(|| spec("n_modes", "overflow"))?;
        if values.len() != expected { return Err(spec("values", "len")); }
        fin(values, "values")?;
        let mut is_fixed = vec![false; self.n];
        for &d in &self.constrained_dofs { if let Some(flag) = is_fixed.get_mut(d) { *flag = true; } }
        let (mut modes, mut max_res) = (Vec::with_capacity(self.n_modes), 0.0_f64);
        for chunk in values.chunks_exact(stride) {
            let Some((&lambda, v)) = chunk.split_first() else { return Err(spec("values", "chunk")); };
            if !lambda.is_finite() || lambda < 0.0 { return Err(oe("solver_ir", "negative or non-finite eigenvalue")); }
            let (mut v_norm, mut m_norm_sq, mut bc_abs) = (0.0_f64, 0.0_f64, 0.0_f64);
            for (i, &vi) in v.iter().enumerate() {
                v_norm = v_norm.hypot(vi);
                if is_fixed.get(i).copied().unwrap_or(false) { bc_abs = bc_abs.max(vi.abs()); }
                else { m_norm_sq += self.m_diag.get(i).copied().unwrap_or(0.0) * vi * vi; }
            }
            if !v_norm.is_finite() || v_norm <= 0.0 || !m_norm_sq.is_finite() || m_norm_sq <= 0.0 {
                return Err(oe("solver_ir", "zero eigenvector"));
            }
            let (mut kv_norm, mut diff_norm) = (0.0_f64, 0.0_f64);
            for r in 0..self.n {
                if is_fixed.get(r).copied().unwrap_or(false) { continue; }
                let (cs, vs) = self.row(r)?;
                let mut kv_r = 0.0_f64;
                for (&c, &val) in cs.iter().zip(vs) {
                    if !is_fixed.get(c).copied().unwrap_or(false) { kv_r += val * v.get(c).copied().unwrap_or(0.0); }
                }
                let mv_r = self.m_diag.get(r).copied().unwrap_or(0.0) * v.get(r).copied().unwrap_or(0.0);
                kv_norm = kv_norm.hypot(kv_r);
                diff_norm = diff_norm.hypot(kv_r - lambda * mv_r);
            }
            let rayleigh = if kv_norm == 0.0 { diff_norm } else { diff_norm / kv_norm };
            let bc_rel = bc_abs / v_norm;
            fin1(rayleigh, "residual")?;
            fin1(bc_rel, "bc_residual")?;
            max_res = max_res.max(rayleigh).max(bc_rel);
            modes.push((v, m_norm_sq.sqrt()));
        }
        let mut max_ortho = 0.0_f64;
        for (i, &(vi, ni)) in modes.iter().enumerate() {
            for &(vj, nj) in modes.iter().skip(i.saturating_add(1)) {
                let mut proj = 0.0_f64;
                for (k, (&fixed, &mk)) in is_fixed.iter().zip(&self.m_diag).enumerate() {
                    if !fixed { proj += mk * vi.get(k).copied().unwrap_or(0.0) * vj.get(k).copied().unwrap_or(0.0); }
                }
                let ortho = proj.abs() / (ni * nj);
                fin1(ortho, "conservation_error")?;
                max_ortho = max_ortho.max(ortho);
            }
        }
        Ok((max_res, max_ortho))
    }

    pub(crate) fn write_canonical(&self, out: &mut Vec<u8>) {
        out.push(3);
        u_le(out, self.n);
        us_le(out, &self.k_row_ptr);
        us_le(out, &self.k_col_idx);
        fs_le(out, &self.k_values);
        fs_le(out, &self.m_diag);
        us_le(out, &self.constrained_dofs);
        u_le(out, self.n_modes);
    }

    pub(crate) fn encode_wire(&self) -> Result<String, SimError> {
        self.check()?;
        Ok(format!(
            "payload_kind=eigen\nn={}\nrow_ptr={}\ncol_idx={}\nvalues={}\nm_diag={}\nconstrained_dofs={}\nn_modes={}\n",
            self.n, csv(&self.k_row_ptr), csv(&self.k_col_idx), csv(&self.k_values),
            csv(&self.m_diag), csv(&self.constrained_dofs), self.n_modes,
        ))
    }
}

pub(crate) fn parse_eigen_wire(
    n: Option<usize>, row_ptr: Option<&str>, col_idx: Option<&str>, values: Option<&str>,
    m_diag: Option<&str>, constrained: Option<&str>, n_modes: Option<usize>,
) -> Result<EigenSystem, SimError> {
    let sys = EigenSystem {
        n: n.ok_or_else(|| we("n"))?,
        k_row_ptr: parse_csv_usize(row_ptr.ok_or_else(|| we("row_ptr"))?)?,
        k_col_idx: parse_csv_usize(col_idx.ok_or_else(|| we("col_idx"))?)?,
        k_values: parse_csv_f64(values.ok_or_else(|| we("values"))?)?,
        m_diag: parse_csv_f64(m_diag.ok_or_else(|| we("m_diag"))?)?,
        constrained_dofs: parse_csv_usize(constrained.ok_or_else(|| we("constrained_dofs"))?)?,
        n_modes: n_modes.ok_or_else(|| we("n_modes"))?,
    };
    sys.check()?;
    Ok(sys)
}

#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltInFlowSolver;
impl SolverBackend for BuiltInFlowSolver {
    fn kind(&self) -> &str { BUILTIN_FLOW_KIND }
    fn supports(&self, f: ProblemForm) -> bool { matches!(f, ProblemForm::ConservationFlow) }
    fn is_trusted(&self) -> bool { true }
    fn solve(&self, p: &ProblemIr) -> Result<CandidateSolution, SimError> {
        let ProblemPayload::ConservationFlow(ref s) = p.payload else { return Err(spec("payload", "conservation_flow")); };
        if p.form != ProblemForm::ConservationFlow { return Err(spec("form", p.form.as_str())); }
        let sol = solve_network(&s.to_network()?, p.tolerance, p.max_iterations)
            .map_err(|e| oe(BUILTIN_FLOW_KIND, e.to_string()))?;
        Ok(CandidateSolution {
            solver_kind: self.kind().into(), values: sol.efforts,
            reported_residual: sol.solve_report.relative_residual,
            conservation_error: sol.max_conservation_error, trusted: true,
        })
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltInEigenSolver;
impl SolverBackend for BuiltInEigenSolver {
    fn kind(&self) -> &str { BUILTIN_EIGEN_KIND }
    fn supports(&self, f: ProblemForm) -> bool { matches!(f, ProblemForm::Eigen) }
    fn is_trusted(&self) -> bool { true }
    fn solve(&self, p: &ProblemIr) -> Result<CandidateSolution, SimError> {
        let ProblemPayload::Eigen(ref s) = p.payload else { return Err(spec("payload", "eigen")); };
        if p.form != ProblemForm::Eigen { return Err(spec("form", p.form.as_str())); }
        s.check()?;
        let res = solve_modes(&s.to_csr()?, &s.m_diag, &s.constrained_dofs, s.n_modes, p.tolerance, p.max_iterations)
            .map_err(|e| oe(BUILTIN_EIGEN_KIND, e.to_string()))?;
        let mut values = Vec::with_capacity(res.modes.len().saturating_mul(s.n.saturating_add(1)));
        let mut max_r = 0.0_f64;
        for m in &res.modes {
            values.push(m.eigenvalue);
            values.extend_from_slice(&m.vector);
            max_r = max_r.max(m.rayleigh_residual);
        }
        Ok(CandidateSolution {
            solver_kind: self.kind().into(), values, reported_residual: max_r,
            conservation_error: 0.0, trusted: true,
        })
    }
}
