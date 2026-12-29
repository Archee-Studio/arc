use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::error::SimError;
use crate::solver_ir::{CandidateSolution, ProblemForm, ProblemIr, SolverBackend, oe};
use crate::solver_wire::{decode_candidate_wire_opt_bound, encode_problem_wire};

pub const SUBPROCESS_STDOUT_LIMIT: usize = 4 * 1024 * 1024;
const SUBPROCESS_STDERR_LIMIT: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubprocessSolverBackend {
    kind: String,
    program: PathBuf,
    args: Vec<String>,
    supported_forms: Vec<ProblemForm>,
    stdout_limit: usize,
}

impl SubprocessSolverBackend {
    #[must_use]
    pub fn new(
        kind: impl Into<String>,
        program: impl Into<PathBuf>,
        args: Vec<String>,
        supported_forms: Vec<ProblemForm>,
    ) -> Self {
        Self {
            kind: kind.into(),
            program: program.into(),
            args,
            supported_forms,
            stdout_limit: SUBPROCESS_STDOUT_LIMIT,
        }
    }

    #[must_use]
    pub fn with_stdout_limit(mut self, limit: usize) -> Self {
        self.stdout_limit = limit.clamp(1, SUBPROCESS_STDOUT_LIMIT);
        self
    }
}

fn reap_child(child: &mut std::process::Child) {
    drop(child.kill());
    drop(child.wait());
}

impl SolverBackend for SubprocessSolverBackend {
    fn kind(&self) -> &str { &self.kind }
    fn supports(&self, form: ProblemForm) -> bool { self.supported_forms.contains(&form) }
    fn is_trusted(&self) -> bool { false }

    fn solve(&self, problem: &ProblemIr) -> Result<CandidateSolution, SimError> {
        let input = encode_problem_wire(problem)?;
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == ErrorKind::NotFound {
                    SimError::BackendUnavailable {
                        backend: "subprocess",
                        hint: format!("executable not found: {}", self.program.display()),
                    }
                } else {
                    oe("subprocess", format!("spawn failed: {e}"))
                }
            })?;
        let Some(mut stdin) = child.stdin.take() else {
            reap_child(&mut child);
            return Err(oe("subprocess", "missing stdin"));
        };
        let Some(stdout) = child.stdout.take() else {
            reap_child(&mut child);
            return Err(oe("subprocess", "missing stdout"));
        };
        let stderr = child.stderr.take();
        let cap_u64 = u64::try_from(self.stdout_limit).unwrap_or(u64::MAX);
        let mut out_bytes = Vec::new();
        let (read_res, err_bytes) = std::thread::scope(|scope| {
            let writer = scope.spawn(move || {
                if stdin.write_all(input.as_bytes()).is_ok() {
                    drop(stdin.flush());
                }
            });
            let err_reader = scope.spawn(move || {
                let mut buf = Vec::new();
                if let Some(se) = stderr {
                    let lim = u64::try_from(SUBPROCESS_STDERR_LIMIT).unwrap_or(u64::MAX);
                    drop(se.take(lim).read_to_end(&mut buf));
                }
                buf
            });
            let r = {
                let mut limited = stdout.take(cap_u64.saturating_add(1));
                limited.read_to_end(&mut out_bytes)
            };
            if r.is_err() || out_bytes.len() > self.stdout_limit {
                reap_child(&mut child);
            }
            drop(writer.join());
            let eb = err_reader.join().unwrap_or_default();
            (r, eb)
        });
        read_res.map_err(|e| oe("subprocess", format!("stdout read failed: {e}")))?;
        if out_bytes.len() > self.stdout_limit {
            return Err(oe("subprocess", "stdout exceeded 4 MiB limit"));
        }
        let exit = child.wait().map_err(|e| oe("subprocess", format!("wait failed: {e}")))?;
        if !exit.success() {
            let detail = String::from_utf8_lossy(&err_bytes).trim().to_owned();
            return Err(oe("subprocess", format!("exit {exit}: {detail}")));
        }
        let out_str = String::from_utf8(out_bytes).map_err(|e| oe("subprocess", e.to_string()))?;
        decode_candidate_wire_opt_bound(&out_str, &problem.digest())
    }
}

