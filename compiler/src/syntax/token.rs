use crate::syntax::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TokenKind {
    Use,
    Pub,
    Part,
    Port,
    Fn,
    Type,
    Enum,
    Trait,
    Layer,
    Let,
    Test,
    Require,
    Needs,
    Provide,
    If,
    Else,
    Match,
    For,
    In,
    SelfKw,
    Per,
    True,
    False,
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
                Self::Use
                | Self::Pub
                | Self::Part
                | Self::Port
                | Self::Fn
                | Self::Type
                | Self::Enum
                | Self::Trait
                | Self::Layer
                | Self::Let
                | Self::Test
                | Self::Require
                | Self::Needs
                | Self::Provide
                | Self::If
                | Self::Else
                | Self::Match
                | Self::For
                | Self::In
                | Self::SelfKw
                | Self::Per
                | Self::True
                | Self::False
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
                | Self::Part
                | Self::Port
                | Self::Fn
                | Self::Type
                | Self::Enum
                | Self::Trait
                | Self::Layer
                | Self::Test
                | Self::At
        )
    }

    pub const fn is_part_member_start(self) -> bool {
        matches!(
            self,
            Self::Let
                | Self::Port
                | Self::Require
                | Self::If
                | Self::Join
                | Self::At
        )
    }

    pub fn lookup_keyword(text: &str) -> Option<Self> {
        match text {
            "use" => Some(Self::Use),
            "pub" => Some(Self::Pub),
            "part" => Some(Self::Part),
            "port" => Some(Self::Port),
            "fn" => Some(Self::Fn),
            "type" => Some(Self::Type),
            "enum" => Some(Self::Enum),
            "trait" => Some(Self::Trait),
            "layer" => Some(Self::Layer),
            "let" => Some(Self::Let),
            "test" => Some(Self::Test),
            "require" => Some(Self::Require),
            "needs" => Some(Self::Needs),
            "provide" => Some(Self::Provide),
            "if" => Some(Self::If),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "for" => Some(Self::For),
            "in" => Some(Self::In),
            "self" => Some(Self::SelfKw),
            "per" => Some(Self::Per),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            "join" => Some(Self::Join),
            _ => None,
        }
    }

    pub const fn as_u16(self) -> u16 {
        match self {
            Self::Use => 2,
            Self::Pub => 4,
            Self::Part => 7,
            Self::Port => 8,
            Self::Fn => 9,
            Self::Type => 10,
            Self::Enum => 11,
            Self::Trait => 12,
            Self::Layer => 13,
            Self::Let => 14,
            Self::Test => 22,
            Self::Require => 23,
            Self::Needs => 25,
            Self::Provide => 26,
            Self::If => 27,
            Self::Else => 28,
            Self::Match => 29,
            Self::For => 30,
            Self::In => 31,
            Self::SelfKw => 33,
            Self::Per => 37,
            Self::True => 38,
            Self::False => 39,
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
            Self::Use => "`use`",
            Self::Pub => "`pub`",
            Self::Part => "`part`",
            Self::Port => "`port`",
            Self::Fn => "`fn`",
            Self::Type => "`type`",
            Self::Enum => "`enum`",
            Self::Trait => "`trait`",
            Self::Layer => "`layer`",
            Self::Let => "`let`",
            Self::Test => "`test`",
            Self::Require => "`require`",
            Self::Needs => "`needs`",
            Self::Provide => "`provide`",
            Self::If => "`if`",
            Self::Else => "`else`",
            Self::Match => "`match`",
            Self::For => "`for`",
            Self::In => "`in`",
            Self::SelfKw => "`self`",
            Self::Per => "`per`",
            Self::True => "`true`",
            Self::False => "`false`",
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
