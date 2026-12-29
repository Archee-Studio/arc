#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Equal,
    Differ,
    Less,
    AtMost,
    More,
    AtLeast,
    Add,
    Sub,
    Mul,
    Div,
    Power,
}

impl Op {
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Or => "or",
            Self::And => "and",
            Self::Equal => "==",
            Self::Differ => "!=",
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::More => ">",
            Self::AtLeast => ">=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Power => "^",
        }
    }
}

pub const BINARY: [(&str, Op, u8); 13] = [
    ("or", Op::Or, 1),
    ("and", Op::And, 2),
    ("==", Op::Equal, 3),
    ("!=", Op::Differ, 3),
    ("<", Op::Less, 3),
    ("<=", Op::AtMost, 3),
    (">", Op::More, 3),
    (">=", Op::AtLeast, 3),
    ("+", Op::Add, 4),
    ("-", Op::Sub, 4),
    ("*", Op::Mul, 5),
    ("/", Op::Div, 5),
    ("^", Op::Power, 7),
];

impl Op {
    pub(crate) const fn right_floor(self, power: u8) -> u8 {
        match self {
            Self::Power => power.saturating_sub(1),
            _ => power,
        }
    }
}
