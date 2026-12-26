use arc_design::{Node, Value};

use super::book::Book;
use super::head::Head;
use super::look::HINT;
use super::{Inputs, Open, built, chapter};

pub(super) fn topic(node: &Node) -> Option<&str> {
    node.hint(HINT, "chapter").and_then(Value::text)
}

fn rank(node: &Node) -> f64 {
    let rank = node.hint(HINT, "rank").and_then(Value::number);
    rank.map_or(0.0, |rank| rank.base)
}

pub(super) fn leads(node: &Node) -> bool {
    topic(node).is_some() && rank(node) < 0.0
}

pub(super) fn why(node: &Node) -> Option<&str> {
    node.hint(HINT, "why").and_then(Value::text)
}

fn texts<'n>(node: &'n Node, word: &str) -> Option<Vec<&'n str>> {
    let Some(Value::List(items)) = node.hint(HINT, word) else {
        return None;
    };
    Some(items.iter().filter_map(Value::text).collect())
}

pub(super) fn shows(node: &Node) -> Option<Vec<&str>> {
    texts(node, "shows")
}

fn gaps(node: &Node) -> Vec<&str> {
    texts(node, "gaps").unwrap_or_default()
}

pub(super) fn open(heads: &[Head<'_>]) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for node in heads.iter().map(|head| head.node) {
        let Some(name) = topic(node) else {
            continue;
        };
        for why in gaps(node) {
            if !out.iter().any(|one| one.why == why) {
                let last = out.iter().rposition(|one| one.name == name);
                let at = last.map_or(out.len(), |last| last + 1);
                out.insert(
                    at,
                    Open {
                        name: name.to_owned(),
                        why: why.to_owned(),
                    },
                );
            }
        }
    }
    out
}

struct Group<'h, 'd> {
    title: &'d str,
    rank: f64,
    heads: Vec<&'h Head<'d>>,
}

pub(super) fn chapters<'d>(
    book: &mut Book<'_, 'd>,
    heads: &[&Head<'d>],
    inputs: &Inputs<'_>,
) -> Vec<(String, String)> {
    let mut groups: Vec<Group<'_, 'd>> = Vec::new();
    let mut whole = Vec::new();
    for head in heads {
        let Some(title) = topic(head.node) else {
            whole.push(*head);
            continue;
        };
        match groups.iter_mut().find(|group| group.title == title) {
            Some(group) => group.heads.push(head),
            None => groups.push(Group {
                title,
                rank: rank(head.node),
                heads: vec![head],
            }),
        }
    }
    groups.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    if let Some(first) = groups.first_mut() {
        first.heads.extend(whole);
    }
    let mut loops = Vec::new();
    let mut placed: Vec<String> = Vec::new();
    for group in groups {
        let title = book.say(group.title);
        book.gather(&title);
        let mut nodes: Vec<&Node> = Vec::new();
        for head in &group.heads {
            loops.extend(chapter::chapter(
                book,
                head,
                inputs,
                chapter::Level::Section,
            ));
            nodes.extend(head.nodes());
        }
        let before = placed.len();
        built::sections(book, &nodes, &mut placed, inputs);
        if placed.len() > before {
            built::rest(book, &mut placed, inputs);
        }
    }
    let folded = std::mem::take(&mut book.folded);
    built::rest(book, &mut placed, inputs);
    book.folded = folded;
    loops
}
