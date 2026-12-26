use arc_design::Value;

use super::chapter::Chapter;
use super::graph::Place;
use super::head::literal;
use super::page::Page;
use super::piece::{Role, Run};
use super::reach::Reach;
use super::sign::{signed, stated};
use super::speech::capital;

impl<'d> Page<'_, 'd> {
    fn origin(&self, reach: &Reach<'_, 'd>, place: Place<'d>) -> String {
        let speech = self.speech;
        let at = self.graph.origin(place);
        if let Some(origin) = place.fact.origin.as_ref().or(at.fact.origin.as_ref()) {
            let basis = speech.say(origin.basis.text());
            return format!("{}: {}", capital(&basis), speech.say(&origin.reason));
        }
        if place.fact.file.starts_with("std/") {
            return speech.say("Usual value of the method");
        }
        let chapter = |index: usize| speech.fill("Chapter {}", &[&(index + 1).to_string()]);
        let from = self.graph.needs(at.spot()).to_vec();
        let from = if from.is_empty() || !reach.holds(&at.node.path) {
            std::iter::once(at.spot()).chain(from).collect()
        } else {
            from
        };
        let mut behind = self.heads.behind(self.graph, from);
        behind.retain(|index| {
            let head = self.heads.all.get(*index);
            head.is_some_and(|head| !head.nodes().any(|node| node.path == reach.head.path))
        });
        if behind.is_empty()
            && at.node.path == self.design.root.path
            && reach.head.path != at.node.path
            && !literal(&at.fact.formula)
        {
            let mut heads = self.heads.all.iter();
            behind.extend(heads.position(|head| head.node.path == at.node.path));
        }
        behind.sort_unstable();
        if behind.is_empty() {
            let plain = literal(&at.fact.formula) || !matches!(at.fact.value, Value::Number(_));
            return speech.say(if plain {
                "Chosen"
            } else {
                "From the values of this design"
            });
        }
        let all: Vec<String> = behind.into_iter().map(chapter).collect();
        all.join(", ")
    }
}

impl<'d> Chapter<'_, '_, '_, 'd> {
    fn titled(&self, text: &str) -> String {
        let name = self.book.page.step(&self.reach.head.path);
        self.book.page.speech.fill(text, &[&name])
    }

    pub(super) fn inputs(&mut self) {
        let page = self.book.page;
        let head = self.reach.head;
        let own = signed(head);
        let mut rows = Vec::new();
        for place in self.reach.inputs.clone() {
            let one = Self::whole(place);
            let usual = place.fact.file.starts_with("std/") && place.fact.origin.is_none();
            let nothing = place.fact.value.number().is_some_and(|one| one.base == 0.0);
            let helper = own && stated(head, &place.fact.name).is_none();
            let open = place.fact.value.text();
            let open = open.is_some_and(|text| ["auto", "none"].contains(&text));
            if usual && (nothing || helper || open) || place.fact.hidden {
                continue;
            }
            let value = match &place.fact.value {
                Value::Record(_) => page.listed(head, &[place.fact]),
                Value::List(_) | Value::Thing { .. } => continue,
                value => page.speech.shown(value),
            };
            let sign = match place.fact.value {
                Value::Number(_) => vec![Run::Math(self.sign(&one))],
                _ => Vec::new(),
            };
            self.told.insert(one.key());
            rows.push(vec![
                Run::text(capital(&self.label(&one))),
                sign,
                Run::text(value),
                Run::text(page.origin(self.reach, place)),
            ]);
        }
        let heads = self.book.heads(&["Value", "Symbol", "Is", "Where from"]);
        let title = self.titled("Values to start from: {}");
        self.book
            .table((Role::Inputs, title), (&[3, 1, 2, 3], heads), rows);
    }

    pub(super) fn summary(&mut self) {
        let head = self.reach.head;
        let own = signed(head);
        let page = self.book.page;
        let mut rows = Vec::new();
        for fact in &head.facts {
            let place = Place { node: head, fact };
            let kept = !own || stated(head, &fact.name).is_some();
            let skip = ["about", "name", "source", "why"].contains(&fact.name.as_str());
            let plain = match &fact.value {
                Value::Number(_) => true,
                Value::Text(text) => text.split_whitespace().count() < 5,
                _ => false,
            };
            if fact.input || fact.hidden || !kept || skip || !plain {
                continue;
            }
            let one = self.reach.source(place);
            let sign = match fact.value {
                Value::Number(_) => vec![Run::Math(self.sign(&one))],
                _ => Vec::new(),
            };
            rows.push(vec![
                Run::text(capital(&self.label(&Self::whole(place)))),
                sign,
                Run::text(page.speech.shown(&fact.value)),
            ]);
        }
        if rows.len() < 2 {
            return;
        }
        let heads = self.book.heads(&["Result", "Symbol", "Is"]);
        let title = self.titled("Results: {}");
        self.book
            .table((Role::Summary, title), (&[3, 1, 2], heads), rows);
    }
}
