use arc_design::{Design, Node, Value, bundled_parsed};
use arc_syntax::{ExprKind, Member, Source, expression};

use super::book::Book;
use super::graph::{Graph, Place};
use super::judge::{Row, Sides, rows};
use super::piece::{Role, Run};
use super::rule::Way;
use super::speech::{Speech, capital};
use super::sum::sum;

struct Eased<'d> {
    place: Place<'d>,
    usual: Value,
    reached: String,
    share: f64,
    holds: bool,
}

fn number(value: &Value) -> Option<f64> {
    value.number().map(|number| number.base)
}

fn placed<'d>(graph: &Graph<'d>, node: &'d Node, text: &str) -> Option<Place<'d>> {
    let source = Source::new("", text);
    let ExprKind::Path(path) = expression(&source).0?.kind else {
        return None;
    };
    let (place, used) = graph.find(node, &path)?;
    (used == path.names.len()).then_some(place)
}

fn usual(graph: &Graph<'_>, place: Place<'_>) -> Option<Value> {
    let Place { node, fact } = place;
    if !fact.input || fact.file.starts_with("std/") {
        return None;
    }
    let made = node.facts.iter().find(|fact| !fact.input)?;
    let parsed = bundled_parsed(&made.file)?;
    let part = parsed
        .file
        .parts
        .iter()
        .find(|part| part.name.text == node.of)?;
    let Some(Member::In(input)) = part.member(&fact.name) else {
        return None;
    };
    let node = graph.node(&node.path)?;
    sum(graph, node, input.value.as_ref()?)
}

fn eased<'d>(graph: &Graph<'d>, sides: &Sides<'d>) -> Option<Eased<'d>> {
    let place = placed(graph, sides.node, &sides.right)?;
    let taken = number(&place.fact.value)?;
    let usual = usual(graph, place)?;
    let wanted = number(&usual).filter(|wanted| *wanted != 0.0)?;
    let easier = match sides.way {
        Way::AtLeast | Way::Above => taken < wanted,
        Way::AtMost | Way::Below => taken > wanted,
    };
    let source = Source::new("", sides.left.as_str());
    let reached = number(&sum(graph, sides.node, &expression(&source).0?)?)?;
    easier.then(|| Eased {
        place,
        usual,
        reached: sides.value.clone(),
        share: reached / wanted,
        holds: sides.way.holds(reached, wanted),
    })
}

fn found<'d>(graph: &Graph<'d>, rows: &[Row<'d>]) -> Vec<Eased<'d>> {
    let mut out: Vec<Eased<'d>> = Vec::new();
    for one in rows
        .iter()
        .filter_map(|row| eased(graph, row.sides.as_ref()?))
    {
        if !out
            .iter()
            .any(|known| known.place.spot() == one.place.spot())
        {
            out.push(one);
        }
    }
    out
}

impl Eased<'_> {
    fn price(&self, speech: Speech) -> String {
        let share = format!("{:.0}", self.share * 100.0);
        let text = if self.holds {
            "holds too: {} % of the usual value"
        } else {
            "fails: {} % of the usual value"
        };
        speech.fill(text, &[&share])
    }

    fn cells(&self, speech: Speech) -> [String; 6] {
        let Place { node, fact } = self.place;
        let reason = fact.origin.as_ref().map(|origin| origin.reason.as_str());
        [
            capital(&speech.label(node, &fact.name, &fact.value)),
            speech.shown(&self.usual),
            speech.shown(&fact.value),
            self.reached.clone(),
            self.price(speech),
            speech.say(reason.unwrap_or("no reason is given")),
        ]
    }
}

pub(super) fn table(book: &mut Book<'_, '_>) {
    let page = book.page;
    let found = found(page.graph, page.rows);
    if found.is_empty() {
        return;
    }
    let rows = found
        .iter()
        .map(|one| one.cells(page.speech).map(Run::text).to_vec());
    let rows = rows.collect();
    let title = book.say("Requirements made easier by a decision");
    let heads = [
        "Requirement",
        "Usual",
        "Taken",
        "Reached",
        "Against the usual value",
        "Because",
    ];
    let heads = book.heads(&heads);
    book.table((Role::Summary, title), (&[3, 2, 2, 2, 3, 4], heads), rows);
}

#[must_use]
pub fn easier(design: &Design) -> Vec<String> {
    let graph = Graph::new(design);
    let speech = Speech { foreign: false };
    let rows = rows(design, &graph, speech);
    let told = found(&graph, &rows).into_iter().map(|one| {
        let [_, usual, taken, reached, price, _] =
            one.cells(speech).map(|cell| cell.replace('\u{a0}', " "));
        let (path, name) = one.place.spot();
        format!("{path}.{name} {taken} for the usual {usual}; reached {reached}, which {price}")
    });
    told.collect()
}

#[cfg(test)]
#[path = "eased.test.rs"]
mod tests;
