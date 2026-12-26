use arc_design::Assumption;
use clap::ValueEnum;
use serde::Serialize;

use super::cascade;
use crate::Problem;
use crate::ask::note::Note;
use crate::gap::unchecked::Unchecked;
use crate::show::owed::Sheet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Only {
    Fail,
    Notes,
    Unchecked,
    Assumptions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Detail {
    Slim,
    Full,
}

#[derive(Clone, Copy)]
pub(crate) struct Show<'a> {
    pub(crate) policy: super::Policy,
    pub(crate) json: bool,
    pub(crate) only: &'a [Only],
    pub(crate) detail: Detail,
}

impl Show<'_> {
    pub(crate) fn has(&self, kind: Only) -> bool {
        self.only.is_empty() || self.only.contains(&kind)
    }

    pub(crate) const fn all(&self) -> bool {
        self.only.is_empty()
    }
}

pub(crate) fn tally(held: usize, all: usize, word: &str) -> String {
    if all == 0 {
        format!("no {word}s")
    } else {
        format!("{held} of {all} {word}s hold")
    }
}

#[derive(Serialize)]
pub(crate) struct Slice<'d> {
    pub(crate) pass: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) problems: Option<Vec<&'d Problem>>,
    #[serde(skip_serializing_if = "cascade::is_zero")]
    pub(crate) suppressed_cascades: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) sheets: Option<&'d [Sheet]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) notes: Option<&'d [Note]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) unchecked: Option<&'d [Unchecked]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) assumptions: Option<Vec<&'d Assumption>>,
}

pub(crate) struct Parts<'d> {
    pub(crate) pass: bool,
    pub(crate) problems: &'d [Problem],
    pub(crate) sheets: &'d [Sheet],
    pub(crate) notes: &'d [Note],
    pub(crate) unchecked: &'d [Unchecked],
    pub(crate) assumptions: Vec<&'d Assumption>,
}

impl<'d> Slice<'d> {
    pub(crate) fn of(show: Show<'_>, parts: Parts<'d>) -> Self {
        let fail = show.has(Only::Fail);
        let filtered =
            fail.then(|| cascade::filter_with(parts.problems, show.detail, show.policy.errors()));
        let suppressed_cascades = filtered.as_ref().map_or(0, |f| f.suppressed);
        let problems = filtered.map(|f| f.shown);
        Self {
            pass: parts.pass,
            problems,
            suppressed_cascades,
            sheets: fail.then_some(parts.sheets),
            notes: show.has(Only::Notes).then_some(parts.notes),
            unchecked: show.has(Only::Unchecked).then_some(parts.unchecked),
            assumptions: show.has(Only::Assumptions).then_some(parts.assumptions),
        }
    }

    pub(crate) fn json(&self) -> Result<String, String> {
        let text = serde_json::to_string(self).map_err(|err| format!("{err}\n"))?;
        Ok(format!("{text}\n"))
    }
}
