pub(crate) mod expr;
pub mod walk;

use crate::syntax::span::Span;

pub use crate::syntax::ast::expr::{
    BinaryOp, Expr, FitSpec, LambdaParam, MatchArm, Pattern, RecordPatternField,
    StructFieldInit, ToleranceSpec, TypeExpr, UnaryOp, UnitExp, UnitExpr, UnitFactor, UnitOp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub module_docs: Vec<String>,
    pub items: Vec<Item>,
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
    Part(PartDecl),
    Port(PortDecl),
    Fn(FnDecl),
    Type(TypeDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Layer(LayerDecl),
    Test(TestDecl),
}

impl ItemKind {
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Part(decl) => Some(&decl.name),
            Self::Port(decl) => Some(&decl.name),
            Self::Fn(decl) => Some(&decl.name),
            Self::Type(decl) => Some(&decl.name),
            Self::Enum(decl) => Some(&decl.name),
            Self::Trait(decl) => Some(&decl.name),
            Self::Layer(decl) => Some(&decl.name),
            Self::Use(_) | Self::Package(_) | Self::Workspace(_) | Self::Test(_) => None,
        }
    }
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
    Group(Vec<UseItem>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseItem {
    pub name: String,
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
    pub origin: Option<Origin>,
    pub needs: Option<NeedsClause>,
    pub contracts: Vec<Contract>,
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
    Unknown {
        name: String,
        ty: TypeExpr,
        domain: Option<Expr>,
        origin: Option<Origin>,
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
    Require {
        expr: Expr,
        origin: Option<Origin>,
        message: Option<String>,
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
    pub origin: Option<Origin>,
    pub needs: Option<NeedsClause>,
    pub contracts: Vec<Contract>,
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
    pub origin: Option<Origin>,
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
    pub origin: Option<Origin>,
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
pub struct TestParam {
    pub name: String,
    pub ty: TypeExpr,
    pub domain: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestDecl {
    pub name: String,
    pub params: Vec<TestParam>,
    pub origin: Option<Origin>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        pattern: Option<Pattern>,
        ty: Option<TypeExpr>,
        value: Expr,
        origin: Option<Origin>,
        span: Span,
    },
    Require {
        expr: Expr,
        origin: Option<Origin>,
        message: Option<String>,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}
