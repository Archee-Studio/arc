pub(crate) mod expr;

use crate::front::syntax::span::Span;

pub use crate::front::syntax::ast::expr::{
    BinaryOp, Expr, FitSpec, LambdaParam, MatchArm, Pattern, QuantifierKind, RecordPatternField,
    StructFieldInit, ToleranceSpec, TypeExpr, UnaryOp, UnitExp, UnitExpr, UnitFactor, UnitOp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub header: Option<Header>,
    pub module_docs: Vec<String>,
    pub items: Vec<Item>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub version: SemVer,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Private,
    Pkg,
    Pub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrArg {
    pub name: Option<String>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub args: Vec<AttrArg>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParam {
    pub name: String,
    pub bounds: Vec<Path>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginKind {
    Given,
    Measured,
    Assumed,
    Per,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginMetaField {
    pub key: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginTarget {
    Text(String),
    MultiText(Vec<String>),
    Expr(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub kind: OriginKind,
    pub target: OriginTarget,
    pub digest: Option<Box<Expr>>,
    pub meta: Vec<OriginMetaField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub docs: Vec<String>,
    pub attrs: Vec<Attribute>,
    pub visibility: Visibility,
    pub kind: ItemKind,
    pub span: Span,
}

impl Item {
    pub const fn is_pub(&self) -> bool {
        matches!(self.visibility, Visibility::Pub)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Use(UseDecl),
    Package(ManifestDecl),
    Workspace(ManifestDecl),
    Unit(UnitDecl),
    Part(PartDecl),
    Port(PortDecl),
    Fn(FnDecl),
    Type(TypeDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Layer(LayerDecl),
    Invariant(InvariantDecl),
    Prop(PropDecl),
    Spec(SpecDecl),
    Test(TestDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseDecl {
    pub visibility: Visibility,
    pub path: Path,
    pub target: UseTarget,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UseTarget {
    Plain,
    Alias(String),
    Group(Vec<UseItem>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseItem {
    pub name: String,
    pub alias: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardPin {
    pub authority: String,
    pub code: Option<String>,
    pub edition: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewRecipe {
    pub name: String,
    pub fields: Vec<ManifestField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestDecl {
    pub name: Option<String>,
    pub fields: Vec<ManifestField>,
    pub standards: Vec<StandardPin>,
    pub views: Vec<ViewRecipe>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestField {
    pub key: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDecl {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub origin: Option<Origin>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsClause {
    pub items: Vec<Path>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractKind {
    Requires,
    Ensures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contract {
    pub kind: ContractKind,
    pub expr: Expr,
    pub origin: Option<Origin>,
    pub message: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectEndpoint {
    pub path: Path,
    pub index: Option<Expr>,
    pub anchor: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinKind {
    Chain,
    On,
    In,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinOption {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinGroupEntry {
    pub target: Expr,
    pub options: Vec<JoinOption>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartDecl {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub needs: Option<NeedsClause>,
    pub contracts: Vec<Contract>,
    pub decreases: Option<Expr>,
    pub members: Vec<PartMember>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartMember {
    Attributed {
        attrs: Vec<Attribute>,
        member: Box<PartMember>,
        span: Span,
    },
    Let {
        is_proof: bool,
        name: String,
        pattern: Option<Pattern>,
        ty: Option<TypeExpr>,
        value: Expr,
        origin: Option<Origin>,
        span: Span,
    },
    Port {
        name: String,
        path: Path,
        args: Vec<Expr>,
        span: Span,
    },
    Solve {
        name: String,
        ty: TypeExpr,
        domain: Option<Expr>,
        guess: Option<Expr>,
        span: Span,
    },
    Eq {
        lhs: Expr,
        rhs: Expr,
        within: Option<Expr>,
        span: Span,
    },
    Rel {
        expr: Expr,
        span: Span,
    },
    Minimize {
        expr: Expr,
        condition: Option<Expr>,
        span: Span,
    },
    Maximize {
        expr: Expr,
        condition: Option<Expr>,
        span: Span,
    },
    Connect {
        from: ConnectEndpoint,
        targets: Vec<ConnectEndpoint>,
        span: Span,
    },
    Join {
        targets: Vec<Expr>,
        kind: JoinKind,
        hosts: Vec<Expr>,
        options: Vec<JoinOption>,
        entries: Vec<JoinGroupEntry>,
        span: Span,
    },
    Invariant {
        expr: Expr,
        origin: Option<Origin>,
        message: Option<String>,
        span: Span,
    },
    Case {
        name: String,
        members: Vec<PartMember>,
        span: Span,
    },
    Sweep {
        var: String,
        range: Expr,
        step: Option<Expr>,
        members: Vec<PartMember>,
        span: Span,
    },
    If {
        cond: Expr,
        then_members: Vec<PartMember>,
        else_members: Vec<PartMember>,
        span: Span,
    },
    Assign {
        name: String,
        ty: Option<TypeExpr>,
        value: Expr,
        origin: Option<Origin>,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortDecl {
    pub name: String,
    pub fields: Vec<PortField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortField {
    pub name: String,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnDecl {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub ret_ty: Option<TypeExpr>,
    pub needs: Option<NeedsClause>,
    pub contracts: Vec<Contract>,
    pub decreases: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDecl {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub ty: TypeExpr,
    pub refinement: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDecl {
    pub name: String,
    pub variants: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitDecl {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub fields: Vec<TraitField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraitField {
    AssocType {
        name: String,
        bounds: Vec<Path>,
        span: Span,
    },
    Field {
        name: String,
        ty: TypeExpr,
        span: Span,
    },
    Method {
        name: String,
        params: Vec<Param>,
        ret_ty: Option<TypeExpr>,
        default_body: Option<Expr>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerDecl {
    pub name: String,
    pub trait_path: Path,
    pub bindings: Vec<LayerBinding>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerBinding {
    Value {
        name: String,
        value: Expr,
        span: Span,
    },
    Method {
        decl: Box<FnDecl>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub origin: Option<Origin>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropDecl {
    pub name: String,
    pub params: Vec<PropParam>,
    pub origin: Option<Origin>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropParam {
    pub name: String,
    pub ty: TypeExpr,
    pub domain: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecDecl {
    pub name: String,
    pub header_origin: Option<Origin>,
    pub origin: Option<Origin>,
    pub invariants: Vec<SpecInvariant>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecInvariant {
    pub expr: Expr,
    pub origin: Option<Origin>,
    pub message: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub expect_fail: bool,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        is_proof: bool,
        name: String,
        pattern: Option<Pattern>,
        ty: Option<TypeExpr>,
        value: Expr,
        origin: Option<Origin>,
        span: Span,
    },
    Eq {
        lhs: Expr,
        rhs: Expr,
        within: Option<Expr>,
        span: Span,
    },
    Rel {
        expr: Expr,
        span: Span,
    },
    Connect {
        from: ConnectEndpoint,
        targets: Vec<ConnectEndpoint>,
        span: Span,
    },
    Invariant {
        expr: Expr,
        origin: Option<Origin>,
        message: Option<String>,
        span: Span,
    },
    Solve {
        name: String,
        ty: TypeExpr,
        domain: Option<Expr>,
        guess: Option<Expr>,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}
