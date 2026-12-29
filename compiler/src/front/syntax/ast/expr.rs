use crate::front::syntax::ast::{JoinKind, JoinOption, Origin, Path, Stmt};
use crate::front::syntax::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpr {
    Path {
        path: Path,
        args: Vec<TypeExpr>,
        span: Span,
    },
    Part {
        params: Vec<TypeExpr>,
        param_names: Vec<Option<String>>,
        ret: Option<Box<TypeExpr>>,
        span: Span,
    },
    Fn {
        params: Vec<TypeExpr>,
        ret: Option<Box<TypeExpr>>,
        span: Span,
    },
    Tuple {
        items: Vec<TypeExpr>,
        span: Span,
    },
    Unit {
        span: Span,
    },
    Error {
        span: Span,
    },
}

impl TypeExpr {
    pub const fn span(&self) -> Span {
        match self {
            Self::Path { span, .. }
            | Self::Part { span, .. }
            | Self::Fn { span, .. }
            | Self::Tuple { span, .. }
            | Self::Unit { span }
            | Self::Error { span } => *span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitOp {
    Mul,
    Div,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitExp {
    Int(i32),
    Frac(i32, i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitFactor {
    pub op: Option<UnitOp>,
    pub symbol: String,
    pub exp: Option<UnitExp>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitExpr {
    pub factors: Vec<UnitFactor>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FitSpec {
    pub hole: String,
    pub shaft: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToleranceSpec {
    pub delta: Box<Expr>,
    pub is_percent: bool,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantifierKind {
    Forall,
    Exists,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructFieldInit {
    pub name: String,
    pub value: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPatternField {
    pub name: String,
    pub rename: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Wildcard {
        span: Span,
    },
    DotVariant {
        name: String,
        span: Span,
    },
    Ident {
        name: String,
        span: Span,
    },
    Bool {
        value: bool,
        span: Span,
    },
    Int {
        raw: String,
        span: Span,
    },
    Float {
        raw: String,
        span: Span,
    },
    Str {
        value: String,
        span: Span,
    },
    Path {
        path: Path,
        span: Span,
    },
    Range {
        start: Option<Box<Pattern>>,
        end: Option<Box<Pattern>>,
        inclusive: bool,
        span: Span,
    },
    Tuple {
        items: Vec<Pattern>,
        span: Span,
    },
    Record {
        fields: Vec<RecordPatternField>,
        span: Span,
    },
    Error {
        span: Span,
    },
}

impl Pattern {
    pub const fn span(&self) -> Span {
        match self {
            Self::Wildcard { span }
            | Self::DotVariant { span, .. }
            | Self::Ident { span, .. }
            | Self::Bool { span, .. }
            | Self::Int { span, .. }
            | Self::Float { span, .. }
            | Self::Str { span, .. }
            | Self::Path { span, .. }
            | Self::Range { span, .. }
            | Self::Tuple { span, .. }
            | Self::Record { span, .. }
            | Self::Error { span } => *span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LambdaParam {
    pub name: String,
    pub ty: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int {
        raw: String,
        span: Span,
    },
    Float {
        raw: String,
        span: Span,
    },
    Quantity {
        raw: String,
        is_float: bool,
        unit: UnitExpr,
        span: Span,
    },
    Fit {
        value: Box<Expr>,
        fit: FitSpec,
        span: Span,
    },
    Tolerance {
        value: Box<Expr>,
        tol: ToleranceSpec,
        span: Span,
    },
    AsymTolerance {
        base: Box<Expr>,
        upper: Box<Expr>,
        lower: Box<Expr>,
        span: Span,
    },
    Cast {
        expr: Box<Expr>,
        target_unit: UnitExpr,
        span: Span,
    },
    Anchor {
        target: Box<Expr>,
        anchor: String,
        span: Span,
    },
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
        span: Span,
    },
    Bool {
        value: bool,
        span: Span,
    },
    Str {
        value: String,
        span: Span,
    },
    RawStr {
        value: String,
        span: Span,
    },
    Ident {
        name: String,
        span: Span,
    },
    SelfRef {
        span: Span,
    },
    DotVariant {
        name: String,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Pipe {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Field {
        target: Box<Expr>,
        name: String,
        span: Span,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        arg_names: Vec<Option<String>>,
        span: Span,
    },
    StructLit {
        target: Path,
        fields: Vec<StructFieldInit>,
        spread: Option<Box<Expr>>,
        span: Span,
    },
    List {
        items: Vec<Expr>,
        span: Span,
    },
    Tuple {
        items: Vec<Expr>,
        span: Span,
    },
    Block {
        stmts: Vec<Stmt>,
        tail: Option<Box<Expr>>,
        span: Span,
    },
    Provide {
        layers: Vec<Path>,
        body: Box<Expr>,
        span: Span,
    },
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Option<Box<Expr>>,
        span: Span,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        span: Span,
    },
    For {
        var: String,
        pattern: Option<Pattern>,
        iter: Box<Expr>,
        filter: Option<Box<Expr>>,
        body: Box<Expr>,
        span: Span,
    },
    Quantifier {
        kind: QuantifierKind,
        var: String,
        iter: Box<Expr>,
        filter: Option<Box<Expr>>,
        body: Box<Expr>,
        span: Span,
    },
    Lambda {
        params: Vec<LambdaParam>,
        body: Box<Expr>,
        span: Span,
    },
    Origin {
        expr: Box<Expr>,
        origin: Origin,
        span: Span,
    },
    Placed {
        value: Box<Expr>,
        kind: JoinKind,
        hosts: Vec<Expr>,
        options: Vec<JoinOption>,
        span: Span,
    },
    FactoredUnit {
        expr: Box<Expr>,
        unit: UnitExpr,
        span: Span,
    },
    Paren {
        inner: Box<Expr>,
        span: Span,
    },
    Error {
        span: Span,
    },
}

impl Expr {
    pub const fn span(&self) -> Span {
        match self {
            Self::Int { span, .. }
            | Self::Float { span, .. }
            | Self::Quantity { span, .. }
            | Self::Fit { span, .. }
            | Self::Tolerance { span, .. }
            | Self::AsymTolerance { span, .. }
            | Self::Cast { span, .. }
            | Self::Anchor { span, .. }
            | Self::Range { span, .. }
            | Self::Bool { span, .. }
            | Self::Str { span, .. }
            | Self::RawStr { span, .. }
            | Self::Ident { span, .. }
            | Self::SelfRef { span }
            | Self::DotVariant { span, .. }
            | Self::Unary { span, .. }
            | Self::Binary { span, .. }
            | Self::Pipe { span, .. }
            | Self::Field { span, .. }
            | Self::Index { span, .. }
            | Self::Call { span, .. }
            | Self::StructLit { span, .. }
            | Self::List { span, .. }
            | Self::Tuple { span, .. }
            | Self::Block { span, .. }
            | Self::Provide { span, .. }
            | Self::If { span, .. }
            | Self::Match { span, .. }
            | Self::For { span, .. }
            | Self::Quantifier { span, .. }
            | Self::Lambda { span, .. }
            | Self::Origin { span, .. }
            | Self::Placed { span, .. }
            | Self::FactoredUnit { span, .. }
            | Self::Paren { span, .. }
            | Self::Error { span } => *span,
        }
    }
}
