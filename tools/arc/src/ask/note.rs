use std::collections::{BTreeMap, HashMap, HashSet};

use arc_design::{Check, Design, Node, Value};
use arc_solid::{Body, Leaf, Pose};
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::body::askew::askew;
use crate::body::rim::edges;

const NEAR: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Note {
    pub file: String,
    pub line: usize,
    pub at: String,
    pub message: String,
    pub fix: &'static str,
}

impl Note {
    pub(crate) fn show(&self, out: &mut String) {
        out.line(format_args!(
            "note: {}:{} {}: {}",
            self.file, self.line, self.at, self.message
        ));
        out.line(format_args!("    {}", self.fix));
    }
}

pub(crate) fn base_path(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

pub(crate) fn node_map(root: &Node) -> BTreeMap<&str, &Node> {
    root.walk().map(|node| (node.path.as_str(), node)).collect()
}

pub(crate) fn placed(design: &Design, at: &str, message: String, fix: &'static str) -> Note {
    note(design, base_path(at), message, fix)
}

pub(crate) fn note(design: &Design, at: &str, message: String, fix: &'static str) -> Note {
    let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
    Note {
        file: file.to_owned(),
        line,
        at: at.to_owned(),
        message,
        fix,
    }
}

fn part(leaves: Vec<Leaf>) -> Body {
    Body {
        path: String::new(),
        leaves,
    }
}

fn through(node: &Node, pose: &Pose, reach: &Pose, bodies: &[Body]) -> bool {
    let from = pose.apply(reach.at);
    let way = -pose.turn(reach.x);
    bodies.iter().any(|body| {
        let own = |leaf: &&Leaf| leaf.path == node.path;
        let held = body.leaves.iter().any(|leaf| own(&leaf) && !leaf.cut);
        if !held {
            return false;
        }
        let (mover, host): (Vec<Leaf>, Vec<Leaf>) =
            body.leaves.iter().cloned().partition(|leaf| own(&leaf));
        let deep = part(mover)
            .spans(from, way)
            .iter()
            .fold(0.0_f64, |deep, (_, b)| deep.max(*b));
        part(host)
            .spans(from, way)
            .iter()
            .find(|(_, b)| *b > NEAR)
            .is_some_and(|(a, b)| *a < NEAR && deep > b - NEAR)
    })
}

fn stands(design: &Design, node: &Node, pose: &Pose, bodies: &[Body], out: &mut Vec<Note>) {
    for child in &node.nodes {
        let reach = child.sunk.filter(|_| child.solid && !child.cut);
        for inner in &child.poses {
            let pose = pose.then(inner);
            let known = out.iter().any(|note| note.at == child.path);
            if let Some(reach) = reach
                && !known
                && through(child, &pose, &reach, bodies)
            {
                let host = child.host.as_deref().unwrap_or("its host");
                out.push(note(
                    design,
                    &child.path,
                    format!("`in` sinks this right through {host} and out at the far side"),
                    "`on` in place of `in` stands it outside the face",
                ));
            }
            stands(design, child, &pose, bodies, out);
        }
    }
}

fn site_of<'a>(design: &'a Design, node: &'a Node) -> Option<(&'a str, usize)> {
    if let Some(cad) = node.facts.iter().find(|fact| fact.name == "cad") {
        return Some((cad.file.as_str(), cad.line));
    }
    design.line(&node.path)
}

fn hushed(design: &Design, out: &mut Vec<Note>) {
    let own = |node: &&Node| {
        node.hint("cad", "dims").and_then(Value::flag) == Some(false)
            && site_of(design, node).is_some_and(|(file, _)| !file.starts_with("std/"))
    };
    let silent: Vec<&Node> = design.root.walk().filter(own).collect();
    let Some(first) = silent.first() else {
        return;
    };
    let (file, line) = site_of(design, first).unwrap_or((design.file.as_str(), 1));
    let names: Vec<String> = silent.iter().map(|one| format!("`{}`", one.name)).collect();
    out.push(Note {
        file: file.to_owned(),
        line,
        at: first.path.clone(),
        message: format!(
            "dims = false suppresses all drawing dimensions ({})",
            names.join(", ")
        ),
        fix: "remove it or use dims = [{ hide = \"across\" }] to declutter",
    });
}

fn names(test: &str) -> impl Iterator<Item = &str> {
    let words = test.split(|one: char| !(one.is_alphanumeric() || one == '_' || one == '.'));
    words.filter(|word| !word.is_empty())
}

fn push_ancestors<'a>(path: &'a str, out: &mut Vec<&'a str>) {
    out.clear();
    for (idx, byte) in path.bytes().enumerate() {
        if (byte == b'.' || byte == b'#')
            && let Some(prefix) = path.get(..idx)
        {
            out.push(prefix);
        }
    }
    out.push(path);
}

struct StdIndex<'a> {
    checks: Vec<(&'a str, &'a str)>,
    postings: HashMap<(&'a str, &'a str), Vec<usize>>,
    scores: Vec<usize>,
    touched: Vec<usize>,
    home_buf: String,
}

