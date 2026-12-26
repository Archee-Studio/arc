use std::collections::BTreeMap;

use arc_design::{Design, Hint, Holds, Library, Parsed, Word, deprecation_message, survey};
use arc_rules::{CompiledRules, judge_compiled};
use arc_syntax::{Expr, ExprKind, Field, Member, Report, Source, nearest};
use lsp_types::{Diagnostic, DiagnosticSeverity as Weight, DiagnosticTag, Range};

use crate::Trouble;
use crate::store::Store;
use crate::text::{Lines, reported};
use crate::view::View;

pub(crate) type Faults = BTreeMap<String, Vec<Diagnostic>>;

const SOLIDS: &str = "arc 0.1.0

part all {
  a = cylinder { d = 1 mm, length = 1 mm }
  b = tube { d = 2 mm, bore = 1 mm, length = 1 mm }
  c = cone { d = 2 mm, d_end = 1 mm, length = 1 mm }
  d = block { length = 1 mm, width = 1 mm, height = 1 mm }
  e = extrude { outline = [[0 mm, 0 mm], [1 mm, 0 mm], [0 mm, 1 mm]], length = 1 mm }
  f = revolve { outline = [[0 mm, 0 mm], [1 mm, 0 mm], [0 mm, 1 mm]] }
  g = sweep { path = [[0 mm, 0 mm, 0 mm], [9 mm, 0 mm, 0 mm]], d = 1 mm }
  join a, b, c, d, e, f, g
}
";

pub(crate) fn solids() -> Option<Design> {
    let read = |name: &str| (name == "all.arcl").then(|| SOLIDS.to_owned());
    let library = Library::load("all.arcl", &read).ok()?;
    survey(&library).design.map(|(design, _)| design)
}

fn fault(range: Range, weight: Weight, message: &str, fix: &str) -> Diagnostic {
    let message = if fix.is_empty() {
        message.to_owned()
    } else {
        format!("{message}\nfix: {fix}")
    };
    Diagnostic {
        range,
        severity: Some(weight),
        source: Some("arc".to_owned()),
        message,
        ..Diagnostic::default()
    }
}

fn add(out: &mut Faults, file: &str, fault: Diagnostic) {
    let held = out.entry(file.to_owned()).or_default();
    if !held.contains(&fault) {
        held.push(fault);
    }
}

fn told(report: &Report, weight: Weight, out: &mut Faults) {
    let range = reported(report);
    add(
        out,
        &report.file,
        fault(range, weight, &report.message, &report.fix),
    );
}

fn lined(store: &Store, file: &str, line: usize) -> Range {
    let parsed = store.parsed(file);
    let text = parsed.as_ref().map_or("", |parsed| &parsed.source.text);
    Lines::new(text).whole(line)
}

struct Stray<'s> {
    source: &'s Source,
    found: Vec<Report>,
}

impl Stray<'_> {
    fn one(&mut self, name: &str, known: &[&str], expr: &Expr) {
        match &expr.kind {
            ExprKind::List(items) => items.iter().for_each(|item| self.one(name, known, item)),
            ExprKind::Text(text) if !known.contains(&text.as_str()) => {
                self.found.push(Report::new(
                    self.source,
                    expr.span,
                    format!("`{name}` knows no \"{text}\""),
                    format!("use {}", known.join(", ")),
                ));
            }
            _ => {}
        }
    }

    fn walk(&mut self, owner: &str, words: &[Word], expr: &Expr) {
        match &expr.kind {
            ExprKind::List(items) => items.iter().for_each(|item| self.walk(owner, words, item)),
            ExprKind::Record { of: None, fields } => {
                for field in fields {
                    self.field(owner, words, field);
                }
            }
            _ => {}
        }
    }

    fn field(&mut self, owner: &str, words: &[Word], field: &Field) {
        let name = field.name.text.as_str();
        if let Some(word) = words.iter().find(|word| word.name == name) {
            match word.holds {
                Holds::Record(inner) => self.walk(name, inner, &field.value),
                Holds::One(known) => self.one(name, known, &field.value),
                Holds::Plain(_) | Holds::Place => {}
            }
            return;
        }
        let known = words.iter().map(|word| word.name);
        let fix = nearest(name, known.clone()).map_or_else(
            || format!("it takes {}", known.collect::<Vec<_>>().join(", ")),
            |near| format!("did you mean `{near}`?"),
        );
        self.found.push(Report::new(
            self.source,
            field.name.span,
            format!("`{owner}` takes no `{name}`"),
            fix,
        ));
    }
}

