use super::judge::Row;
use super::math::{Words, Writer};
use super::page::Page;
use super::piece::{Cell, Check, Math, Run};
use super::reach::Reach;
use super::rule::{Verdict, Way, percent};
use super::sign::Signs;
use super::speech::{Speech, capital};

mod eco;
mod equality;
mod provenance;
mod trace;

pub use eco::{
    BomChange, BomChangeKind, BomLine, CheckChange, CheckOutcome, EcoReport, ParamChange,
    ParamValue, RevisionSnapshot, build_eco, render_eco_markdown, render_eco_typst,
};
pub use equality::{EqualityMismatch, EqualityReport, FormulaClaim, prove_dossier_equality};
pub use provenance::{
    FactOrigin, FactRecord, ProvenanceIssue, ProvenanceIssueKind, ProvenanceLedger,
    build_provenance_ledger,
};
pub use trace::{CheckBinding, NeedTrace, SpecNeed, TraceabilityReport, prove_spec_traceability};

#[cfg(test)]
#[path = "proof.test.rs"]
mod tests;

const SHORT: usize = 42;

pub(super) fn shown(text: &str) -> Math {
    match text.split_once('\u{a0}') {
        Some((number, unit)) => Math::Amount(number.to_owned(), unit.trim().to_owned()),
        None => Math::Amount(text.trim().to_owned(), String::new()),
    }
}

const FAILS: &str = include_str!("fails.txt");

pub(super) fn warns(speech: Speech, say: &str) -> bool {
    let say = say.to_lowercase();
    let own = speech.known("words that start a fault").unwrap_or_default();
    FAILS.lines().chain(own.split(", ")).any(|start| {
        let rest = say.strip_prefix(start);
        rest.is_some_and(|rest| rest.starts_with(' '))
    })
}

impl<'d> Page<'_, 'd> {
    pub(super) fn margin(&self, margin: Option<f64>, verdict: Verdict) -> String {
        margin.map_or_else(
            || "\u{2013}".to_owned(),
            |margin| self.speech.digits(&percent(margin, verdict)),
        )
    }

    pub(super) fn verdict(&self, verdict: Verdict) -> String {
        self.speech.say(match verdict {
            Verdict::Holds => "holds",
            Verdict::Fails => "fails",
        })
    }

    pub(super) fn check(&self, (row, count): (&Row<'d>, usize)) -> Check {
        let many = if count > 1 {
            format!(" (\u{d7}{count})")
        } else {
            String::new()
        };
        let sides = row.sides.as_ref();
        let name = self.pointed(row).map(|(_, name)| Math::Text(name));
        let left = sides.map_or_else(
            || Math::Row(Vec::new()),
            |sides| Math::equal(name.into_iter().chain([shown(&sides.value)]).collect()),
        );
        let right = sides.map_or_else(
            || Math::Row(Vec::new()),
            |sides| Math::row(vec![Math::Mark(sides.way.mark()), shown(&sides.limit)]),
        );
        Check {
            place: self.step(&row.node.path),
            say: format!("{}{many}", capital(&row.say(self.speech))),
            left,
            right,
            margin: self.margin(sides.map(|sides| sides.margin), row.check.pass.into()),
            verdict: self.verdict(row.check.pass.into()),
            pass: row.check.pass,
        }
    }

    pub(super) fn signed(
        &self,
        reach: &Reach<'_, 'd>,
        signs: &Signs<'_>,
        (row, count): (&Row<'d>, usize),
    ) -> Check {
        let mut check = self.check((row, count));
        if check.pass && (row.check.file.starts_with("std/") || warns(self.speech, &check.say)) {
            check.say = self.speech.fill("Guards against: {}", &[&check.say]);
        }
        let Some(sides) = row.sides.as_ref() else {
            return check;
        };
        let writer = Writer {
            reach,
            signs,
            speech: self.speech,
            scope: sides.node,
            words: Words::Names,
        };
        let side = |text: &str, value: &str| {
            let name = writer.text(text).filter(|name| name.size() < SHORT);
            let name = name.filter(|name| !matches!(name, Math::Amount(..)));
            Math::equal(name.into_iter().chain([shown(value)]).collect())
        };
        check.left = side(&sides.left, &sides.value);
        let right = side(&sides.right, &sides.limit);
        check.right = Math::row(vec![Math::Mark(sides.way.mark()), right]);
        check
    }

    pub(super) fn kept<'r>(rows: &[&'r Row<'d>]) -> Vec<(&'r Row<'d>, usize)> {
        let mut kept: Vec<(&Row<'d>, usize)> = Vec::new();
        for row in rows {
            let same = |known: &&mut (&Row<'d>, usize)| {
                let (a, b) = (known.0.check, row.check);
                (a.test.as_str(), &a.say, a.pass) == (b.test.as_str(), &b.say, b.pass)
            };
            let margin = |row: &Row<'d>| row.sides.as_ref().map_or(f64::MAX, |sides| sides.margin);
            match kept.iter_mut().find(same) {
                Some(known) => {
                    known.1 += 1;
                    if margin(row) < margin(known.0) {
                        known.0 = row;
                    }
                }
                None => kept.push((row, 1)),
            }
        }
        kept
    }

    pub(super) fn folded(&self, rows: &[&Row<'d>]) -> Vec<Check> {
        let kept = Self::kept(rows).into_iter();
        kept.map(|one| self.check(one)).collect()
    }
}

pub(super) fn cells(check: &Check, place: Option<&str>) -> Vec<Cell> {
    let verdict = if check.pass {
        Run::text(check.verdict.clone())
    } else {
        vec![Run::Alarm(check.verdict.clone())]
    };
    let result = Math::row(vec![check.left.clone(), check.right.clone()]);
    let mut row = vec![
        Run::text(check.say.clone()),
        vec![Run::Math(result)],
        Run::text(check.margin.clone()),
        verdict,
    ];
    if let Some(place) = place {
        row.insert(0, Run::text(place));
    }
    row
}

impl Way {
    pub(super) const fn mark(self) -> char {
        match self {
            Self::Below => '<',
            Self::AtMost => '\u{2264}',
            Self::Above => '>',
            Self::AtLeast => '\u{2265}',
        }
    }
}
