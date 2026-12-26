use arc_design::{HINTS, Node, Value};

use super::book::Book;
use super::figure::{self, Want};
use super::graph::shapeless;
use super::piece::{Role, Run};
use super::speech::{capital, plain};
use super::{Inputs, topic};

const QUIET: [&str; 6] = ["about", "name", "source", "signs", "notes", "code"];
const FEW: usize = 4;
const SHORT: usize = 2;

fn home(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(home, _)| home)
}

struct Wanted<'d> {
    cut: Vec<&'d Node>,
    whole: Vec<&'d Node>,
}

fn wanted<'d>(book: &Book<'_, 'd>, at: &str) -> Wanted<'d> {
    let design = book.page.design;
    let mut out = Wanted {
        cut: Vec::new(),
        whole: Vec::new(),
    };
    for want in figure::wants(design) {
        let (path, cut) = match &want {
            Want::Cut(path) => (path, true),
            Want::Whole(path) => (path, false),
        };
        let Some(node) = book.page.graph.node(path).filter(|_| home(path) == at) else {
            continue;
        };
        if cut {
            out.cut.push(node);
        } else {
            out.whole.push(node);
        }
    }
    out
}

fn homes(book: &Book<'_, '_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for want in figure::wants(book.page.design) {
        if let Want::Cut(path) = want
            && !out.iter().any(|known| known == home(&path))
        {
            out.push(home(&path).to_owned());
        }
    }
    out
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
        let wanted = wanted(book, &at);
        cuts(book, node, &wanted.cut, inputs);
        if !wanted.whole.is_empty() {
            fitted(book, &wanted.whole, inputs);
        }
        placed.push(at);
    }
}

pub(super) fn rest(book: &mut Book<'_, '_>, placed: &mut Vec<String>, inputs: &Inputs<'_>) {
    for at in homes(book) {
        let Some(node) = book.page.graph.node(&at).filter(|_| !placed.contains(&at)) else {
            continue;
        };
        let wanted = wanted(book, &at);
        if !book.folded {
            let title = book.page.speech.title(node);
            book.open(&title);
        }
        cuts(book, node, &wanted.cut, inputs);
        fitted(book, &wanted.whole, inputs);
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

type Group<'d> = ((&'d str, Option<&'d str>), Vec<&'d Node>);

fn fitted(book: &mut Book<'_, '_>, whole: &[&Node], inputs: &Inputs<'_>) {
    let speech = book.page.speech;
    let mut whole = whole.to_vec();
    whole.sort_by_key(|node| topic::why(node).is_none());
    let mut groups: Vec<Group<'_>> = Vec::new();
    for node in whole {
        let key = (node.of.as_str(), topic::why(node));
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, nodes)) => nodes.push(node),
            None => groups.push((key, vec![node])),
        }
    }
    for ((of, why), nodes) in groups {
        match nodes.as_slice() {
            [node] => single_fitted(book, node, why, inputs),
            [first, ..] => {
                let plain_of = plain(of);
                let title = speech
                    .known(of)
                    .or_else(|| speech.known(&plain_of))
                    .map(capital)
                    .unwrap_or_else(|| speech.title(first));
                book.section(&title);
                if let Some(why) = why {
                    book.text(&capital(&speech.say(why)));
                }
                let table_rows = nodes
                    .iter()
                    .map(|node| {
                        let part = match node.fact("name").and_then(Value::text) {
                            Some(name) => speech.part(name),
                            None => speech.home(&node.name),
                        };
                        let mut sizes = Vec::new();
                        key_sizes(book, node, &mut sizes);
                        let summary = sizes
                            .into_iter()
                            .map(|(label, value)| format!("{label} {value}"))
                            .collect::<Vec<_>>()
                            .join("; ");
                        vec![Run::text(part), Run::text(summary)]
                    })
                    .collect();
                let title = speech.fill("Sizes of {}", &[&small(&title)]);
                let heads = book.heads(&["Part", "Sizes"]);
                book.table((Role::Plain, title), (&[2, 3], heads), table_rows);
                for node in nodes {
                    for one in figure::handed(book.page.design, inputs.views, &node.path) {
                        book.figure(one.title, one.drawing);
                    }
                }
            }
            [] => {}
        }
    }
}

fn single_fitted(book: &mut Book<'_, '_>, node: &Node, why: Option<&str>, inputs: &Inputs<'_>) {
    let speech = book.page.speech;
    let name = node.fact("name").and_then(Value::text);
    let name = speech.part(name.unwrap_or(&node.name));
    book.section(&capital(&name));
    if let Some(why) = why {
        book.text(&capital(&speech.say(why)));
    }
    let mut sizes = Vec::new();
    key_sizes(book, node, &mut sizes);
    let found = sizes
        .into_iter()
        .map(|(label, shown)| vec![Run::text(label), Run::text(shown)])
        .collect();
    let title = speech.fill("Sizes of {}", &[&small(&name)]);
    let heads = book.heads(&["Value", "Is"]);
    book.table((Role::Plain, title), (&[3, 2], heads), found);
    for one in figure::handed(book.page.design, inputs.views, &node.path) {
        book.figure(one.title, one.drawing);
    }
}
