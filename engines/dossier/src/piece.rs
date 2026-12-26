use crate::drawing::Drawing;
use crate::layout::ReportLayout;

#[derive(Clone, Debug, PartialEq)]
pub enum Math {
    Text(String),
    Amount(String, String),
    Sign(String, Vec<String>),
    Mark(char),
    Row(Vec<Self>),
    Over(Box<Self>, Box<Self>),
    Power(Box<Self>, Box<Self>),
    Root(Box<Self>),
    Wrap(char, Box<Self>, char),
    Call(String, Vec<Self>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    Text(String),
    Strong(String),
    Code(String),
    Alarm(String),
    Value(String, String),
    Math(Math),
    Cite(usize),
}

pub type Cell = Vec<Run>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Inputs,
    Summary,
    Plain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub role: Role,
    pub number: String,
    pub title: String,
    pub wide: Vec<u8>,
    pub heads: Vec<Cell>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub title: String,
    pub sign: Option<Math>,
    pub why: String,
    pub lines: Vec<Math>,
    pub known: Vec<(Math, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub place: String,
    pub say: String,
    pub left: Math,
    pub right: Math,
    pub margin: String,
    pub verdict: String,
    pub pass: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub title: String,
    pub by: Vec<Run>,
    pub rows: Vec<(Math, String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Part(String),
    Chapter(String, String),
    Section(String, String),
    Text(Vec<Run>),
    Points(Vec<Vec<Run>>),
    Table(Table),
    Step(Step),
    Check(Check),
    Choice(Choice),
    Figure {
        number: String,
        title: String,
        drawing: Drawing,
    },
    Gap(String),
    Sources(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub name: String,
    pub about: String,
    pub project: String,
    pub number: String,
    pub revision: String,
    pub date: String,
    pub organisation: String,
    pub department: String,
    pub people: Vec<(String, String)>,
}

impl Title {
    #[must_use]
    pub fn has_meta(&self) -> bool {
        !self.project.is_empty()
            || !self.number.is_empty()
            || !self.revision.is_empty()
            || !self.date.is_empty()
            || !self.organisation.is_empty()
            || !self.department.is_empty()
            || !self.people.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    pub layout: ReportLayout,
    pub title: Title,
    pub language: String,
    pub words: Vec<(&'static str, String)>,
    pub values: Vec<(String, String)>,
    pub pieces: Vec<Piece>,
}

impl Math {
    #[must_use]
    pub fn row(all: Vec<Self>) -> Self {
        let mut out = Vec::new();
        for one in all {
            match one {
                Self::Row(inner) => out.extend(inner),
                one => out.push(one),
            }
        }
        if out.len() == 1
            && let Some(one) = out.pop()
        {
            return one;
        }
        Self::Row(out)
    }

    #[must_use]
    pub fn join(all: Vec<Self>, mark: char) -> Self {
        let mut out = Vec::new();
        for one in all {
            if !out.is_empty() {
                out.push(Self::Mark(mark));
            }
            out.push(one);
        }
        Self::row(out)
    }

    #[must_use]
    pub fn equal(all: Vec<Self>) -> Self {
        let mut kept: Vec<Self> = Vec::new();
        for one in all {
            if kept.last() != Some(&one) {
                kept.push(one);
            }
        }
        Self::join(kept, '=')
    }

    #[must_use]
    pub fn spot(&self, sign: &Self) -> Option<usize> {
        fn walk(one: &Math, sign: &Math, at: &mut usize) -> bool {
            *at += 1;
            if one == sign {
                return true;
            }
            match one {
                Math::Row(all) | Math::Call(_, all) => all.iter().any(|one| walk(one, sign, at)),
                Math::Over(a, b) | Math::Power(a, b) => walk(a, sign, at) || walk(b, sign, at),
                Math::Root(one) | Math::Wrap(_, one, _) => walk(one, sign, at),
                _ => false,
            }
        }
        let mut at = 0;
        walk(self, sign, &mut at).then_some(at)
    }

    #[must_use]
    pub fn size(&self) -> usize {
        match self {
            Self::Text(text) => text.chars().count(),
            Self::Amount(number, unit) => number.chars().count() + unit.chars().count() + 1,
            Self::Sign(_, subs) => 1 + subs.iter().map(String::len).sum::<usize>().div_ceil(2),
            Self::Mark(_) => 2,
            Self::Row(all) => all.iter().map(Self::size).sum(),
            Self::Over(a, b) => a.size().max(b.size()),
            Self::Power(a, b) => a.size() + b.size().div_ceil(2),
            Self::Root(one) => one.size() + 1,
            Self::Wrap(_, one, _) => one.size() + 2,
            Self::Call(name, all) => {
                name.len() + 2 + all.iter().map(|one| one.size() + 2).sum::<usize>()
            }
        }
    }
}

pub(crate) const ENOUGH: usize = 3;
pub(crate) const HEAD: usize = 2;
pub(crate) const TAIL: usize = 3;

impl Table {
    #[must_use]
    pub fn held(&self, at: usize) -> bool {
        let count = self.rows.len();
        let last = HEAD.max(count.saturating_sub(TAIL));
        at + 1 < count && (at + 1 < HEAD || at >= last)
    }
}
const BROKEN: usize = 46;

#[must_use]
pub(crate) fn broken(sign: Option<&Math>, lines: &[Math]) -> bool {
    lines.iter().chain(sign).map(Math::size).sum::<usize>() > BROKEN
}

impl Paper {
    #[must_use]
    pub fn word<'a>(&'a self, key: &'a str) -> &'a str {
        let found = self.words.iter().find(|(one, _)| *one == key);
        found.map_or(key, |(_, text)| text.as_str())
    }

    #[must_use]
    pub fn value<'a>(&'a self, path: &str, shown: &'a str) -> &'a str {
        let found = self.values.iter().find(|(one, _)| one == path);
        found.map_or(shown, |(_, text)| text.as_str())
    }

    #[must_use]
    pub fn chapters(&self) -> bool {
        let chapters = self.pieces.iter();
        self.layout == ReportLayout::Technical
            && chapters
                .filter(|one| matches!(one, Piece::Chapter(..)))
                .count()
                > ENOUGH
    }

    #[must_use]
    pub fn cover(&self) -> bool {
        self.layout == ReportLayout::Technical && (self.chapters() || self.title.has_meta())
    }
}

impl Run {
    #[must_use]
    pub fn text(text: impl Into<String>) -> Vec<Self> {
        vec![Self::Text(text.into())]
    }
}
