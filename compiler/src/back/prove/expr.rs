use std::collections::BTreeSet;
use std::ops::{Add, Div, Mul, Sub};

use crate::back::prove::error::ProveError;
use crate::back::prove::interval::Interval;

#[derive(Clone, Debug, PartialEq)]
pub enum ProofExpr {
    Var(usize),
    Const(f64),
    Add(Box<ProofExpr>, Box<ProofExpr>),
    Sub(Box<ProofExpr>, Box<ProofExpr>),
    Mul(Box<ProofExpr>, Box<ProofExpr>),
    Div(Box<ProofExpr>, Box<ProofExpr>),
    Pow2(Box<ProofExpr>),
    Sqrt(Box<ProofExpr>),
    Min(Box<ProofExpr>, Box<ProofExpr>),
    Max(Box<ProofExpr>, Box<ProofExpr>),
    Le(Box<ProofExpr>, Box<ProofExpr>),
    Ge(Box<ProofExpr>, Box<ProofExpr>),
}

impl ProofExpr {
    pub fn var(index: usize) -> Self {
        Self::Var(index)
    }

    pub fn constant(value: f64) -> Self {
        Self::Const(value)
    }

    pub fn pow2(inner: Self) -> Self {
        Self::Pow2(Box::new(inner))
    }

    pub fn sqrt(inner: Self) -> Self {
        Self::Sqrt(Box::new(inner))
    }

    pub fn min(lhs: Self, rhs: Self) -> Self {
        Self::Min(Box::new(lhs), Box::new(rhs))
    }

    pub fn max(lhs: Self, rhs: Self) -> Self {
        Self::Max(Box::new(lhs), Box::new(rhs))
    }

    pub fn le(lhs: Self, rhs: Self) -> Self {
        Self::Le(Box::new(lhs), Box::new(rhs))
    }

    pub fn ge(lhs: Self, rhs: Self) -> Self {
        Self::Ge(Box::new(lhs), Box::new(rhs))
    }

    pub fn eval_interval(&self, env: &[Interval]) -> Result<Interval, ProveError> {
        let flat = FlatExpr::compile(self);
        let mut scratch = vec![Interval::ENTIRE; flat.len()];
        flat.eval_into(env, &mut scratch)
    }

    pub fn used_vars(&self) -> Vec<usize> {
        let mut set = BTreeSet::new();
        self.collect_vars(&mut set);
        set.into_iter().collect()
    }

    fn collect_vars(&self, out: &mut BTreeSet<usize>) {
        match self {
            Self::Var(idx) => {
                out.insert(*idx);
            }
            Self::Const(_) => {}
            Self::Pow2(a) | Self::Sqrt(a) => a.collect_vars(out),
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Min(a, b)
            | Self::Max(a, b)
            | Self::Le(a, b)
            | Self::Ge(a, b) => {
                a.collect_vars(out);
                b.collect_vars(out);
            }
        }
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }

    fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Self::Var(idx) => {
                out.push(1);
                let v = u64::try_from(*idx).unwrap_or(u64::MAX);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Self::Const(val) => {
                out.push(2);
                let canonical = if *val == 0.0 { 0.0 } else { *val };
                out.extend_from_slice(&canonical.to_bits().to_le_bytes());
            }
            Self::Add(a, b) => encode_bin(out, 3, a, b),
            Self::Sub(a, b) => encode_bin(out, 4, a, b),
            Self::Mul(a, b) => encode_bin(out, 5, a, b),
            Self::Div(a, b) => encode_bin(out, 6, a, b),
            Self::Pow2(a) => {
                out.push(7);
                a.encode_into(out);
            }
            Self::Sqrt(a) => {
                out.push(8);
                a.encode_into(out);
            }
            Self::Min(a, b) => encode_bin(out, 9, a, b),
            Self::Max(a, b) => encode_bin(out, 10, a, b),
            Self::Le(a, b) => encode_bin(out, 11, a, b),
            Self::Ge(a, b) => encode_bin(out, 12, a, b),
        }
    }
}

impl Add for ProofExpr {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::Add(Box::new(self), Box::new(rhs))
    }
}

impl Sub for ProofExpr {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::Sub(Box::new(self), Box::new(rhs))
    }
}

impl Mul for ProofExpr {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::Mul(Box::new(self), Box::new(rhs))
    }
}

impl Div for ProofExpr {
    type Output = Self;