#[cfg(test)]
mod tests {
    use arc_kernel::physics::{DirichletNode, FlowSource, NetworkBranch, PortPair};
    use arc_kernel::units::Dims;

    use super::SubprocessSolverBackend;
    use crate::error::SimError;
    use crate::solver_backends::{
        BUILTIN_EIGEN_KIND, BUILTIN_FLOW_KIND, EigenSystem, FlowNetworkSystem,
    };
    #[cfg(unix)]
    use crate::solver_ir::{BuiltInEllipticSolver, SOLVER_WIRE_FORMAT, to_hex};
    use crate::solver_ir::{
        CandidateSolution, EllipticSystem, ProblemForm, ProblemIr, ProblemPayload, SolverBackend,
        SolverRegistry, decode_problem_wire, encode_problem_wire, verify_candidate,
    };

    fn ok(c: bool, m: &str) -> Result<(), String> { if c { Ok(()) } else { Err(m.into()) } }
    fn es(e: SimError) -> String { e.to_string() }

    fn flow_problem() -> ProblemIr {
        ProblemIr {
            form: ProblemForm::ConservationFlow, name: "divider".into(), tolerance: 1e-10,
            max_iterations: 64, dim_tags: vec![Dims::VOLTAGE, Dims::CURRENT],
            payload: ProblemPayload::ConservationFlow(FlowNetworkSystem {
                n_nodes: 3, port_pair: PortPair::electrical(),
                branches: vec![
                    NetworkBranch { n0: 0, n1: 1, conductance: 2.0 },
                    NetworkBranch { n0: 1, n1: 2, conductance: 2.0 },
                ],
                fixed_nodes: vec![
                    DirichletNode { node: 0, effort: 10.0 },
                    DirichletNode { node: 2, effort: 0.0 },
                ],
                flow_sources: vec![FlowSource { node: 1, flow: 0.0 }],
            }),
        }
    }

    fn eigen_problem() -> ProblemIr {
        ProblemIr {
            form: ProblemForm::Eigen, name: "2dof".into(), tolerance: 1e-9,
            max_iterations: 200, dim_tags: vec![Dims::FREQUENCY],
            payload: ProblemPayload::Eigen(EigenSystem {
                n: 3, k_row_ptr: vec![0, 1, 3, 5], k_col_idx: vec![0, 1, 2, 1, 2],
                k_values: vec![1.0, 2.0, -1.0, -1.0, 2.0], m_diag: vec![1.0, 1.0, 1.0],
                constrained_dofs: vec![0], n_modes: 2,
            }),
        }
    }

    fn scalar_elliptic() -> ProblemIr {
        ProblemIr {
            form: ProblemForm::Elliptic, name: "s".into(), tolerance: 1e-9, max_iterations: 16,
            dim_tags: vec![Dims::FORCE],
            payload: ProblemPayload::Elliptic(EllipticSystem {
                n: 1, row_ptr: vec![0, 1], col_idx: vec![0], values: vec![2.0], rhs: vec![4.0],
            }),
        }
    }

    #[test]
    fn flow_builtin_and_wire_and_kirchhoff_check() -> Result<(), String> {
        let p = flow_problem();
        ok(decode_problem_wire(&encode_problem_wire(&p).map_err(es)?).map_err(es)? == p, "flow rt")?;
        let r = SolverRegistry::with_builtins().solve_verified(&p).map_err(es)?;
        ok(r.certificate.passed && r.solution.solver_kind == BUILTIN_FLOW_KIND, "flow pass")?;
        ok((r.solution.values.get(1).copied().unwrap_or(0.0) - 5.0).abs() < 1e-10, "5V")?;
        let lie = CandidateSolution { solver_kind: "fake".into(), values: vec![10.0, 8.0, 0.0], reported_residual: 0.0, conservation_error: 0.0, trusted: false };
        let cert = verify_candidate(&p, &lie).map_err(es)?;
        ok(!cert.passed && cert.conservation_error > 1.0, "kirchhoff caught")
    }

