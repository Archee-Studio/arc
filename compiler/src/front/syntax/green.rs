use std::sync::Arc;

use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum SyntaxKind {
    Token,
    SourceFile,
    Header,
    UseDecl,
    UseItem,
    PackageDecl,
    WorkspaceDecl,
    ManifestField,
    PartDecl,
    PortDecl,
    PortField,
    FnDecl,
    TypeDecl,
    EnumDecl,
    TraitDecl,
    TraitField,
    LayerDecl,
    LayerBinding,
    InvariantDecl,
    PropDecl,
    PropParam,
    SpecDecl,
    SpecInvariant,
    TestDecl,
    ParamList,
    Param,
    NeedsClause,
    Contract,
    Origin,
    Path,
    PartMember,
    Block,
    TypeExpr,
    UnitExpr,
    LiteralExpr,
    QuantityExpr,
    FitExpr,
    ToleranceExpr,
    RangeExpr,
    UnaryExpr,
    BinaryExpr,
    PipeExpr,
    FieldExpr,
    IndexExpr,
    CallExpr,
    StructExpr,
    StructField,
    ListExpr,
    TupleExpr,
    ProvideExpr,
    IfExpr,
    MatchExpr,
    MatchArm,
    ForExpr,
    LambdaExpr,
    OriginExpr,
    Pattern,
    Attr,
    AttrArg,
    TypeParam,
    UnitDecl,
    StandardPin,
    ViewRecipe,
    AnchorExpr,
    AsymToleranceExpr,
    CastExpr,
    QuantifierExpr,
    ConnectEndpoint,
    OriginMeta,
    Decreases,
    JoinOption,
    JoinGroupEntry,
    PlacedExpr,
    FactoredUnitExpr,
    ErrorNode,
}

