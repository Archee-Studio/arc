use crate::front::syntax::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TokenKind {
    Arcl,
    Use,
    As,
    Pub,
    Package,
    Workspace,
    Part,
    Port,
    Fn,
    Type,
    Enum,
    Trait,
    Layer,
    Let,
    Solve,
    Eq,
    Rel,
    Connect,
    Invariant,
    Prop,
    Spec,
    Test,
    Requires,
    Ensures,
    Needs,
    Provide,
    If,
    Else,
    Match,
    For,
    In,
    Where,
    SelfKw,
    Given,
    Measured,
    Assumed,
    Per,
    True,
    False,
    Unit,
    Forall,
    Exists,
    Case,
    Minimize,
    Maximize,
    Join,

    Ident,
    Int,
    Float,
    Str,
    RawString,

    AndAnd,
    OrOr,
    Bang,
    EqEq,
    BangEq,
    LtEq,
    GtEq,
    Lt,
    Gt,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    PipeArrow,
    At,
    PlusMinus,
    Assign,
    Hash,

    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Semi,
    Dot,
    Pipe,
    Underscore,

    Whitespace,
    Newline,
    LineComment,
    DocComment,
    InnerDocComment,

    Error,
    Eof,
}

impl TokenKind {
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace
                | Self::Newline
                | Self::LineComment
                | Self::DocComment
                | Self::InnerDocComment
        )
    }

    pub const fn is_keyword(self) -> bool {
        matches!(
            self,
            Self::Arcl
                | Self::Use
                | Self::As
                | Self::Pub
                | Self::Package
                | Self::Workspace
                | Self::Part
                | Self::Port
                | Self::Fn
                | Self::Type
                | Self::Enum
                | Self::Trait
                | Self::Layer
                | Self::Let
                | Self::Solve
                | Self::Eq
                | Self::Rel
                | Self::Connect
                | Self::Invariant
                | Self::Prop
                | Self::Spec
                | Self::Test
                | Self::Requires
                | Self::Ensures
                | Self::Needs
                | Self::Provide
                | Self::If
                | Self::Else
                | Self::Match
                | Self::For
                | Self::In
                | Self::Where
                | Self::SelfKw
                | Self::Given
                | Self::Measured
                | Self::Assumed
                | Self::Per
                | Self::True
                | Self::False
                | Self::Unit
                | Self::Forall
                | Self::Exists
                | Self::Case
                | Self::Minimize
                | Self::Maximize
                | Self::Join
        )
    }

    pub const fn is_ident_like(self) -> bool {
        matches!(self, Self::Ident | Self::Underscore)
    }

    pub const fn is_item_start(self) -> bool {
        matches!(
            self,
            Self::Use
                | Self::Pub
                | Self::Package
                | Self::Workspace
                | Self::Part
                | Self::Port
                | Self::Fn
                | Self::Type
                | Self::Enum
                | Self::Trait
                | Self::Layer
                | Self::Invariant
                | Self::Prop
                | Self::Spec
                | Self::Test
                | Self::Unit
                | Self::At
        )
    }

    pub const fn is_part_member_start(self) -> bool {
        matches!(
            self,
            Self::Let
                | Self::Port
                | Self::Solve
                | Self::Eq
                | Self::Rel
                | Self::Connect
                | Self::Invariant
                | Self::If
                | Self::Case
                | Self::Minimize
                | Self::Maximize
                | Self::Join
                | Self::At
        )
    }

    pub fn lookup_keyword(text: &str) -> Option<Self> {
        match text {
            "arcl" => Some(Self::Arcl),
            "use" => Some(Self::Use),
            "as" => Some(Self::As),
            "pub" => Some(Self::Pub),
            "package" => Some(Self::Package),
            "workspace" => Some(Self::Workspace),
            "part" => Some(Self::Part),
            "port" => Some(Self::Port),
            "fn" => Some(Self::Fn),
            "type" => Some(Self::Type),
            "enum" => Some(Self::Enum),
            "trait" => Some(Self::Trait),
            "layer" => Some(Self::Layer),
            "let" => Some(Self::Let),
            "solve" => Some(Self::Solve),
            "eq" => Some(Self::Eq),
            "rel" => Some(Self::Rel),
            "connect" => Some(Self::Connect),
            "invariant" => Some(Self::Invariant),
            "prop" => Some(Self::Prop),
            "spec" => Some(Self::Spec),
            "test" => Some(Self::Test),
            "requires" => Some(Self::Requires),
            "ensures" => Some(Self::Ensures),
            "needs" => Some(Self::Needs),
            "provide" => Some(Self::Provide),
            "if" => Some(Self::If),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "for" => Some(Self::For),
            "in" => Some(Self::In),
            "where" => Some(Self::Where),
            "self" => Some(Self::SelfKw),
            "given" => Some(Self::Given),
            "measured" => Some(Self::Measured),
            "assumed" => Some(Self::Assumed),
            "per" => Some(Self::Per),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            "unit" => Some(Self::Unit),
            "forall" => Some(Self::Forall),
            "exists" => Some(Self::Exists),
            "case" => Some(Self::Case),
            "minimize" => Some(Self::Minimize),
            "maximize" => Some(Self::Maximize),
            "join" => Some(Self::Join),
            _ => None,
        }
    }

    pub const fn as_u16(self) -> u16 {
        match self {
            Self::Arcl => 1,
            Self::Use => 2,
            Self::As => 3,
            Self::Pub => 4,
            Self::Package => 5,
            Self::Workspace => 6,
            Self::Part => 7,
            Self::Port => 8,
            Self::Fn => 9,
            Self::Type => 10,
            Self::Enum => 11,
            Self::Trait => 12,
            Self::Layer => 13,
            Self::Let => 14,
            Self::Solve => 15,
            Self::Eq => 16,
            Self::Rel => 17,
            Self::Connect => 18,
            Self::Invariant => 19,
            Self::Prop => 20,
            Self::Spec => 21,
            Self::Test => 22,
            Self::Requires => 23,
            Self::Ensures => 24,
            Self::Needs => 25,
            Self::Provide => 26,
            Self::If => 27,
            Self::Else => 28,
            Self::Match => 29,
            Self::For => 30,
            Self::In => 31,
            Self::Where => 32,
            Self::SelfKw => 33,
            Self::Given => 34,
            Self::Measured => 35,
            Self::Assumed => 36,
            Self::Per => 37,
            Self::True => 38,
            Self::False => 39,
            Self::Unit => 40,
            Self::Forall => 41,
            Self::Exists => 42,
            Self::Case => 43,
            Self::Minimize => 44,
            Self::Maximize => 45,
            Self::Join => 93,
            Self::Ident => 46,
            Self::Int => 47,
            Self::Float => 48,
            Self::Str => 49,
            Self::RawString => 50,
            Self::AndAnd => 51,
            Self::OrOr => 52,
            Self::Bang => 53,
            Self::EqEq => 54,
            Self::BangEq => 55,
            Self::LtEq => 56,
            Self::GtEq => 57,
            Self::Lt => 58,
            Self::Gt => 59,
            Self::Plus => 60,
            Self::Minus => 61,
            Self::Star => 62,
            Self::Slash => 63,
            Self::Caret => 64,
            Self::Percent => 65,
            Self::DotDot => 66,
            Self::DotDotEq => 67,
            Self::Arrow => 68,
            Self::FatArrow => 69,
            Self::PipeArrow => 70,
            Self::At => 71,
            Self::PlusMinus => 72,
            Self::Assign => 73,
            Self::Hash => 74,
            Self::LParen => 75,
            Self::RParen => 76,
            Self::LBrace => 77,
            Self::RBrace => 78,
            Self::LBracket => 79,
            Self::RBracket => 80,
            Self::Comma => 81,
            Self::Colon => 82,
            Self::Semi => 83,
            Self::Dot => 84,
            Self::Pipe => 85,
            Self::Underscore => 86,
            Self::Whitespace => 87,
            Self::Newline => 88,
            Self::LineComment => 89,
            Self::DocComment => 90,
            Self::InnerDocComment => 94,
            Self::Error => 91,
            Self::Eof => 92,
        }
    }

    pub const fn describe(self) -> &'static str {
        match self {
            Self::Arcl => "`arcl`",
            Self::Use => "`use`",
            Self::As => "`as`",
            Self::Pub => "`pub`",
            Self::Package => "`package`",
            Self::Workspace => "`workspace`",
            Self::Part => "`part`",
            Self::Port => "`port`",
            Self::Fn => "`fn`",
            Self::Type => "`type`",
            Self::Enum => "`enum`",
            Self::Trait => "`trait`",
            Self::Layer => "`layer`",
            Self::Let => "`let`",
            Self::Solve => "`solve`",
            Self::Eq => "`eq`",
            Self::Rel => "`rel`",
            Self::Connect => "`connect`",
            Self::Invariant => "`invariant`",
            Self::Prop => "`prop`",
            Self::Spec => "`spec`",
            Self::Test => "`test`",
            Self::Requires => "`requires`",
            Self::Ensures => "`ensures`",
            Self::Needs => "`needs`",
            Self::Provide => "`provide`",
            Self::If => "`if`",
            Self::Else => "`else`",
            Self::Match => "`match`",
            Self::For => "`for`",
            Self::In => "`in`",
            Self::Where => "`where`",
            Self::SelfKw => "`self`",
            Self::Given => "`given`",
            Self::Measured => "`measured`",
            Self::Assumed => "`assumed`",
            Self::Per => "`per`",
            Self::True => "`true`",
            Self::False => "`false`",
            Self::Unit => "`unit`",
            Self::Forall => "`forall`",
            Self::Exists => "`exists`",
            Self::Case => "`case`",
            Self::Minimize => "`minimize`",
            Self::Maximize => "`maximize`",
            Self::Join => "`join`",
            Self::Ident => "identifier",
            Self::Int => "integer literal",
            Self::Float => "float literal",
            Self::Str => "string literal",
            Self::RawString => "raw string literal",
            Self::AndAnd => "`&&`",
            Self::OrOr => "`||`",
            Self::Bang => "`!`",
            Self::EqEq => "`==`",
            Self::BangEq => "`!=`",
            Self::LtEq => "`<=`",
            Self::GtEq => "`>=`",
            Self::Lt => "`<`",
            Self::Gt => "`>`",
            Self::Plus => "`+`",
            Self::Minus => "`-`",
            Self::Star => "`*`",
            Self::Slash => "`/`",
            Self::Caret => "`^`",
            Self::Percent => "`%`",
            Self::DotDot => "`..`",
            Self::DotDotEq => "`..=`",
            Self::Arrow => "`->`",
            Self::FatArrow => "`=>`",
            Self::PipeArrow => "`|>`",
            Self::At => "`@`",
            Self::PlusMinus => "`+-`",
            Self::Assign => "`=`",
            Self::Hash => "`#`",
            Self::LParen => "`(`",
            Self::RParen => "`)`",
            Self::LBrace => "`{`",
            Self::RBrace => "`}`",
            Self::LBracket => "`[`",
            Self::RBracket => "`]`",
            Self::Comma => "`,`",
            Self::Colon => "`:`",
            Self::Semi => "`;`",
            Self::Dot => "`.`",
            Self::Pipe => "`|`",
            Self::Underscore => "`_`",
            Self::Whitespace => "whitespace",
            Self::Newline => "newline",
            Self::LineComment => "line comment",
            Self::DocComment => "doc comment",
            Self::InnerDocComment => "inner doc comment",
            Self::Error => "invalid token",
            Self::Eof => "end of file",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub const fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}