    #[test]
    fn eigen_builtin_and_wire_and_duplicate_mode_check() -> Result<(), String> {
        let p = eigen_problem();
        ok(decode_problem_wire(&encode_problem_wire(&p).map_err(es)?).map_err(es)? == p, "eigen rt")?;
        let r = SolverRegistry::with_builtins().solve_verified(&p).map_err(es)?;
        ok(r.certificate.passed && r.solution.solver_kind == BUILTIN_EIGEN_KIND, "eigen pass")?;
        let l0 = r.solution.values.first().copied().unwrap_or(0.0);
        let l1 = r.solution.values.get(4).copied().unwrap_or(0.0);
        ok((l0 - 1.0).abs() < 1e-8 && (l1 - 3.0).abs() < 1e-8, "evals")?;
        let mut dup = r.solution.values.clone();
        let mode0: Vec<f64> = dup.iter().take(4).copied().collect();
        for (dst, src) in dup.iter_mut().skip(4).zip(mode0) { *dst = src; }
        let cand = CandidateSolution { solver_kind: "fake".into(), values: dup, reported_residual: 0.0, conservation_error: 0.0, trusted: false };
        let cert = verify_candidate(&p, &cand).map_err(es)?;
        ok(!cert.passed && cert.conservation_error > 0.5, "dup caught")
    }

    #[test]
    fn subprocess_missing_binary_errors_gracefully() -> Result<(), String> {
        let b = SubprocessSolverBackend::new("ext.missing", "/nonexistent/arc-solver-xyz", Vec::new(), vec![ProblemForm::Elliptic]);
        ok(!b.is_trusted(), "untrusted")?;
        ok(matches!(b.solve(&scalar_elliptic()), Err(SimError::BackendUnavailable { .. })), "unavail")
    }

    #[cfg(unix)]
    #[test]
    fn subprocess_sh_roundtrip_and_trust_spoof_rejection() -> Result<(), String> {
        let p = scalar_elliptic();
        let good_cmd = format!(
            "cat >/dev/null; printf 'wire={SOLVER_WIRE_FORMAT}\\nsolver_kind=ext.sh\\nvalues=2\\nreported_residual=0\\nconservation_error=0\\ntrusted=false\\nproblem_digest={}\\n'",
            to_hex(&p.digest())
        );
        let good = SubprocessSolverBackend::new("ext.sh", "/bin/sh", vec!["-c".into(), good_cmd], vec![ProblemForm::Elliptic]);
        let mut reg = SolverRegistry::new();
        reg.register(Box::new(good));
        let r = reg.solve_verified(&p).map_err(es)?;
        ok(r.certificate.passed && !r.used_fallback && r.solution.solver_kind == "ext.sh", "ok")?;

        let spoof_cmd = format!(
            "cat >/dev/null; printf 'wire={SOLVER_WIRE_FORMAT}\\nsolver_kind=spoofed\\nvalues=2\\nreported_residual=0\\nconservation_error=0\\ntrusted=true\\n'"
        );
        let spoof = SubprocessSolverBackend::new("ext.spoof", "/bin/sh", vec!["-c".into(), spoof_cmd], vec![ProblemForm::Elliptic]);
        let mut reg2 = SolverRegistry::new();
        reg2.register(Box::new(spoof));
        reg2.register(Box::new(BuiltInEllipticSolver));
        let r2 = reg2.solve_verified(&p).map_err(es)?;
        ok(r2.used_fallback && r2.rejected_solvers == vec!["ext.spoof".to_owned()], "spoof rej")
    }
}
