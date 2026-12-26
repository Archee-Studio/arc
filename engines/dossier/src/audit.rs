use std::collections::BTreeSet;

use crate::piece::{Math, Paper, Piece, Run, Table};

mod scan;

use scan::{check_placeholders, check_text};

pub const INVARIANT_COUNT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuditRule {
    RequiredSections,
    Placeholders,
    MarkupErrors,
    LanguageDrift,
    MonochromeCompliance,
    NumericConsistency,
    TableUniformity,
    OrphanedOrDuplicateItems,
    MathStructure,
    CitationIntegrity,
}

impl AuditRule {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::RequiredSections => "DA01",
            Self::Placeholders => "DA02",
            Self::MarkupErrors => "DA03",
            Self::LanguageDrift => "DA04",
            Self::MonochromeCompliance => "DA05",
            Self::NumericConsistency => "DA06",
            Self::TableUniformity => "DA07",
            Self::OrphanedOrDuplicateItems => "DA08",
            Self::MathStructure => "DA09",
            Self::CitationIntegrity => "DA10",
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RequiredSections => "required_sections",
            Self::Placeholders => "zero_placeholders",
            Self::MarkupErrors => "zero_markup_errors",
            Self::LanguageDrift => "no_language_drift",
            Self::MonochromeCompliance => "monochrome_compliance",
            Self::NumericConsistency => "fv46_numeric_consistency",
            Self::TableUniformity => "table_column_uniformity",
            Self::OrphanedOrDuplicateItems => "no_orphaned_or_duplicate_items",
            Self::MathStructure => "valid_math_structure",
            Self::CitationIntegrity => "citation_integrity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditFinding {
    pub rule: AuditRule,
    pub code: &'static str,
    pub location: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditReport {
    pub pass: bool,
    pub checks_run: usize,
    pub findings: Vec<AuditFinding>,
}

impl AuditReport {
    fn build(findings: Vec<AuditFinding>) -> Self {
        Self {
            pass: findings.is_empty(),
            checks_run: INVARIANT_COUNT,
            findings,
        }
    }
}

fn push(
    out: &mut Vec<AuditFinding>,
    rule: AuditRule,
    loc: impl Into<String>,
    msg: impl Into<String>,
) {
    out.push(AuditFinding {
        rule,
        code: rule.code(),
        location: loc.into(),
        message: msg.into(),
    });
}

#[must_use]
pub fn audit_paper(paper: &Paper) -> AuditReport {
    let mut out = Vec::new();
    let lang = paper.language.as_str();
    if paper.title.name.trim().is_empty() {
        push(
            &mut out,
            AuditRule::RequiredSections,
            "title.name",
            "report title is empty",
        );
    }
    let has_heading = paper
        .pieces
        .iter()
        .any(|p| matches!(p, Piece::Part(_) | Piece::Chapter(..) | Piece::Section(..)));
    if paper.pieces.is_empty() || !has_heading {
        push(
            &mut out,
            AuditRule::RequiredSections,
            "pieces",
            "missing required heading or body",
        );
    }
    let sources: usize = paper
        .pieces
        .iter()
        .map(|p| {
            if let Piece::Sources(v) = p {
                v.len()
            } else {
                0
            }
        })
        .sum();
    let (mut tbl_nums, mut fig_nums) = (BTreeSet::new(), BTreeSet::new());
    check_text(&paper.title.name, lang, "title.name", &mut out);
    check_text(&paper.title.about, lang, "title.about", &mut out);
    for (idx, piece) in paper.pieces.iter().enumerate() {
        let loc = format!("pieces[{idx}]");
        match piece {
            Piece::Part(t) | Piece::Gap(t) => check_text(t, lang, &loc, &mut out),
            Piece::Chapter(a, b) | Piece::Section(a, b) => {
                check_text(a, lang, &loc, &mut out);
                check_text(b, lang, &loc, &mut out);
            }
            Piece::Text(runs) => check_runs(paper, runs, sources, &loc, &mut out),
            Piece::Points(rows) => {
                for (r, runs) in rows.iter().enumerate() {
                    check_runs(paper, runs, sources, &format!("{loc}[{r}]"), &mut out);
                }
            }
            Piece::Table(t) => check_table(paper, t, sources, &loc, &mut tbl_nums, &mut out),
            Piece::Step(s) => {
                check_text(&s.title, lang, &loc, &mut out);
                check_text(&s.why, lang, &loc, &mut out);
                for m in s.sign.iter().chain(&s.lines) {
                    check_math(m, lang, &loc, &mut out);
                }
                for (m, note) in &s.known {
                    check_math(m, lang, &loc, &mut out);
                    check_text(note, lang, &loc, &mut out);
                }
            }
            Piece::Check(c) => {
                for t in [&c.place, &c.say, &c.margin, &c.verdict] {
                    check_text(t, lang, &loc, &mut out);
                }
                check_math(&c.left, lang, &loc, &mut out);
                check_math(&c.right, lang, &loc, &mut out);
            }
            Piece::Choice(c) => {
                check_text(&c.title, lang, &loc, &mut out);
                check_runs(paper, &c.by, sources, &loc, &mut out);
                for (m, a, b) in &c.rows {
                    check_math(m, lang, &loc, &mut out);
                    check_text(a, lang, &loc, &mut out);
                    check_text(b, lang, &loc, &mut out);
                }
            }
            Piece::Figure { number, title, .. } => {
                if title.trim().is_empty() {
                    push(
                        &mut out,
                        AuditRule::OrphanedOrDuplicateItems,
                        &loc,
                        "empty figure title",
                    );
                }
                if !number.trim().is_empty() && !fig_nums.insert(number.trim().to_owned()) {
                    push(
                        &mut out,
                        AuditRule::OrphanedOrDuplicateItems,
                        &loc,
                        format!("duplicate figure `{number}`"),
                    );
                }
                check_text(title, lang, &loc, &mut out);
            }
            Piece::Sources(items) => {
                for (i, item) in items.iter().enumerate() {
                    check_text(item, lang, &format!("{loc}[{i}]"), &mut out);
                }
            }
        }
    }
    AuditReport::build(out)
}

#[must_use]
pub fn audit_rendered(paper: &Paper, rendered: &str) -> AuditReport {
    let mut out = audit_paper(paper).findings;
    for (i, line) in rendered.lines().enumerate() {
        check_text(line, &paper.language, &format!("line:{}", i + 1), &mut out);
    }
    AuditReport::build(out)
}

#[must_use]
pub fn audit_text(rendered: &str, language: &str) -> AuditReport {
    let mut out = Vec::new();
    if rendered.trim().is_empty() {
        push(
            &mut out,
            AuditRule::RequiredSections,
            "rendered",
            "rendered report is empty",
        );
    }
    for (i, line) in rendered.lines().enumerate() {
        check_text(line, language, &format!("line:{}", i + 1), &mut out);
    }
    AuditReport::build(out)
}

fn check_table(
    paper: &Paper,
    t: &Table,
    sources: usize,
    loc: &str,
    nums: &mut BTreeSet<String>,
    out: &mut Vec<AuditFinding>,
) {
    if t.heads.is_empty() {
        push(out, AuditRule::TableUniformity, loc, "table has no headers");
    }
    if !t.wide.is_empty() && t.wide.len() != t.heads.len() {
        push(
            out,
            AuditRule::TableUniformity,
            loc,
            format!("widths {} != heads {}", t.wide.len(), t.heads.len()),
        );
    }
    for (r, row) in t.rows.iter().enumerate() {
        let rloc = format!("{loc}.row[{r}]");
        if row.len() != t.heads.len() {
            push(
                out,
                AuditRule::TableUniformity,
                &rloc,
                format!("cols {} != {}", row.len(), t.heads.len()),
            );
        }
        for cell in row {
            check_runs(paper, cell, sources, &rloc, out);
        }
    }
    for head in &t.heads {
        check_runs(paper, head, sources, &format!("{loc}.head"), out);
    }
    if t.title.trim().is_empty() {
        push(
            out,
            AuditRule::OrphanedOrDuplicateItems,
            loc,
            "empty table title",
        );
    }
    if !t.number.trim().is_empty() && !nums.insert(t.number.trim().to_owned()) {
        push(
            out,
            AuditRule::OrphanedOrDuplicateItems,
            loc,
            format!("duplicate table `{}`", t.number),
        );
    }
    check_text(&t.title, &paper.language, loc, out);
}

fn check_runs(paper: &Paper, runs: &[Run], sources: usize, loc: &str, out: &mut Vec<AuditFinding>) {
    for run in runs {
        match run {
            Run::Text(s) | Run::Strong(s) | Run::Code(s) | Run::Alarm(s) => {
                check_text(s, &paper.language, loc, out);
            }
            Run::Value(path, shown) => {
                let canon = paper.value(path, shown);
                if canon != shown.as_str() {
                    push(
                        out,
                        AuditRule::NumericConsistency,
                        loc,
                        format!("FV46 mismatch `{path}`: `{shown}` != `{canon}`"),
                    );
                }
                check_text(shown, &paper.language, loc, out);
            }
            Run::Math(m) => check_math(m, &paper.language, loc, out),
            Run::Cite(n) => {
                if *n == 0 || *n > sources {
                    push(
                        out,
                        AuditRule::CitationIntegrity,
                        loc,
                        format!("citation [{n}] outside 1..={sources}"),
                    );
                }
            }
        }
    }
}

fn check_math(m: &Math, lang: &str, loc: &str, out: &mut Vec<AuditFinding>) {
    match m {
        Math::Text(s) => check_text(s, lang, loc, out),
        Math::Amount(n, u) => {
            check_text(n, lang, loc, out);
            check_text(u, lang, loc, out);
        }
        Math::Sign(base, subs) => {
            if base.trim().is_empty() {
                push(out, AuditRule::MathStructure, loc, "empty math symbol base");
            }
            subs.iter().for_each(|s| check_placeholders(s, loc, out));
        }
        Math::Mark(_) => {}
        Math::Row(v) => v.iter().for_each(|x| check_math(x, lang, loc, out)),
        Math::Over(a, b) => {
            if b.size() == 0 {
                push(
                    out,
                    AuditRule::MathStructure,
                    loc,
                    "empty fraction denominator",
                );
            }
            check_math(a, lang, loc, out);
            check_math(b, lang, loc, out);
        }
        Math::Power(a, b) => {
            check_math(a, lang, loc, out);
            check_math(b, lang, loc, out);
        }
        Math::Root(x) | Math::Wrap(_, x, _) => check_math(x, lang, loc, out),
        Math::Call(name, args) => {
            if name.trim().is_empty() {
                push(out, AuditRule::MathStructure, loc, "empty math call name");
            }
            args.iter().for_each(|x| check_math(x, lang, loc, out));
        }
    }
}

#[cfg(test)]
#[path = "audit.test.rs"]
mod tests;