impl<'a> StdIndex<'a> {
    fn build(design: &'a Design, node_of: &HashMap<&'a str, &'a str>) -> Self {
        let root = &design.root;
        let mut checks = Vec::new();
        let mut postings: HashMap<(&'a str, &'a str), Vec<usize>> = HashMap::new();
        let mut seen_tok: HashSet<&'a str> = HashSet::new();
        let mut ancestors: Vec<&'a str> = Vec::with_capacity(8);

        for check in &design.checks {
            if !check.file.starts_with("std/") {
                continue;
            }
            let Some(said) = check.say.as_deref() else {
                continue;
            };
            let kind = node_of.get(check.path.as_str()).copied().unwrap_or("");
            if arc_dossier::unsaid(root, kind, said) {
                continue;
            }
            let s_idx = checks.len();
            checks.push((check.path.as_str(), said));

            seen_tok.clear();
            for tok in names(&check.test) {
                seen_tok.insert(tok);
            }
            push_ancestors(&check.path, &mut ancestors);
            for &prefix in &ancestors {
                for &tok in &seen_tok {
                    postings.entry((prefix, tok)).or_default().push(s_idx);
                }
            }
        }

        let count = checks.len();
        Self {
            checks,
            postings,
            scores: vec![0; count],
            touched: Vec::new(),
            home_buf: String::with_capacity(128),
        }
    }

    fn best_match(&mut self, check: &Check) -> Option<(&'a str, &'a str)> {
        self.touched.clear();
        for word in names(&check.test) {
            let Some((head, rest)) = word.split_once('.') else {
                continue;
            };
            let field = rest.rsplit('.').next().unwrap_or(rest);
            self.home_buf.clear();
            self.home_buf.push_str(&check.path);
            self.home_buf.push('.');
            self.home_buf.push_str(head);
            if let Some(list) = self.postings.get(&(self.home_buf.as_str(), field)) {
                for &s_idx in list {
                    if let Some(slot) = self.scores.get_mut(s_idx) {
                        if *slot == 0 {
                            self.touched.push(s_idx);
                        }
                        *slot += 1;
                    }
                }
            }
        }
        let mut best: Option<(usize, usize)> = None;
        for &s_idx in &self.touched {
            if let Some(slot) = self.scores.get_mut(s_idx) {
                let score = *slot;
                *slot = 0;
                let better = match best {
                    None => score > 0,
                    Some((prev_idx, prev_score)) => {
                        score > prev_score || (score == prev_score && s_idx < prev_idx)
                    }
                };
                if better {
                    best = Some((s_idx, score));
                }
            }
        }
        best.and_then(|(s_idx, _)| self.checks.get(s_idx).copied())
    }
}

pub(crate) fn is_i18n(note: &Note) -> bool {
    arc_syntax::classify_note(&note.message) == "W0101"
}

fn is_snake_label(text: &str) -> bool {
    !text.is_empty()
        && !text.contains(char::is_whitespace)
        && text.contains('_')
        && !text.starts_with('_')
        && !text.ends_with('_')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn skip_unsaid(check: &Check, say: &str) -> bool {
    is_snake_label(say) || check.label.as_deref() == Some(say)
}

fn unsaid(design: &Design, out: &mut Vec<Note>) {
    let root = &design.root;
    let mut node_of: Option<HashMap<&str, &str>> = None;
    let mut std_index: Option<StdIndex<'_>> = None;

    for check in &design.checks {
        if check.file.starts_with("std/") {
            continue;
        }
        let Some(say) = check.say.as_deref() else {
            continue;
        };
        if skip_unsaid(check, say) {
            continue;
        }
        let map = node_of.get_or_insert_with(|| {
            root.walk()
                .map(|n| (n.path.as_str(), n.of.as_str()))
                .collect()
        });
        let kind = map.get(check.path.as_str()).copied().unwrap_or("");
        if !arc_dossier::unsaid(root, kind, say) {
            continue;
        }
        let index = std_index.get_or_insert_with(|| StdIndex::build(design, map));
        let told = index.best_match(check);
        let pointer = told.map_or_else(String::new, |(path, said)| {
            format!("; `{path}` from std already checks this in its own words: \"{said}\"")
        });
        let message = format!(
            "the check message \"{say}\" has no wording in the sheet's language, so the report prints it as written{pointer}"
        );
        out.push(Note {
            file: check.file.clone(),
            line: check.line,
            at: check.path.clone(),
            message,
            fix: "write the message in the sheet's language, or leave the words to the std check that says it",
        });
    }
}

pub(crate) fn notes(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let mut out = Vec::new();
    unsaid(design, &mut out);
    hushed(design, &mut out);
    askew(design, bodies, &mut out);
    edges(design, bodies, &mut out);
    stands(design, &design.root, &Pose::default(), bodies, &mut out);
    for (path, basis) in &design.bases {
        let lone = design
            .line(path)
            .is_some_and(|(file, _)| !file.starts_with("std/"));
        if lone {
            out.push(note(
                design,
                path,
                basis.clone(),
                "`at` counts from there; name a shape inside it to count from that one",
            ));
        }
    }
    out
}
