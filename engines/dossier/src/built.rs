use arc_design::{HINTS, Node, Value};

use super::book::Book;
use super::figure;
use super::graph::shapeless;
use super::piece::{Role, Run};
use super::speech::capital;
use super::{Inputs, topic};

const QUIET: [&str; 7] = [
    "labels", "about", "name", "source", "signs", "notes", "code",
];
const FEW: usize = 4;
const SHORT: usize = 2;

fn home(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(home, _)| home)
}

fn held<'d>(book: &Book<'_, 'd>, paths: Vec<String>, at: &str) -> Vec<&'d Node> {
    let near = paths.iter().filter(|path| home(path) == at);
    near.filter_map(|path| book.page.graph.node(path)).collect()
}

fn homes(book: &Book<'_, '_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in figure::wants(book.page.design) {
        if !out.iter().any(|known| known == home(&path)) {
            out.push(home(&path).to_owned());
        }
    }
    out
}

fn parts(book: &mut Book<'_, '_>, node: &Node, at: &str, inputs: &Inputs<'_>) {
    let design = book.page.design;
    let cut = held(book, figure::wants(design), at);
    cuts(book, node, &cut, inputs);
    let common = held(book, figure::common(design), at);
    fitted(book, &common);
}

fn reads(node: &Node, book: &Book<'_, '_>, nodes: &[&Node]) -> bool {
    node.facts.iter().any(|fact| {
        let Value::Thing { path, .. } = &fact.value else {
            return false;
        };
        let found = book.page.graph.node(path);
        found.is_some_and(|found| nodes.iter().any(|one| one.path == found.path))
    })
}

pub(super) fn sections(
    book: &mut Book<'_, '_>,
    nodes: &[&Node],
    placed: &mut Vec<String>,
    inputs: &Inputs<'_>,
) {
    for at in homes(book) {
        let Some(node) = book.page.graph.node(&at).filter(|_| !placed.contains(&at)) else {
            continue;
        };
        if !reads(node, book, nodes) {
            continue;
        }
        parts(book, node, &at, inputs);
        placed.push(at);
    }
}

pub(super) fn rest(book: &mut Book<'_, '_>, placed: &mut Vec<String>, inputs: &Inputs<'_>) {
    for at in homes(book) {
        let Some(node) = book.page.graph.node(&at).filter(|_| !placed.contains(&at)) else {
            continue;
        };
        if !book.folded {
            let title = book.page.speech.title(node);
            book.open(&title);
        }
        parts(book, node, &at, inputs);
        placed.push(at);
    }
}

fn cuts(book: &mut Book<'_, '_>, node: &Node, cut: &[&Node], inputs: &Inputs<'_>) {
    if cut.is_empty() {
        return;
    }
    let speech = book.page.speech;
    let title = speech.fill("Sections of {}", &[&called(book, node)]);
    book.section(&capital(&title));
    for part in cut {
        let drawn = figure::handed(book.page.design, inputs.views, &part.path);
        for one in drawn {
            book.figure(one.title, one.drawing);
        }
    }
}

fn called(book: &Book<'_, '_>, node: &Node) -> String {
    let speech = book.page.speech;
    let name = speech
        .known(&node.of)
        .map_or_else(|| speech.title(node), str::to_owned);
    small(&name)
}

fn small(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    first.chain(letters).collect()
}

fn key_sizes(book: &Book<'_, '_>, node: &Node, out: &mut Vec<(String, String)>) {
    let speech = book.page.speech;
    for fact in &node.facts {
        let name = fact.name.as_str();
        if fact.hidden || QUIET.contains(&name) || HINTS.contains(&name) {
            continue;
        }
        let shown = match &fact.value {
            Value::Number(number) if number.base != 0.0 => speech.number(number),
            Value::Text(text) if !text.is_empty() => speech.name_or(text),
            _ => continue,
        };
        let label = speech.label(node, name, &fact.value);
        let label = if label.chars().count() > SHORT {
            capital(&label)
        } else {
            label
        };
        if !out.iter().any(|(known, _)| known == &label) {
            out.push((label, shown));
        }
    }
    if out.len() >= FEW {
        return;
    }
    for kid in node.nodes.iter().filter(|kid| shapeless(kid)) {
        key_sizes(book, kid, out);
    }
}

fn fitted(book: &mut Book<'_, '_>, common: &[&Node]) {
    if common.is_empty() {
        return;
    }
    let speech = book.page.speech;
    let mut common = common.to_vec();
    common.sort_by_key(|node| topic::why(node).is_none());
    let rows = common.into_iter().map(|node| {
        let name = node.fact("name").and_then(Value::text);
        let name = capital(&speech.part(name.unwrap_or(&node.name)));
        let mut sizes = Vec::new();
        key_sizes(book, node, &mut sizes);
        let sizes = sizes
            .iter()
            .map(|(label, value)| format!("{label} {value}"));
        let sizes = sizes.collect::<Vec<_>>().join("; ");
        let why = topic::why(node).map_or_else(String::new, |why| capital(&speech.say(why)));
        vec![Run::text(name), Run::text(sizes), Run::text(why)]
    });
    let rows = rows.collect();
    let title = book.say("Common parts");
    book.section(&title);
    let heads = book.heads(&["Part", "Sizes", "Purpose"]);
    book.table((Role::Plain, title), (&[2, 4, 3], heads), rows);
}