    fn div(self, rhs: Self) -> Self {
        Self::Div(Box::new(self), Box::new(rhs))
    }
}

fn encode_bin(out: &mut Vec<u8>, tag: u8, lhs: &ProofExpr, rhs: &ProofExpr) {
    out.push(tag);
    lhs.encode_into(out);
    rhs.encode_into(out);
}

#[derive(Clone, Copy, Debug)]
enum FlatOp {
    Var(usize),
    Const(f64),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Div(usize, usize),
    Pow2(usize),
    Sqrt(usize),
    Min(usize, usize),
    Max(usize, usize),
    Le(usize, usize),
    Ge(usize, usize),
}

#[derive(Clone, Debug)]
pub(crate) struct FlatExpr {
    nodes: Vec<FlatOp>,
    active_vars: Vec<usize>,
}

impl FlatExpr {
    pub(crate) fn compile(expr: &ProofExpr) -> Self {
        let mut nodes = Vec::new();
        let mut vars = BTreeSet::new();
        let _ = lower(expr, &mut nodes, &mut vars);
        Self {
            nodes,
            active_vars: vars.into_iter().collect(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn active_vars(&self) -> &[usize] {
        &self.active_vars
    }

    pub(crate) fn eval_into(
        &self,
        env: &[Interval],
        scratch: &mut [Interval],
    ) -> Result<Interval, ProveError> {
        for (idx, &op) in self.nodes.iter().enumerate() {
            let value = match op {
                FlatOp::Var(v) => env.get(v).copied().ok_or(ProveError::VarOutOfBounds {
                    index: v,
                    count: env.len(),
                })?,
                FlatOp::Const(c) => Interval::point(c)?,
                FlatOp::Add(a, b) => read_slot(scratch, a)? + read_slot(scratch, b)?,
                FlatOp::Sub(a, b) => read_slot(scratch, a)? - read_slot(scratch, b)?,
                FlatOp::Mul(a, b) => read_slot(scratch, a)? * read_slot(scratch, b)?,
                FlatOp::Div(a, b) => read_slot(scratch, a)?.checked_div(read_slot(scratch, b)?)?,
                FlatOp::Pow2(a) => read_slot(scratch, a)?.pow2(),
                FlatOp::Sqrt(a) => read_slot(scratch, a)?.sqrt()?,
                FlatOp::Min(a, b) => read_slot(scratch, a)?.min_interval(read_slot(scratch, b)?),
                FlatOp::Max(a, b) => read_slot(scratch, a)?.max_interval(read_slot(scratch, b)?),
                FlatOp::Le(a, b) => read_slot(scratch, b)? - read_slot(scratch, a)?,
                FlatOp::Ge(a, b) => read_slot(scratch, a)? - read_slot(scratch, b)?,
            };
            if let Some(slot) = scratch.get_mut(idx) {
                *slot = value;
            }
        }
        let last_idx = self.nodes.len().saturating_sub(1);
        read_slot(scratch, last_idx)
    }
}

fn read_slot(scratch: &[Interval], idx: usize) -> Result<Interval, ProveError> {
    scratch.get(idx).copied().ok_or(ProveError::VarOutOfBounds {
        index: idx,
        count: scratch.len(),
    })
}

fn lower(expr: &ProofExpr, out: &mut Vec<FlatOp>, vars: &mut BTreeSet<usize>) -> usize {
    let op = match expr {
        ProofExpr::Var(v) => {
            vars.insert(*v);
            FlatOp::Var(*v)
        }
        ProofExpr::Const(c) => FlatOp::Const(*c),
        ProofExpr::Add(a, b) => FlatOp::Add(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Sub(a, b) => FlatOp::Sub(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Mul(a, b) => FlatOp::Mul(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Div(a, b) => FlatOp::Div(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Pow2(a) => FlatOp::Pow2(lower(a, out, vars)),
        ProofExpr::Sqrt(a) => FlatOp::Sqrt(lower(a, out, vars)),
        ProofExpr::Min(a, b) => FlatOp::Min(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Max(a, b) => FlatOp::Max(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Le(a, b) => FlatOp::Le(lower(a, out, vars), lower(b, out, vars)),
        ProofExpr::Ge(a, b) => FlatOp::Ge(lower(a, out, vars), lower(b, out, vars)),
    };
    let idx = out.len();
    out.push(op);
    idx
}
