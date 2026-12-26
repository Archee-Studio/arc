use serde::{Deserialize, Serialize};

use crate::lexer::Span;
use crate::unit::Unit;
use crate::version::ArcVersion;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub names: Vec<Name>,
    pub span: Span,
}

impl Path {
    #[must_use]
    pub fn text(&self) -> String {
        self.names
            .iter()
            .map(|name| name.text.as_str())
            .collect::<Vec<_>>()
            .join(".")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refinement {
    pub name: Name,
    pub base: Name,
    pub pred: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumDecl {
    pub name: Name,
    pub variants: Vec<Name>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecField {
    pub name: Name,
    pub kind: Name,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecDecl {
    pub name: Name,
    pub fields: Vec<SpecField>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineTest {
    pub name: Name,
    pub part: Option<Name>,
    pub checks: Vec<(Expr, Option<String>)>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub text: String,
    pub span: Span,
    pub items: Option<Vec<Name>>,
    pub alias: Option<Name>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Const {
    pub field: Field,
    pub exported: bool,
    pub sealed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub version: Option<ArcVersion>,
    pub uses: Vec<Use>,
    pub types: Vec<Refinement>,
    pub enums: Vec<EnumDecl>,
    pub specs: Vec<SpecDecl>,
    pub consts: Vec<Const>,
    pub parts: Vec<Part>,
    pub rules: Vec<Rule>,
    pub changes: Vec<Change>,
    pub needs: Vec<Need>,
    pub tests: Vec<InlineTest>,
    pub holes: Vec<Hole>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: Name,
    pub exported: bool,
    pub implements: Vec<Name>,
    pub members: Vec<Member>,
    pub defaults: Vec<Field>,
    pub exports: Vec<(Name, Path)>,
    pub tests: Vec<InlineTest>,
    pub holes: Vec<Hole>,
}

impl Part {
    #[must_use]
    pub fn member(&self, name: &str) -> Option<&Member> {
        let named = |member: &&Member| member.name().is_some_and(|own| own.text == name);
        self.members.iter().find(named)
    }

    #[must_use]
    pub fn lost(&self, name: &str) -> bool {
        self.holes.iter().any(|hole| hole.has(name))
    }
}

impl Hole {
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|word| word == name)
    }
}

impl Member {
    #[must_use]
    pub const fn name(&self) -> Option<&Name> {
        match self {
            Self::In(Input { name, .. })
            | Self::Let(Field { name, .. })
            | Self::Seal(Field { name, .. })
            | Self::Set(Field { name, .. }) => Some(name),
            Self::Join(_) | Self::Check { .. } | Self::When { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hole {
    pub names: Vec<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    In(Input),
    Let(Field),
    Seal(Field),
    Set(Field),
    Join(Join),
    Check {
        label: Option<Name>,
        test: Expr,
        say: Option<String>,
    },
    When {
        cond: Expr,
        members: Vec<Member>,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub name: Name,
    pub kind: Option<Name>,
    pub value: Option<Expr>,
    pub origin: Option<Origin>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Given,
    Measured,
    Assumed,
}

impl Basis {
    pub const ALL: [Self; 3] = [Self::Given, Self::Measured, Self::Assumed];

    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Given => "given",
            Self::Measured => "measured",
            Self::Assumed => "assumed",
        }
    }

    pub(crate) const fn example(self) -> &'static str {
        match self {
            Self::Given => "customer brief, page 2",
            Self::Measured => "tachometer on the old machine",
            Self::Assumed => "one shift for five years",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub basis: Basis,
    pub reason: String,
    #[serde(default, skip_serializing_if = "crate::store::plain")]
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: Name,
    pub value: Expr,
    pub origin: Option<Origin>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    On,
    In,
    Through,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub chain: Vec<Path>,
    pub host: Option<(Place, Path)>,
    pub also: Vec<Path>,
    pub fields: Vec<Field>,
    pub when: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub name: Name,
    pub binds: Vec<(Name, Name)>,
    pub filters: Vec<Expr>,
    pub checks: Vec<Expr>,
    pub say: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub name: Name,
    pub must: Option<(String, Span)>,
    pub given_by: Option<(String, Span)>,
    pub verified_by: Option<(String, Span)>,
    pub rule: Option<(String, Span)>,
    pub check: Option<(String, Span)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Set,
    Move,
    Copy,
    Delete,
    Add,
    Cut,
    Extend,
    Corner,
    Stretch,
    Align,
    Renumber,
}

impl Deed {
    pub const ALL: [Self; 11] = [
        Self::Set,
        Self::Move,
        Self::Copy,
        Self::Delete,
        Self::Add,
        Self::Cut,
        Self::Extend,
        Self::Corner,
        Self::Stretch,
        Self::Align,
        Self::Renumber,
    ];

    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Set => "set",
            Self::Move => "move",
            Self::Copy => "copy",
            Self::Delete => "delete",
            Self::Add => "add",
            Self::Cut => "cut",
            Self::Extend => "extend",
            Self::Corner => "corner",
            Self::Stretch => "stretch",
            Self::Align => "align",
            Self::Renumber => "renumber",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Across,
    Inside,
    Touching,
}

impl Touch {
    pub const ALL: [Self; 3] = [Self::Across, Self::Inside, Self::Touching];

    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Across => "across",
            Self::Inside => "inside",
            Self::Touching => "touching",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    pub deed: Deed,
    pub on: Name,
    pub fields: Vec<Field>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub name: Name,
    pub bind: Option<(Name, Name)>,
    pub filters: Vec<Expr>,
    pub picks: Vec<(Touch, Expr)>,
    pub checks: Vec<Expr>,
    pub acts: Vec<Act>,
}

pub use crate::operator::Op;

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecordItem {
    Spread(Expr),
    Field(Field),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompClause {
    pub name: Name,
    pub iter: Expr,
    pub guards: Vec<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    Wild,
    Value(Expr),
    Range {
        start: Option<Expr>,
        end: Option<Expr>,
        inclusive: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchArm {
    pub patterns: Vec<Pattern>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Number {
        value: f64,
        unit: Option<Unit>,
        fit: Option<String>,
    },
    Text(String),
    Flag(bool),
    None,
    Path(Path),
    List(Vec<Expr>),
    Record {
        of: Option<Name>,
        fields: Vec<Field>,
    },
    Spread {
        of: Option<Name>,
        items: Vec<RecordItem>,
    },
    Call {
        name: Name,
        args: Vec<Expr>,
    },
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Tolerance {
        nominal: Box<Expr>,
        upper: Box<Expr>,
        lower: Box<Expr>,
        symmetric: bool,
    },
    Convert {
        value: Box<Expr>,
        unit: Unit,
    },
    Comp {
        body: Box<Expr>,
        clauses: Vec<CompClause>,
    },
    Range {
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        inclusive: bool,
    },
    In {
        value: Box<Expr>,
        target: Box<Expr>,
    },
    Match {
        value: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Coalesce(Box<Expr>, Box<Expr>),
    HolePick {
        domain: Box<Expr>,
    },
    Approx {
        left: Box<Expr>,
        right: Box<Expr>,
        tol: Box<Expr>,
        relative: bool,
    },
    With {
        scope: Box<Expr>,
        body: Box<Expr>,
    },
    Anchor(Path),
    Where {
        body: Box<Expr>,
        bindings: Vec<Field>,
    },
    Hole,
}
