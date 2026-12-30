use crate::air::{Digest, Dims, SemVer};
use crate::link::LinkedOutput;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageSummary {
    pub name: String,
    pub version: SemVer,
    pub seal_id: Digest,
    pub body_id: Digest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedParam {
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub dims: Dims,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WatExpr {
    Const(f64),
    Param(usize),
    Add(Box<WatExpr>, Box<WatExpr>),
    Sub(Box<WatExpr>, Box<WatExpr>),
    Mul(Box<WatExpr>, Box<WatExpr>),
    Div(Box<WatExpr>, Box<WatExpr>),
    Neg(Box<WatExpr>),
    Sqrt(Box<WatExpr>),
    Min(Box<WatExpr>, Box<WatExpr>),
    Max(Box<WatExpr>, Box<WatExpr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatFunction {
    pub name: String,
    pub params: Vec<String>,
    pub body: WatExpr,
}

#[derive(Clone, Debug)]
pub struct Compiled {
    pub design_name: String,
    pub packages: Vec<PackageSummary>,
    pub linked: LinkedOutput,
    pub parts: Vec<BomLine>,
    pub missing: Option<String>,
    pub solved_params: Vec<SolvedParam>,
    pub wat_functions: Vec<WatFunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomLine {
    pub number: usize,
    pub name: String,
    pub qty: usize,
    pub material: String,
    pub bodies: Vec<String>,
}
