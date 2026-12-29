use crate::mid::air::Digest;
use arc_kernel::math::BlockKind;
use arc_kernel::units::Dims;

use crate::back::solve::expr::SolveExpr;

#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: String,
    pub dims: Dims,
    pub lo: f64,
    pub hi: f64,
    pub initial: Option<f64>,
}

impl Variable {
    #[must_use]
    pub fn new(name: impl Into<String>, dims: Dims, lo: f64, hi: f64) -> Self {
        Self {
            name: name.into(),
            dims,
            lo,
            hi,
            initial: None,
        }
    }

    #[must_use]
    pub fn with_initial(mut self, initial: f64) -> Self {
        self.initial = Some(initial);
        self
    }

    #[must_use]
    pub fn midpoint(&self) -> f64 {
        (0.5 * self.lo + 0.5 * self.hi).clamp(self.lo, self.hi)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Equation {
    pub name: String,
    pub lhs: SolveExpr,
    pub rhs: SolveExpr,
}

impl Equation {
    #[must_use]
    pub fn new(name: impl Into<String>, lhs: SolveExpr, rhs: SolveExpr) -> Self {
        Self {
            name: name.into(),
            lhs,
            rhs,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EquationSystem {
    pub vars: Vec<Variable>,
    pub eqs: Vec<Equation>,
}

impl EquationSystem {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            vars: Vec::new(),
            eqs: Vec::new(),
        }
    }

    pub fn add_var(&mut self, name: impl Into<String>, dims: Dims, lo: f64, hi: f64) -> &mut Self {
        self.vars.push(Variable::new(name, dims, lo, hi));
        self
    }

    pub fn add_var_with_guess(
        &mut self,
        name: impl Into<String>,
        dims: Dims,
        lo: f64,
        hi: f64,
        initial: f64,
    ) -> &mut Self {
        self.vars
            .push(Variable::new(name, dims, lo, hi).with_initial(initial));
        self
    }

    pub fn add_eq(
        &mut self,
        name: impl Into<String>,
        lhs: SolveExpr,
        rhs: SolveExpr,
    ) -> &mut Self {
        self.eqs.push(Equation::new(name, lhs, rhs));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverConfig {
    pub tol: f64,
    pub max_iter: usize,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            tol: 1e-9,
            max_iter: 100,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedVar {
    pub name: String,
    pub dims: Dims,
    pub value: f64,
    pub lo: f64,
    pub hi: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedBlock {
    pub eq_names: Vec<String>,
    pub var_names: Vec<String>,
    pub kind: BlockKind,
    pub iterations: usize,
    pub max_residual: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedSystem {
    pub vars: Vec<SolvedVar>,
    pub blocks: Vec<SolvedBlock>,
    pub max_residual: f64,
}

impl SolvedSystem {
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&SolvedVar> {
        self.vars.iter().find(|v| v.name == name)
    }

    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.get(name).map(|v| v.value)
    }

    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"arc.solve.values.0.1.0");
        let count = u64::try_from(self.vars.len()).unwrap_or(u64::MAX);
        hasher.update(&count.to_le_bytes());
        for var in &self.vars {
            let name_bytes = var.name.as_bytes();
            let name_len = u64::try_from(name_bytes.len()).unwrap_or(u64::MAX);
            hasher.update(&name_len.to_le_bytes());
            hasher.update(name_bytes);
            hasher.update(&var.dims.to_le_bytes());
            let canonical_val = if var.value == 0.0 { 0.0 } else { var.value };
            hasher.update(&canonical_val.to_le_bytes());
            hasher.update(&var.lo.to_le_bytes());
            hasher.update(&var.hi.to_le_bytes());
        }
        Digest::from_hash(hasher.finalize())
    }
}
