use arc_design::{Fact, Value};
use arc_syntax::Basis;

use super::page::Page;
use super::piece::{Cell, Run};
use super::speech::capital;

impl Page<'_, '_> {
    pub(super) fn main(&self) -> Vec<Vec<Cell>> {
        let facts = self.design.root.facts.iter().filter(|fact| {
            matches!(fact.value, Value::Number(_)) && !fact.hidden && fact.origin.is_none()
        });
        let cell = |fact: &Fact| {
            [
                capital(
                    &self
                        .speech
                        .label(&self.design.root, &fact.name, &fact.value),
                ),
                self.speech.shown(&fact.value),
            ]
        };
        let cells: Vec<Cell> = facts.flat_map(cell).map(Run::text).collect();
        let wide = cells.chunks(4).map(|row| {
            let mut row = row.to_vec();
            row.resize(4, Vec::new());
            row
        });
        wide.collect()
    }

    pub(super) fn given(&self) -> Vec<Vec<Cell>> {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        for node in self.design.root.walk() {
            for fact in &node.facts {
                let Some(origin) = fact
                    .origin
                    .as_ref()
                    .filter(|one| one.basis != Basis::Assumed)
                else {
                    continue;
                };
                let row = vec![
                    Run::text(capital(&self.speech.label(node, &fact.name, &fact.value))),
                    Run::text(self.speech.shown(&fact.value)),
                    Run::text(super::job::source_text(
                        self.speech,
                        &self.speech.say(&origin.reason),
                    )),
                ];
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
        }
        rows
    }

    pub(super) fn assumed(&self) -> Vec<Vec<Cell>> {
        let all = self.design.assumptions(&[]);
        let rows = all.iter().map(|one| {
            let path = one.paths.first().map_or("", String::as_str);
            let (home, name) = path.rsplit_once('.').unwrap_or(("", path));
            let node = self.graph.node(home).unwrap_or(&self.design.root);
            vec![
                Run::text(capital(&self.speech.label(node, name, &one.value))),
                Run::text(self.speech.shown(&one.value)),
                Run::text(self.speech.say(&one.reason)),
                Run::text(self.step(home)),
                Run::text(one.checks.to_string()),
            ]
        });
        rows.collect()
    }

    pub(super) fn sizes(&self) -> Vec<Vec<Cell>> {
        let mut sizes: Vec<(String, String, usize)> = Vec::new();
        for (node, count) in &self.heads.sizes {
            let facts = node.facts.iter().filter(|fact| {
                let number = fact.value.number().is_some() && !fact.input;
                let size = fact.input && fact.value.text().is_some();
                !fact.hidden && (number || size) && fact.name != "about"
            });
            let title = self.speech.title(node);
            let text = self.listed(node, &facts.collect::<Vec<_>>());
            let same = |one: &&mut (String, String, usize)| one.0 == title && one.1 == text;
            if let Some(known) = sizes.iter_mut().find(same) {
                known.2 += count;
                continue;
            }
            let last = sizes.iter().rposition(|(known, ..)| *known == title);
            let place = last.map_or(sizes.len(), |last| last + 1);
            sizes.insert(place, (title, text, *count));
        }
        let rows = sizes
            .iter()
            .enumerate()
            .map(|(index, (title, text, count))| {
                let before = index.checked_sub(1).and_then(|index| sizes.get(index));
                let title = if before.is_none_or(|before| before.0 != *title) {
                    Run::text(title.clone())
                } else {
                    Vec::new()
                };
                vec![title, Run::text(text.clone()), Run::text(count.to_string())]
            });
        rows.collect()
    }

    pub(super) fn toleranced(&self) -> Vec<Vec<Cell>> {
        let mut found: Vec<(String, String, usize)> = Vec::new();
        for node in self.design.root.walk() {
            let mut own: Vec<String> = Vec::new();
            let sizes = node.facts.iter().filter_map(|fact| fact.value.number());
            for size in sizes.filter(|size| size.fit.is_some()) {
                let size = self.speech.number(size);
                if !own.contains(&size) {
                    own.push(size);
                }
            }
            let shape = usize::from(node.nodes.is_empty() && !super::graph::shapeless(node));
            let part = self.owner(&node.path);
            for size in own {
                match found.iter_mut().find(|one| one.0 == part && one.1 == size) {
                    Some(one) => one.2 += shape,
                    None => found.push((part.clone(), size, shape)),
                }
            }
        }
        let rows = found.into_iter().map(|(part, size, count)| {
            vec![
                Run::text(part),
                Run::text(size),
                Run::text(count.max(1).to_string()),
            ]
        });
        rows.collect()
    }

    fn owner(&self, path: &str) -> String {
        let mut at = path;
        loop {
            let named = self.graph.node(at).and_then(|node| node.fact("name"));
            if let Some(name) = named.and_then(Value::text) {
                return self.speech.part(name);
            }
            match at.rsplit_once('.') {
                Some((home, _)) => at = home,
                None => return self.speech.title(&self.design.root),
            }
        }
    }
}