impl SyntaxKind {
    pub const fn tag(self) -> u16 {
        match self {
            Self::Token => 1,
            Self::SourceFile => 2,
            Self::Header => 3,
            Self::UseDecl => 4,
            Self::UseItem => 5,
            Self::PackageDecl => 6,
            Self::WorkspaceDecl => 7,
            Self::ManifestField => 8,
            Self::PartDecl => 9,
            Self::PortDecl => 10,
            Self::PortField => 11,
            Self::FnDecl => 12,
            Self::TypeDecl => 13,
            Self::EnumDecl => 14,
            Self::TraitDecl => 15,
            Self::TraitField => 16,
            Self::LayerDecl => 17,
            Self::LayerBinding => 18,
            Self::InvariantDecl => 19,
            Self::PropDecl => 20,
            Self::PropParam => 21,
            Self::SpecDecl => 22,
            Self::SpecInvariant => 23,
            Self::TestDecl => 24,
            Self::ParamList => 25,
            Self::Param => 26,
            Self::NeedsClause => 27,
            Self::Contract => 28,
            Self::Origin => 29,
            Self::Path => 30,
            Self::PartMember => 31,
            Self::Block => 32,
            Self::TypeExpr => 33,
            Self::UnitExpr => 34,
            Self::LiteralExpr => 35,
            Self::QuantityExpr => 36,
            Self::FitExpr => 37,
            Self::ToleranceExpr => 38,
            Self::RangeExpr => 39,
            Self::UnaryExpr => 40,
            Self::BinaryExpr => 41,
            Self::PipeExpr => 42,
            Self::FieldExpr => 43,
            Self::IndexExpr => 44,
            Self::CallExpr => 45,
            Self::StructExpr => 46,
            Self::StructField => 47,
            Self::ListExpr => 48,
            Self::TupleExpr => 49,
            Self::ProvideExpr => 50,
            Self::IfExpr => 51,
            Self::MatchExpr => 52,
            Self::MatchArm => 53,
            Self::ForExpr => 54,
            Self::LambdaExpr => 55,
            Self::OriginExpr => 56,
            Self::Pattern => 57,
            Self::Attr => 59,
            Self::AttrArg => 60,
            Self::TypeParam => 61,
            Self::UnitDecl => 62,
            Self::StandardPin => 63,
            Self::ViewRecipe => 64,
            Self::AnchorExpr => 65,
            Self::AsymToleranceExpr => 66,
            Self::CastExpr => 67,
            Self::QuantifierExpr => 68,
            Self::ConnectEndpoint => 69,
            Self::OriginMeta => 70,
            Self::Decreases => 71,
            Self::JoinOption => 72,
            Self::JoinGroupEntry => 73,
            Self::PlacedExpr => 74,
            Self::FactoredUnitExpr => 75,
            Self::ErrorNode => 58,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GreenToken {
    kind: TokenKind,
    text: String,
    width: u32,
}

impl GreenToken {
    pub fn new(kind: TokenKind, text: String) -> Self {
        let width = u32::try_from(text.len()).unwrap_or(u32::MAX);
        Self { kind, text, width }
    }

    pub const fn kind(&self) -> TokenKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn is_trivia(&self) -> bool {
        self.kind.is_trivia()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GreenElement {
    Node(Arc<GreenNode>),
    Token(GreenToken),
}

impl GreenElement {
    pub fn width(&self) -> u32 {
        match self {
            Self::Node(n) => n.width(),
            Self::Token(t) => t.width(),
        }
    }

    pub fn write_text(&self, out: &mut String) {
        match self {
            Self::Node(n) => n.write_text(out),
            Self::Token(t) => out.push_str(t.text()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GreenNode {
    kind: SyntaxKind,
    width: u32,
    hash: u64,
    children: Vec<GreenElement>,
}

impl GreenNode {
    pub fn new(kind: SyntaxKind, children: Vec<GreenElement>) -> Self {
        let mut width: u32 = 0;
        let mut h = FNV_OFFSET;
        h = mix_u64(h, u64::from(kind.tag()));
        h = mix_u64(h, 0xA1);
        for child in &children {
            width = width.saturating_add(child.width());
            match child {
                GreenElement::Node(n) => {
                    h = mix_u64(h, 0xB2);
                    h = mix_u64(h, n.hash);
                }
                GreenElement::Token(t) => {
                    if !t.is_trivia() {
                        h = mix_u64(h, 0xC3);
                        h = mix_u64(h, u64::from(t.kind().as_u16()));
                        h = mix_bytes(h, t.text().as_bytes());
                    }
                }
            }
        }
        Self {
            kind,
            width,
            hash: h,
            children,
        }
    }

    pub fn new_arc(kind: SyntaxKind, children: Vec<GreenElement>) -> Arc<Self> {
        Arc::new(Self::new(kind, children))
    }

    pub const fn kind(&self) -> SyntaxKind {
        self.kind
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn green_hash(&self) -> u64 {
        self.hash
    }

    pub fn children(&self) -> &[GreenElement] {
        &self.children
    }

    pub fn write_text(&self, out: &mut String) {
        for child in &self.children {
            child.write_text(out);
        }
    }

    pub fn text(&self) -> String {
        let cap = usize::try_from(self.width).unwrap_or(0);
        let mut out = String::with_capacity(cap);
        self.write_text(&mut out);
        out
    }

    pub fn red(self: &Arc<Self>) -> RedNode {
        RedNode {
            green: Arc::clone(self),
            offset: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RedNode {
    green: Arc<GreenNode>,
    offset: u32,
}

impl RedNode {
    pub fn kind(&self) -> SyntaxKind {
        self.green.kind()
    }

    pub fn span(&self) -> Span {
        Span::new(self.offset, self.offset.saturating_add(self.green.width()))
    }

    pub fn green(&self) -> &Arc<GreenNode> {
        &self.green
    }

    pub fn children(&self) -> Vec<RedElement> {
        let mut cursor = self.offset;
        let mut out = Vec::with_capacity(self.green.children().len());
        for child in self.green.children() {
            let width = child.width();
            match child {
                GreenElement::Node(n) => {
                    out.push(RedElement::Node(Self {
                        green: Arc::clone(n),
                        offset: cursor,
                    }));
                }
                GreenElement::Token(t) => {
                    out.push(RedElement::Token(RedToken {
                        token: t.clone(),
                        span: Span::new(cursor, cursor.saturating_add(width)),
                    }));
                }
            }
            cursor = cursor.saturating_add(width);
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct RedToken {
    pub token: GreenToken,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum RedElement {
    Node(RedNode),
    Token(RedToken),
}

#[derive(Debug, Default)]
pub struct GreenBuilder {
    stack: Vec<(SyntaxKind, Vec<GreenElement>)>,
}

impl GreenBuilder {
    pub fn new(root: SyntaxKind) -> Self {
        Self {
            stack: vec![(root, Vec::new())],
        }
    }

    pub fn checkpoint(&self) -> usize {
        self.stack.last().map_or(0, |(_, items)| items.len())
    }

    pub fn start_node(&mut self, kind: SyntaxKind) {
        self.stack.push((kind, Vec::new()));
    }

    pub fn start_node_at(&mut self, checkpoint: usize, kind: SyntaxKind) {
        if let Some((_, items)) = self.stack.last_mut() {
            let split = checkpoint.min(items.len());
            let taken: Vec<GreenElement> = items.drain(split..).collect();
            items.push(GreenElement::Node(GreenNode::new_arc(kind, taken)));
        }
    }

    pub fn finish_node(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        if let Some((kind, children)) = self.stack.pop() {
            let node = GreenNode::new_arc(kind, children);
            if let Some((_, parent)) = self.stack.last_mut() {
                parent.push(GreenElement::Node(node));
            }
        }
    }

    pub fn token(&mut self, kind: TokenKind, text: &str) {
        if let Some((_, items)) = self.stack.last_mut() {
            items.push(GreenElement::Token(GreenToken::new(kind, text.to_owned())));
        }
    }

    pub fn finish(mut self) -> Arc<GreenNode> {
        while self.stack.len() > 1 {
            self.finish_node();
        }
        if let Some((kind, children)) = self.stack.pop() {
            GreenNode::new_arc(kind, children)
        } else {
            GreenNode::new_arc(SyntaxKind::SourceFile, Vec::new())
        }
    }
}

pub const fn mix_u64(state: u64, value: u64) -> u64 {
    let mut h = state ^ value;
    h = h.wrapping_mul(FNV_PRIME);
    h ^ (h >> 32)
}

pub fn mix_bytes(mut state: u64, bytes: &[u8]) -> u64 {
    state = mix_u64(state, u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    for &b in bytes {
        state ^= u64::from(b);
        state = state.wrapping_mul(FNV_PRIME);
    }
    state
}