fn strays(parsed: &Parsed, hints: &[Hint]) -> Vec<Report> {
    let mut stray = Stray {
        source: &parsed.source,
        found: Vec::new(),
    };
    let mut see = |field: &Field| {
        if let Some(hint) = hints.iter().find(|hint| hint.name == field.name.text) {
            stray.walk(hint.name, hint.words, &field.value);
        }
    };
    for member in parsed.file.parts.iter().flat_map(|part| &part.members) {
        let Member::Set(field) = member else { continue };
        see(field);
        if let ExprKind::Record {
            of: Some(_),
            fields,
        } = &field.value.kind
        {
            fields.iter().for_each(&mut see);
        }
    }
    stray.found
}

pub(crate) fn cad_fields(parsed: &Parsed) -> impl Iterator<Item = &[Field]> {
    parsed
        .file
        .parts
        .iter()
        .flat_map(|part| &part.members)
        .filter_map(|member| {
            let Member::Set(cad) = member else {
                return None;
            };
            let ExprKind::Record { of: None, fields } = &cad.value.kind else {
                return None;
            };
            (cad.name.text == "cad").then_some(fields.as_slice())
        })
}

fn deprecated(parsed: &Parsed) -> impl Iterator<Item = Report> {
    cad_fields(parsed).flatten().filter_map(|field| {
        let message = deprecation_message(&field.name.text)?;
        Some(Report::new(
            &parsed.source,
            field.name.span,
            message,
            "run `arc verify --fix`",
        ))
    })
}

pub(crate) fn design(store: &Store, view: &View, hints: &[Hint], out: &mut Faults) {
    for report in view.reports.iter().chain(&view.survey.reports) {
        told(report, Weight::ERROR, out);
    }
    for report in &view.survey.needs {
        told(report, Weight::INFORMATION, out);
    }
    for report in &strays(&view.parsed, hints) {
        told(report, Weight::WARNING, out);
    }
    for report in deprecated(&view.parsed) {
        let range = reported(&report);
        let mut diag = fault(range, Weight::WARNING, &report.message, &report.fix);
        diag.code = Some(lsp_types::NumberOrString::String("ARC1002".into()));
        diag.tags = Some(vec![DiagnosticTag::DEPRECATED]);
        add(out, &report.file, diag);
    }
    let checks = view
        .survey
        .design
        .iter()
        .flat_map(|(design, _)| &design.checks);
    for check in checks.filter(|check| !check.pass) {
        let say = check.say.as_deref().unwrap_or("a check fails");
        let message = format!("{}: {say}\nneeds {}", check.path, check.detail);
        let range = lined(store, &check.file, check.line);
        add(out, &check.file, fault(range, Weight::ERROR, &message, ""));
    }
}

pub(crate) fn rules(view: &View, designs: &[&Design], solids: Option<&Design>, out: &mut Faults) {
    for report in &view.reports {
        told(report, Weight::ERROR, out);
    }
    if !view.reports.is_empty() {
        return;
    }
    let source = &view.parsed.source;
    let compiled = CompiledRules::parse(source);
    let wrong = |design: &Design| judge_compiled(&compiled, design).err().unwrap_or_default();
    let mut all = designs.iter().map(|design| wrong(design));
    let found = if let Some(first) = all.next() {
        all.fold(first, |kept, next| {
            kept.into_iter().filter(|one| next.contains(one)).collect()
        })
    } else {
        let lines = Lines::new(&source.text);
        let binds = view.parsed.file.rules.iter().flat_map(|rule| &rule.binds);
        let kinds: Vec<Range> = binds.map(|(_, kind)| lines.range(kind.span)).collect();
        let mut found = solids.map(wrong).unwrap_or_default();
        found.retain(|report| !kinds.contains(&reported(report)));
        found
    };
    for report in &found {
        told(report, Weight::ERROR, out);
    }
}

pub(crate) fn deep(store: &Store, troubles: &[Trouble], out: &mut Faults) {
    for trouble in troubles {
        let weight = if trouble.note {
            Weight::INFORMATION
        } else {
            Weight::ERROR
        };
        let range = lined(store, &trouble.file, trouble.line);
        let found = fault(range, weight, &trouble.message, &trouble.fix);
        add(out, &trouble.file, found);
    }
}
