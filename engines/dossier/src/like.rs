use arc_design::{Fact, HINTS, Node, Value};

use super::chapter::Chapter;
use super::graph::Place;
use super::piece::{Cell, Choice, Piece, Role, Run};
use super::reach::Use;
use super::sign::{signed, stated};
use super::speech::capital;

const WIDE: usize = 7;

fn columns<'d>(first: &'d Node, all: &[&'d Node]) -> Vec<Use<'d>> {
    let differs = |name: &str| {
        let mut values = all.iter().map(|node| node.fact(name));
        let head = values.next().flatten();
        values.any(|value| value != head)
    };
    let short = |text: &str| !text.is_empty() && text.split_whitespace().count() < 3;
    let plain = |fact: &&Fact| match &fact.value {
        Value::Number(_) | Value::Record(_) => !fact.hidden,
        Value::Text(text) => !fact.hidden && short(text) && fact.name != "why",
        _ => false,
    };
    let facts = || first.facts.iter().filter(plain);
    let inputs = facts().filter(|fact| fact.input && differs(&fact.name));
    let inputs = inputs.filter(|fact| !matches!(fact.value, Value::Record(_)));
    let own = signed(first);
    let results = facts().filter(|fact| !fact.input && !HINTS.contains(&fact.name.as_str()));
    let results = results.filter(|fact| !own || stated(first, &fact.name).is_some());
    let spread = |fact: &'d Fact| {
        let place = Place { node: first, fact };
        let fields: Vec<Option<String>> = match &fact.value {
            Value::Record(fields) => {
                let held = fields.iter().filter(|(_, value)| value.number().is_some());
                held.map(|(name, _)| Some(name.clone())).collect()
            }
            _ => vec![None],
        };
        fields.into_iter().map(move |field| Use { place, field })
    };
    let inputs = inputs.take(WIDE / 2).flat_map(spread);
    inputs.chain(results.flat_map(spread)).take(WIDE).collect()
}

fn held<'d>(node: &'d Node, key: &str) -> Option<&'d Value> {
    let mut names = key.split('.');
    let first = node.fact(names.next()?)?;
    names.try_fold(first, |value, name| value.field(name))
}

impl<'d> Chapter<'_, '_, '_, 'd> {
    pub(super) fn alone(&mut self, title: String, kid: &'d Node, model: &'d Node) {
        let speech = self.book.page.speech;
        let rows = columns(kid, &[kid, model]).into_iter().map(|one| {
            let sign = self.sign(&one);
            self.told.insert(one.key());
            let shown = one
                .value()
                .map_or_else(String::new, |value| speech.shown(value));
            (sign, self.label(&one), shown)
        });
        let rows = rows.collect();
        let by = Run::text(speech.home(&kid.name));
        self.book.add(Piece::Choice(Choice { title, by, rows }));
    }

    pub(super) fn compare(&mut self, title: String, nodes: &[&'d Node], model: Option<&'d Node>) {
        let Some(first) = nodes.first().copied() else {
            return;
        };
        let page = self.book.page;
        let speech = page.speech;
        let all: Vec<&Node> = nodes.iter().copied().chain(model).collect();
        let columns = columns(first, &all);
        let mut heads = self.book.heads(&["Case"]);
        for one in &columns {
            let sign = self.sign(one);
            let label = capital(&self.label(one));
            heads.push(vec![Run::Text(format!("{label} ")), Run::Math(sign)]);
        }
        let rows = nodes.iter().map(|node| {
            let mut row = vec![Run::text(capital(&speech.home(&node.name)))];
            row.extend(columns.iter().map(|one| {
                let value = held(node, &one.key().1);
                Run::text(value.map_or_else(String::new, |value| speech.shown(value)))
            }));
            let failed = page
                .rows
                .iter()
                .any(|row| row.under(&node.path) && !row.check.pass);
            if failed && let Some(cell) = row.first_mut() {
                *cell = vec![Run::Alarm(speech.home(&node.name))];
            }
            row
        });
        let rows: Vec<Vec<Cell>> = rows.collect();
        let mut wide = vec![2];
        wide.extend(columns.iter().map(|_| 1));
        self.book.table((Role::Plain, title), (&wide, heads), rows);
    }
}
