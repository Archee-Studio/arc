use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use arc_design::{Hint, Library, Of, Parsed, PartMemo, Seen, Survey, Value, survey_with_memo};
use arc_syntax::Report;

use crate::names::{Home, Mark, marks};
use crate::store::Store;
use crate::text::line_starts;

#[derive(Debug)]
pub(crate) struct View {
    pub(crate) parsed: Arc<Parsed>,
    pub(crate) library: Option<Library>,
    pub(crate) far: Vec<Library>,
    pub(crate) reports: Vec<Report>,
    pub(crate) survey: Survey,
    pub(crate) marks: Vec<Mark>,
    pub(crate) asked: BTreeSet<String>,
    pub(crate) line_starts: Vec<usize>,
    paths: HashMap<String, usize>,
}

pub(crate) fn ruled(name: &str) -> bool {
    name.ends_with(".arql")
}

fn far(store: &Store, parsed: &Parsed, wide: Wide) -> (Vec<Library>, BTreeSet<String>) {
    let mut wanted: BTreeSet<&str> = BTreeSet::new();
    for rule in &parsed.file.rules {
        wanted.extend(rule.binds.iter().map(|(_, kind)| kind.text.as_str()));
    }
    let names = match wide {
        Wide::Open => store.open.keys().cloned().collect(),
        Wide::Disk => store.everything(),
    };
    let stock = store
        .stock()
        .iter()
        .map(|parsed| parsed.source.name.clone());
    let mut out = Vec::new();
    let mut asked = BTreeSet::new();
    for name in names.into_iter().filter(|name| !ruled(name)).chain(stock) {
        let holds = store.parsed(&name).is_some_and(|parsed| {
            let mut parts = parsed.file.parts.iter();
            parts.any(|part| wanted.contains(part.name.text.as_str()))
        });
        if holds {
            let (library, _, used) = store.library(&name);
            out.push(library);
            asked.extend(used);
        }
    }
    (out, asked)
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Wide {
    Open,
    Disk,
}

impl View {
    pub(crate) fn new(
        store: &Store,
        name: &str,
        hints: &'static [Hint],
        wide: Wide,
    ) -> Option<Self> {
        let mut memo = PartMemo::new();
        Self::new_with_memo(store, name, hints, wide, &mut memo)
    }

    pub(crate) fn new_with_memo(
        store: &Store,
        name: &str,
        hints: &'static [Hint],
        wide: Wide,
        memo: &mut PartMemo,
    ) -> Option<Self> {
        let parsed = store.parsed(name)?;
        if ruled(name) {
            let (far, mut asked) = far(store, &parsed, wide);
            asked.insert(name.to_owned());
            return Some(Self {
                marks: marks(&parsed, None, &far, hints),
                reports: parsed.reports.clone(),
                line_starts: line_starts(&parsed.source.text),
                parsed,
                library: None,
                far,
                survey: Survey::default(),
                asked,
                paths: HashMap::new(),
            });
        }
        let (library, reports, asked) = store.library(name);
        let survey = match wide {
            Wide::Open => survey_with_memo(&library, memo),
            Wide::Disk => Survey::default(),
        };
        let paths = survey.seen.iter().enumerate();
        Some(Self {
            marks: marks(&parsed, Some(&library), &[], hints),
            paths: paths.map(|(at, seen)| (seen.path.clone(), at)).collect(),
            line_starts: line_starts(&parsed.source.text),
            parsed,
            library: Some(library),
            far: Vec::new(),
            reports,
            survey,
            asked,
        })
    }

    pub(crate) fn home(&self, part: &str) -> Option<Home<'_>> {
        let library = self.library.as_ref()?;
        let mut parts = self.parsed.file.parts.iter();
        Some(Home {
            library,
            file: library.root(),
            part: parts.position(|own| own.name.text == part)?,
        })
    }

    pub(crate) fn mark(&self, offset: usize) -> Option<&Mark> {
        let from = self.marks.partition_point(|mark| mark.span.start <= offset);
        let before = self.marks.get(..from)?.iter().rev().take(2);
        before
            .into_iter()
            .find(|mark| (mark.span.start..=mark.span.end).contains(&offset))
    }

    fn follow(&self, seen: &Seen, trail: &[String]) -> Option<Value> {
        let (first, rest) = trail.split_first()?;
        let mut value = seen.values.get(first)?;
        for name in rest {
            value = match value {
                Value::Thing { path, .. } => {
                    let next = self.survey.seen.get(*self.paths.get(path)?)?;
                    next.values.get(name)?
                }
                other => other.field(name)?,
            };
        }
        Some(value.clone())
    }

    pub(crate) fn values(&self, part: usize, trail: &[String]) -> Vec<(&str, Value)> {
        let Some(library) = &self.library else {
            return Vec::new();
        };
        let own = library.root();
        let seen = self.survey.seen.iter();
        seen.filter(|seen| matches!(seen.of, Of::Part(file, at) if (file, at) == (own, part)))
            .filter_map(|seen| Some((seen.path.as_str(), self.follow(seen, trail)?)))
            .collect()
    }
}
