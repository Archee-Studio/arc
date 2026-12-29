use core::fmt;
use arc_physics::{CsrMatrix, VerificationCertificate, pcg_solve, seal_certificate_with_solution};
use arc_units::Dims;
use crate::error::SimError;
use crate::solver_backends::{BuiltInEigenSolver, BuiltInFlowSolver, EigenSystem, FlowNetworkSystem};
pub use crate::solver_wire::{
    decode_candidate_wire, decode_candidate_wire_bound, decode_problem_wire,
    encode_candidate_wire, encode_candidate_wire_with_digest, encode_problem_wire,
};

pub const PROBLEM_IR_DOMAIN: &[u8] = b"arc.sim.problem_ir.0.1.0";
pub const SOLVER_WIRE_FORMAT: &str = "arc.solver_wire.v1";
pub const BUILTIN_PCG_KIND: &str = "arc.builtin.pcg";
const HEX: &[u8; 16] = b"0123456789abcdef";

pub(crate) fn spec(field: &'static str, d: impl Into<String>) -> SimError { SimError::InvalidSpec { field, detail: d.into() } }
pub(crate) fn oe(backend: &'static str, d: impl Into<String>) -> SimError { SimError::InvalidOutput { backend, detail: d.into() } }
pub(crate) fn we(d: impl Into<String>) -> SimError { oe("solver_wire", d) }
pub(crate) fn u_le(o: &mut Vec<u8>, v: usize) { o.extend_from_slice(&u64::try_from(v).unwrap_or(u64::MAX).to_le_bytes()); }
pub(crate) fn f_le(o: &mut Vec<u8>, v: f64) { o.extend_from_slice(&(if v == 0.0 { 0.0 } else { v }).to_le_bytes()); }
pub(crate) fn b_le(o: &mut Vec<u8>, d: &[u8]) { u_le(o, d.len()); o.extend_from_slice(d); }
pub(crate) fn us_le(o: &mut Vec<u8>, xs: &[usize]) { u_le(o, xs.len()); for &x in xs { u_le(o, x); } }
pub(crate) fn fs_le(o: &mut Vec<u8>, xs: &[f64]) { u_le(o, xs.len()); for &x in xs { f_le(o, x); } }
pub(crate) fn fin1(v: f64, f: &'static str) -> Result<(), SimError> { if v.is_finite() { Ok(()) } else { Err(SimError::NonFinite { field: f, value: v }) } }
pub(crate) fn fin(xs: &[f64], f: &'static str) -> Result<(), SimError> { xs.iter().copied().try_for_each(|v| fin1(v, f)) }
pub(crate) fn norm_f(v: f64, f: &'static str) -> Result<f64, SimError> { fin1(v, f)?; Ok(if v == 0.0 { 0.0 } else { v }) }
pub(crate) fn to_hex(bs: &[u8]) -> String {
    let mut o = String::with_capacity(bs.len().saturating_mul(2));
    for &b in bs {
        if let (Some(&h), Some(&l)) = (HEX.get(usize::from(b >> 4)), HEX.get(usize::from(b & 15))) {
            o.push(char::from(h));
            o.push(char::from(l));
        }
    }
    o
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProblemForm { Algebraic, Elliptic, Eigen, DynamicsContact, ConservationFlow, ProofOpt }
impl ProblemForm {
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Algebraic => "algebraic", Self::Elliptic => "elliptic", Self::Eigen => "eigen",
            Self::DynamicsContact => "dynamics_contact", Self::ConservationFlow => "conservation_flow",
            Self::ProofOpt => "proof_opt",
        }
    }
    pub(crate) fn parse(s: &str) -> Result<Self, SimError> {
        match s {
            "algebraic" => Ok(Self::Algebraic), "elliptic" => Ok(Self::Elliptic), "eigen" => Ok(Self::Eigen),
            "dynamics_contact" => Ok(Self::DynamicsContact), "conservation_flow" => Ok(Self::ConservationFlow),
            "proof_opt" => Ok(Self::ProofOpt), _ => Err(we("form")),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EllipticSystem {
    pub n: usize, pub row_ptr: Vec<usize>, pub col_idx: Vec<usize>, pub values: Vec<f64>, pub rhs: Vec<f64>,
}
pub(crate) fn check_row(ptr: &[usize], r: usize, nnz: usize) -> Result<(usize, usize), SimError> {
    let (Some(&s), Some(&e)) = (ptr.get(r), ptr.get(r.saturating_add(1))) else { return Err(spec("row_ptr", "oob")); };
    if s > e || e > nnz { return Err(spec("row_ptr", "range")); }
    Ok((s, e))
}
impl EllipticSystem {
    pub(crate) fn check(&self) -> Result<(), SimError> {
        let p = self.n.checked_add(1).ok_or_else(|| spec("n", "overflow"))?;
        if self.row_ptr.len() != p || self.row_ptr.first().copied() != Some(0) || self.row_ptr.last().copied() != Some(self.values.len()) {
            return Err(spec("row_ptr", "bad"));
        }
        if self.col_idx.len() != self.values.len() || self.rhs.len() != self.n { return Err(spec("elliptic", "len")); }
        fin(&self.values, "values")?;
        fin(&self.rhs, "rhs")
    }
    fn row(&self, r: usize) -> Result<(&[usize], &[f64]), SimError> {
        let (s, e) = check_row(&self.row_ptr, r, self.values.len())?;
        self.col_idx.get(s..e).zip(self.values.get(s..e)).ok_or_else(|| spec("col_idx", "oob"))
    }
    pub fn to_csr(&self) -> Result<CsrMatrix, SimError> {
        self.check()?;
        let mut t = Vec::with_capacity(self.values.len());
        for r in 0..self.n {
            let (cs, vs) = self.row(r)?;
            for (&c, &v) in cs.iter().zip(vs) {
                if c >= self.n { return Err(spec("col_idx", "oob")); }
                t.push((r, c, v));
            }
        }
        CsrMatrix::from_triplets(self.n, self.n, &t).map_err(|e| spec("matrix", e.to_string()))
    }
    pub fn relative_residual(&self, x: &[f64]) -> Result<f64, SimError> {
        self.check()?;
        if x.len() != self.n { return Err(spec("values", "len")); }
        fin(x, "values")?;
        let (mut res, mut rn) = (0.0_f64, 0.0_f64);
        for (r, &b) in self.rhs.iter().enumerate() {
            let (cs, vs) = self.row(r)?;
            let mut ax = 0.0_f64;
            for (&c, &v) in cs.iter().zip(vs) { ax += v * *x.get(c).ok_or_else(|| spec("col_idx", "oob"))?; }
            res = res.hypot(ax - b); rn = rn.hypot(b);
        }
        let rel = res / rn.max(1.0); fin1(rel, "residual")?; Ok(rel)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProblemPayload {
    Elliptic(EllipticSystem),
    ConservationFlow(FlowNetworkSystem),
    Eigen(EigenSystem),
    Opaque { format: String, bytes: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProblemIr {
    pub form: ProblemForm, pub name: String, pub tolerance: f64, pub max_iterations: usize,
    pub dim_tags: Vec<Dims>, pub payload: ProblemPayload,
}
impl ProblemIr {
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut o = Vec::from(PROBLEM_IR_DOMAIN);
        b_le(&mut o, self.form.as_str().as_bytes()); b_le(&mut o, self.name.as_bytes());
        f_le(&mut o, self.tolerance); u_le(&mut o, self.max_iterations); u_le(&mut o, self.dim_tags.len());
        for d in &self.dim_tags { o.extend_from_slice(&d.to_le_bytes()); }
        match &self.payload {
            ProblemPayload::Elliptic(s) => {
                o.push(0); u_le(&mut o, s.n);
                us_le(&mut o, &s.row_ptr); us_le(&mut o, &s.col_idx);
                fs_le(&mut o, &s.values); fs_le(&mut o, &s.rhs);
            }
            ProblemPayload::ConservationFlow(s) => s.write_canonical(&mut o),
            ProblemPayload::Eigen(s) => s.write_canonical(&mut o),
            ProblemPayload::Opaque { format, bytes } => { o.push(1); b_le(&mut o, format.as_bytes()); b_le(&mut o, bytes); }
        }
        o
    }
    #[must_use]
    pub fn digest(&self) -> [u8; 32] { *blake3::hash(&self.canonical_bytes()).as_bytes() }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CandidateSolution {
    pub solver_kind: String, pub values: Vec<f64>, pub reported_residual: f64,
    pub conservation_error: f64, pub trusted: bool,
}

pub trait SolverBackend {
    fn kind(&self) -> &str;
    fn supports(&self, form: ProblemForm) -> bool;
    fn is_trusted(&self) -> bool { false }
    fn solve(&self, problem: &ProblemIr) -> Result<CandidateSolution, SimError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedSolveReport {
    pub solution: CandidateSolution, pub certificate: VerificationCertificate,
    pub used_fallback: bool, pub rejected_solvers: Vec<String>,
}

pub fn verify_candidate(p: &ProblemIr, c: &CandidateSolution) -> Result<VerificationCertificate, SimError> {
    if c.solver_kind.trim().is_empty() { return Err(spec("solver_kind", "empty")); }
    fin(&c.values, "values")?;
    fin1(c.conservation_error, "conservation_error")?;
    let (res, cons) = match &p.payload {
        ProblemPayload::Elliptic(s) => (s.relative_residual(&c.values)?, c.conservation_error),
        ProblemPayload::ConservationFlow(s) => s.verify_solution(&c.values)?,
        ProblemPayload::Eigen(s) => s.verify_solution(&c.values)?,
        ProblemPayload::Opaque { .. } => {
            return Err(oe("solver_ir", "opaque payload has no independent residual verifier"));
        }
    };
    seal_certificate_with_solution(&c.solver_kind, &p.canonical_bytes(), &c.values, res, cons, p.tolerance, &p.dim_tags)
        .map_err(|e| oe("solver_ir", e.to_string()))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltInEllipticSolver;
impl SolverBackend for BuiltInEllipticSolver {
    fn kind(&self) -> &str { BUILTIN_PCG_KIND }
    fn supports(&self, f: ProblemForm) -> bool { matches!(f, ProblemForm::Elliptic) }
    fn is_trusted(&self) -> bool { true }
    fn solve(&self, p: &ProblemIr) -> Result<CandidateSolution, SimError> {
        let ProblemPayload::Elliptic(ref s) = p.payload else { return Err(spec("payload", "elliptic")); };
        if p.form != ProblemForm::Elliptic { return Err(spec("form", p.form.as_str())); }
        let r = pcg_solve(&s.to_csr()?, &s.rhs, p.tolerance, p.max_iterations).map_err(|e| oe(BUILTIN_PCG_KIND, e.to_string()))?;
        Ok(CandidateSolution { solver_kind: self.kind().into(), values: r.solution, reported_residual: r.relative_residual, conservation_error: 0.0, trusted: true })
    }
}

pub struct SolverRegistry { backends: Vec<Box<dyn SolverBackend>> }
impl fmt::Debug for SolverRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut l = f.debug_list();
        for b in &self.backends { let _ = l.entry(&(b.kind(), b.is_trusted())); }
        l.finish()
    }
}
impl Default for SolverRegistry { fn default() -> Self { Self::new() } }
impl SolverRegistry {
    #[must_use] pub fn new() -> Self { Self { backends: Vec::new() } }
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut r = Self::new();
        r.register(Box::new(BuiltInEllipticSolver));
        r.register(Box::new(BuiltInFlowSolver));
        r.register(Box::new(BuiltInEigenSolver));
        r
    }
    pub fn register(&mut self, b: Box<dyn SolverBackend>) { self.backends.push(b); }
    #[must_use] pub fn len(&self) -> usize { self.backends.len() }
    #[must_use] pub fn is_empty(&self) -> bool { self.backends.is_empty() }
    pub fn solve_verified(&self, p: &ProblemIr) -> Result<VerifiedSolveReport, SimError> {
        let (mut rej, mut tried, mut last) = (Vec::new(), false, String::new());
        for b in &self.backends {
            if !b.supports(p.form) { continue; }
            tried = true;
            let cand = match b.solve(p) { Ok(c) => c, Err(e) => { rej.push(b.kind().into()); last = e.to_string(); continue; } };
            if cand.trusted != b.is_trusted() {
                rej.push(b.kind().into());
                last = format!("{} trust mismatch", b.kind());
                continue;
            }
            let cert = match verify_candidate(p, &cand) { Ok(c) => c, Err(e) => { rej.push(b.kind().into()); last = e.to_string(); continue; } };
            if cert.passed { return Ok(VerifiedSolveReport { solution: cand, certificate: cert, used_fallback: !rej.is_empty(), rejected_solvers: rej }); }
            last = format!("{} r={} c={}", b.kind(), cert.residual_norm, cert.conservation_error);
            rej.push(b.kind().into());
        }
        if !tried { return Err(SimError::BackendUnavailable { backend: "solver_ir", hint: format!("no {}", p.form.as_str()) }); }
        Err(oe("solver_ir", format!("rejected [{}]: {last}", rej.join(","))))
    }
}

#[cfg(test)]
mod tests {
    use arc_units::Dims;
    use super::{
        BUILTIN_PCG_KIND, BuiltInEllipticSolver, CandidateSolution, EllipticSystem, ProblemForm,
        ProblemIr, ProblemPayload, SolverBackend, SolverRegistry, verify_candidate,
    };
    use crate::error::SimError;
    fn ok(c: bool, m: &str) -> Result<(), String> { if c { Ok(()) } else { Err(m.into()) } }
    fn es(e: SimError) -> String { e.to_string() }
    fn spd() -> ProblemIr {
        ProblemIr {
            form: ProblemForm::Elliptic, name: "p1d".into(), tolerance: 1e-10, max_iterations: 64,
            dim_tags: vec![Dims::FORCE, Dims::LENGTH],
            payload: ProblemPayload::Elliptic(EllipticSystem {
                n: 3, row_ptr: vec![0, 2, 5, 7], col_idx: vec![0, 1, 0, 1, 2, 1, 2],
                values: vec![4.0, -1.0, -1.0, 4.0, -1.0, -1.0, 4.0], rhs: vec![3.0, 2.0, 3.0],
            }),
        }
    }
    struct Fake;
    impl SolverBackend for Fake {
        fn kind(&self) -> &str { "external.surrogate" }
        fn supports(&self, f: ProblemForm) -> bool { matches!(f, ProblemForm::Elliptic) }
        fn solve(&self, _p: &ProblemIr) -> Result<CandidateSolution, SimError> {
            Ok(CandidateSolution { solver_kind: "spoof".into(), values: vec![9.0, -5.0, 7.0], reported_residual: 0.0, conservation_error: 0.0, trusted: false })
        }
    }
    #[test]
    fn builtin_pcg_seals_cert() -> Result<(), String> {
        let p = spd(); let r = SolverRegistry::with_builtins().solve_verified(&p).map_err(es)?;
        ok(r.certificate.passed && !r.used_fallback && r.rejected_solvers.is_empty(), "flags")?;
        ok(r.solution.solver_kind == BUILTIN_PCG_KIND && r.certificate.digest_hex().len() == 64, "cert")?;
        ok(r.certificate.dim_tags == p.dim_tags && r.certificate.residual_norm <= p.tolerance, "tol")?;
        for &v in &r.solution.values { ok((v - 1.0).abs() < 1e-9, "sol")?; }
        let c1 = verify_candidate(&p, &r.solution).map_err(es)?;
        let mut alt = r.solution.clone(); alt.values = vec![1.0 + 1e-12, 1.0, 1.0];
        let c2 = verify_candidate(&p, &alt).map_err(es)?;
        ok(c1.digest != c2.digest, "solution digest bound")
    }
    #[test]
    fn surrogate_rejected_falls_back() -> Result<(), String> {
        let p = spd(); let c = verify_candidate(&p, &Fake.solve(&p).map_err(es)?).map_err(es)?;
        ok(!c.passed && c.residual_norm > 1.0, "caught")?;
        let mut reg = SolverRegistry::new(); reg.register(Box::new(Fake)); reg.register(Box::new(BuiltInEllipticSolver));
        let r = reg.solve_verified(&p).map_err(es)?;
        ok(r.certificate.passed && r.used_fallback && r.solution.solver_kind == BUILTIN_PCG_KIND, "fb")?;
        ok(r.rejected_solvers == vec!["external.surrogate".to_owned()], "rej uses backend kind")?;
        for &v in &r.solution.values { ok((v - 1.0).abs() < 1e-9, "sol")?; } Ok(())
    }
    #[test]
    fn opaque_fails_closed() -> Result<(), String> {
        let p = ProblemIr {
            form: ProblemForm::Algebraic, name: "op".into(), tolerance: 1e-6, max_iterations: 10,
            dim_tags: vec![], payload: ProblemPayload::Opaque { format: "bin".into(), bytes: vec![1, 2] },
        };
        let c = CandidateSolution { solver_kind: "ext".into(), values: vec![0.0], reported_residual: 0.0, conservation_error: 0.0, trusted: false };
        ok(verify_candidate(&p, &c).is_err(), "opaque must fail closed")
    }
}
