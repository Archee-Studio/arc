use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use arc_solid::Body;
use arc_syntax::{Member, Report, Span};

use super::{Builder, Design, bodies};
use crate::eval::{Engine, Found, Gap};
use crate::lever::Ask;
use crate::library::{Library, Of};
use crate::memo::PartMemo;
use crate::value::Value;

#[derive(Debug)]
pub struct Seen {
    pub path: String,
    pub of: Of,
    pub main: bool,
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Default)]
pub struct Survey {
    pub design: Option<(Design, Vec<Body>)>,
    pub reports: Vec<Report>,
    pub needs: Vec<Report>,
    pub seen: Vec<Seen>,
}

impl Builder<'_, '_> {
    fn visit(&mut self, id: usize) -> Found<()> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        let home = scope.home_file(engine);
        for field in scope.given {
            if engine.has(&scope, &field.name.text) {
                drop(engine.get(id, &field.name, home));
            }
        }
        for member in engine.active_members(id, &scope)? {
            if let Some(name) = member.name() {
                drop(engine.get(id, name, scope.file));
            }
            if let Member::Check { label, test, say } = member {
                drop(self.test(id, label.as_ref(), test, say.as_ref()));
            }
        }
        self.placer.sweep(id)
    }

    fn sweep(&mut self, from: usize) {
        let mut id = from;
        while self.placer.engine.scope(id).is_ok() {
            drop(self.visit(id));
            id += 1;
        }
    }
}

fn needs(library: &Library, target: (usize, usize)) -> Vec<Report> {
    let ask = Ask::default();
    let engine = Engine::new(library, &ask);
    let part = library.part(target);
    if let Some((id, part)) = engine.root(target, Gap::Told).zip(part) {
        for member in &part.members {
            if let Member::In(input) = member
                && input.value.is_none()
            {
                drop(engine.get(id, &input.name, target.0));
            }
        }
    }
    engine.take()
}

fn finish(library: &Library, builder: Builder<'_, '_>, root: super::Node) -> Survey {
    let source = builder.placer.engine.source(library.root());
    let design = builder.finish(source.name.clone(), root);
    match bodies(&design.root) {
        Ok(solids) => Survey {
            design: Some((design, solids)),
            ..Survey::default()
        },
        Err((message, fix)) => Survey {
            reports: vec![Report::new(&source, Span::default(), message, fix)],
            ..Survey::default()
        },
    }
}

#[must_use]
pub fn survey(library: &Library) -> Survey {
    let mut memo = PartMemo::temporary();
    survey_with_memo(library, &mut memo)
}

#[must_use]
pub fn survey_with_memo(library: &Library, memo: &mut PartMemo) -> Survey {
    let memo_cell = RefCell::new(std::mem::take(memo));
    let out = run_survey(library, &memo_cell);
    *memo = memo_cell.into_inner();
    out
}

fn run_survey(library: &Library, memo: &RefCell<PartMemo>) -> Survey {
    let ask = Ask::default();
    let engine = Engine::new(library, &ask);
    let file = library.root();
    let Some(loaded) = library.files.get(file) else {
        return Survey::default();
    };
    let main = loaded.main().map(|main| (file, main));
    let lacking = main.map_or_else(Vec::new, |main| needs(library, main));
    let mut out = Survey::default();
    let mut from = 0;
    if let Some(id) = main.and_then(|main| engine.root(main, Gap::Quiet)) {
        let mut builder = Builder::new(&engine, Some(memo));
        match builder.root(id) {
            Ok(root) => {
                out = finish(library, builder, root);
                from = engine.inside().len();
            }
            Err(reports) => out.reports = reports,
        }
    }
    let mut covered = BTreeSet::new();
    let mut extra_seen = Vec::new();
    if let Some((design, _)) = &out.design {
        for node in design.root.walk() {
            if node.solid {
                continue;
            }
            let same_file = node.facts.is_empty()
                || node
                    .facts
                    .iter()
                    .any(|fact| fact.file == loaded.source.name);
            if same_file
                && let Some(idx) = loaded
                    .file
                    .parts
                    .iter()
                    .position(|part| part.name.text == node.of)
            {
                covered.insert(idx);
                extra_seen.push(Seen {
                    path: node.path.clone(),
                    of: Of::Part(file, idx),
                    main: node.path == design.root.path,
                    values: node
                        .facts
                        .iter()
                        .map(|fact| (fact.name.clone(), fact.value.clone()))
                        .collect(),
                });
            }
        }
    }
    let mut builder = Builder::new(&engine, Some(memo));
    builder.sweep(from);
    for part in 0..loaded.file.parts.len() {
        if covered.contains(&part) {
            continue;
        }
        let used = |of: Of| matches!(of, Of::Part(own, at) if (own, at) == (file, part));
        if engine.inside().iter().any(|scope| used(scope.of)) {
            continue;
        }
        let from = engine.inside().len();
        engine.root((file, part), Gap::Quiet);
        builder.sweep(from);
    }
    let mut seen_reports = crate::eval::ReportSet::default();
    for report in std::mem::take(&mut out.reports) {
        seen_reports.push(report);
    }
    for report in engine.take() {
        seen_reports.push(report);
    }
    out.reports = seen_reports.take();
    out.needs = lacking;
    let scopes = engine.inside();
    let interner = engine.symbols.borrow();
    let mut seen_paths = BTreeSet::new();
    out.seen = scopes
        .iter()
        .map(|scope| {
            seen_paths.insert(scope.path.clone());
            Seen {
                path: scope.path.clone(),
                of: scope.of,
                main: scope.home.is_none(),
                values: scope.values(&interner),
            }
        })
        .collect();
    for entry in extra_seen {
        if seen_paths.insert(entry.path.clone()) {
            out.seen.push(entry);
        }
    }
    out
}
