use std::collections::HashSet;

use arc_design::{Node, Value};
use arc_syntax::{Expr, ExprKind};

use super::book::Book;
use super::graph::{Place, inside};
use super::head::Head;
use super::judge::Row;
use super::math::{Words, Writer, amount};
use super::page::Page;
use super::piece::{Choice, Math, Piece, Run, Step};
use super::proof::shown;
use super::reach::{Item, Reach, Use, picked};
use super::sign::{Key, Signs, stated};
use super::speech::capital;
use super::trim::{live, nil, parsed, trimmed};
use super::{Inputs, figure};

const LONG: usize = 260;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Chapter,
    Section,
}

pub(super) struct Chapter<'b, 'g, 'p, 'd> {
    pub(super) book: &'b mut Book<'p, 'd>,
    pub(super) reach: &'g Reach<'g, 'd>,
    signs: Signs<'d>,
    pub(super) told: HashSet<Key>,
    like: Vec<(&'d Node, &'d Node)>,
    taken: Vec<Place<'d>>,
}

fn covers(prev: &Choice, next: &Choice) -> bool {
    prev.title == next.title
        && prev.by == next.by
        && next
            .rows
            .iter()
            .all(|(_, label, value)| prev.rows.iter().any(|(_, l, v)| l == label && v == value))
}

fn tautology(sign: &Math, label: &str) -> bool {
    let clean = |text: &str| {
        text.trim()
            .trim_end_matches('.')
            .chars()
            .filter(|one| one.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let word = clean(label);
    if word.is_empty() {
        return true;
    }
    match sign {
        Math::Sign(base, subs) => {
            let base = clean(base);
            let full = subs.iter().fold(base.clone(), |mut acc, sub| {
                acc.push_str(&clean(sub));
                acc
            });
            word == base || word == full
        }
        Math::Text(text) => word == clean(text),
        Math::Wrap(_, inner, _) => tautology(inner, label),
        _ => false,
    }
}

fn texts(formula: &str, out: &mut Vec<String>) {
    let mut next = parsed(formula).into_iter().collect::<Vec<_>>();
    while let Some(expr) = next.pop() {
        match expr.kind {
            ExprKind::Text(text) => out.push(text),
            ExprKind::Call { args, .. } => next.extend(args),
            ExprKind::Binary(_, a, b) => next.extend([*a, *b]),
            _ => {}
        }
    }
}

impl<'d> Chapter<'_, '_, '_, 'd> {
    pub(super) fn label(&self, one: &Use<'d>) -> String {
        let name = one.key().1;
        let nothing = Value::Text(String::new());
        let value = one.value().unwrap_or(&nothing);
        self.book.page.speech.label(one.place.node, &name, value)
    }

    pub(super) fn sign(&mut self, one: &Use<'d>) -> Math {
        let key = one.key();
        let last = key.1.rsplit('.').next().unwrap_or_default().to_owned();
        let value = one.value().unwrap_or(&one.place.fact.value);
        self.signs.add(
            key.clone(),
            one.place.node,
            (&last, value),
            &mut self.book.signs,
        );
        let found = self.signs.get(&key).cloned();
        found.unwrap_or(Math::Text(last))
    }

    pub(super) const fn whole(place: Place<'d>) -> Use<'d> {
        Use { place, field: None }
    }

    fn explained(&mut self, expr: &Expr, scope: &'d Node) -> Vec<(Math, String)> {
        let found = self.unexplained(expr, scope);
        self.told
            .extend(found.iter().map(|(_, _, key)| key.clone()));
        found
            .into_iter()
            .filter(|(sign, label, _)| !tautology(sign, label))
            .map(|(sign, label, _)| (sign, label))
            .collect()
    }

    fn unexplained(&mut self, expr: &Expr, scope: &'d Node) -> Vec<(Math, String, Key)> {
        let mut out: Vec<(Math, String, Key)> = Vec::new();
        for one in self.reach.read(expr, scope) {
            if !matches!(one.value(), Some(Value::Number(_))) {
                continue;
            }
            let sign = self.sign(&one);
            let key = one.key();
            if !self.told.contains(&key) && !out.iter().any(|(_, _, seen)| *seen == key) {
                out.push((sign, self.label(&one), key));
            }
        }
        out
    }

    fn reserve(&mut self) {
        let mut seen = HashSet::new();
        for item in &self.reach.items {
            let node = match item {
                Item::Head(node) => *node,
                Item::Step(place)
                | Item::Look(place)
                | Item::Take(place)
                | Item::Say(place)
                | Item::Fields(place) => place.node,
                _ => continue,
            };
            if !seen.insert(node.path.as_str()) {
                continue;
            }
            let stated = node
                .facts
                .iter()
                .filter(|fact| stated(node, &fact.name).is_some());
            for fact in stated {
                let key = (node.path.clone(), fact.name.clone());
                self.signs
                    .add(key, node, (&fact.name, &fact.value), &mut self.book.signs);
            }
        }
    }

    fn legend(&mut self, found: Vec<(Math, String, Key)>, lines: &[Math]) -> Vec<(Math, String)> {
        let mut shown: Vec<(usize, Math, String)> = Vec::new();
        for (sign, label, key) in found {
            let first = lines.iter().find_map(|line| line.spot(&sign));
            if let Some(at) = first {
                self.told.insert(key);
                if !tautology(&sign, &label) {
                    shown.push((at, sign, label));
                }
            }
        }
        shown.sort_by_key(|(at, ..)| *at);
        shown
            .into_iter()
            .map(|(_, sign, label)| (sign, label))
            .collect()
    }

    fn writer(&self, scope: &'d Node, words: Words) -> Writer<'_, '_, 'd> {
        Writer {
            reach: self.reach,
            signs: &self.signs,
            speech: self.book.page.speech,
            scope,
            words,
        }
    }

    fn step(&mut self, place: Place<'d>) {
        let scope = self.reach.graph.scope(place);
        if let Some(expr) = live(self.reach.graph, scope, &place.fact.formula) {
            self.stepped(&Self::whole(place), &expr, scope);
        }
    }

    fn spread(&mut self, place: Place<'d>) {
        let scope = self.reach.graph.scope(place);
        let Some(ExprKind::Record { fields, .. }) =
            parsed(&place.fact.formula).map(|expr| expr.kind)
        else {
            return;
        };
        for field in fields {
            let expr = trimmed(self.reach.graph, scope, &field.value);
            let one = Use {
                place,
                field: Some(field.name.text),
            };
            let plain = matches!(expr.kind, ExprKind::Path(_) | ExprKind::Number { .. });
            let held = one.value().and_then(Value::number);
            if !plain && held.is_some() && !nil(self.reach.graph, scope, &expr) {
                self.stepped(&one, &expr, scope);
            }
        }
    }

    fn stepped(&mut self, one: &Use<'d>, expr: &Expr, scope: &'d Node) {
        let found = self.unexplained(expr, scope);
        let sign = self.sign(one);
        self.told.insert(one.key());
        let names = self.writer(scope, Words::Names).expr(expr);
        let values = self.writer(scope, Words::Values).expr(expr);
        let speech = self.book.page.speech;
        let result = one.value().and_then(Value::number);
        let result = result.map(|number| amount(speech, number));
        let lines = [names, values].into_iter();
        let lines = lines.filter(|line| line.size() < LONG).chain(result);
        let mut lines: Vec<Math> = lines.collect();
        lines.dedup();
        let mut known = self.legend(found, &lines);
        known.retain(|(other, _)| *other != sign);
        let name = self.label(one);
        let helper = name.chars().count() < 4 && name.is_ascii();
        let title = if helper {
            String::new()
        } else {
            capital(&name)
        };
        self.book.add(Piece::Step(Step {
            title,
            sign: Some(sign),
            why: speech.note(one.place.node, &one.key().1),
            lines,
            known,
        }));
    }

    fn look(&mut self, place: Place<'d>) {
        let fields = self.reach.fields(place);
        let scope = self.reach.graph.scope(place);
        let mut rows = Vec::new();
        for field in fields {
            let one = Use {
                place,
                field: Some(field),
            };
            let Some(Value::Number(number)) = one.value() else {
                continue;
            };
            let sign = self.sign(&one);
            self.told.insert(one.key());
            let value = self.book.page.speech.number(number);
            rows.push((sign, self.label(&one), value));
        }
        if rows.is_empty() {
            return;
        }
        let mut by = Vec::new();
        if let Some((_, value)) = picked(&place.fact.formula) {
            for (sign, label) in self.by(&value, scope) {
                let text = self.book.page.speech.fill("for {}", &[&label]);
                by.push(Run::Text(format!("{text} ")));
                by.push(Run::Math(sign));
            }
        }
        let title = capital(&self.book.say("Read from the table"));
        let choice = Choice { title, by, rows };
        if let Some(Piece::Choice(prev)) = self.book.pieces.last_mut() {
            if covers(prev, &choice) {
                return;
            }
            if covers(&choice, prev) {
                *prev = choice;
                return;
            }
        }
        self.book.add(Piece::Choice(choice));
    }

    fn by(&mut self, value: &Expr, scope: &'d Node) -> Vec<(Math, String)> {
        let ExprKind::Path(path) = &value.kind else {
            return Vec::new();
        };
        let Some(one) = self.reach.point(scope, path) else {
            return Vec::new();
        };
        let sign = self.sign(&one);
        let label = self.label(&one);
        if let Some(Value::Text(text)) = one.value() {
            let text = self.book.page.speech.name_or(text);
            return vec![(Math::Text(text), label)];
        }
        let shown = one.value().and_then(Value::number);
        let shown = shown.map(|number| amount(self.book.page.speech, number));
        let sign = Math::equal(std::iter::once(sign).chain(shown).collect());
        vec![(sign, label)]
    }

    fn say(&mut self, place: Place<'d>) {
        let Value::Text(text) = &place.fact.value else {
            return;
        };
        let speech = self.book.page.speech;
        let mut all = Vec::new();
        let mut next = vec![place];
        while let Some(at) = next.pop() {
            texts(&at.fact.formula, &mut all);
            let uses = self
                .reach
                .uses(&at.fact.formula, self.reach.graph.scope(at));
            let words = uses.into_iter().map(|one| one.place);
            next.extend(words.filter(|one| matches!(one.fact.value, Value::Text(_))));
        }
        all.sort_by_key(|text| std::cmp::Reverse(text.len()));
        let told = speech.retold(text, &all);
        let title = capital(&self.book.say("Decision"));
        self.book.add(Piece::Choice(Choice {
            title,
            by: Run::text(capital(&told)),
            rows: Vec::new(),
        }));
    }

    fn settle(&mut self) {
        let taken = std::mem::take(&mut self.taken);
        let mut rows = Vec::new();
        for place in taken {
            let one = Self::whole(place);
            let shown = self.book.page.speech.shown(&place.fact.value);
            let sign = match place.fact.value {
                Value::Number(_) => self.sign(&one),
                _ => Math::Row(Vec::new()),
            };
            self.told.insert(one.key());
            rows.push((sign, self.label(&one), shown));
        }
        if !rows.is_empty() {
            let title = self.book.say("Taken over");
            self.book.add(Piece::Choice(Choice {
                title,
                by: Vec::new(),
                rows,
            }));
        }
        let like = std::mem::take(&mut self.like);
        let mut first: Vec<&'d Node> = Vec::new();
        for (_, one) in &like {
            if !first.iter().any(|known| known.path == one.path) {
                first.push(one);
            }
        }
        for one in first {
            let kids = like.iter().filter(|(_, known)| known.path == one.path);
            let nodes: Vec<&Node> = kids.map(|(kid, _)| *kid).collect();
            let name = self.book.page.speech.title(one);
            let speech = self.book.page.speech;
            let title = speech.fill("Worked the same way: {}", &[&name]);
            match nodes.as_slice() {
                [kid] => self.alone(title, kid, one),
                nodes => self.compare(title, nodes, Some(one)),
            }
        }
    }

    fn tested(&mut self, index: usize, seen: &mut Vec<(String, String)>) {
        let page = self.book.page;
        let Some(row) = page.rows.get(index) else {
            return;
        };
        if row.identity() {
            return;
        }
        let key = (row.check.test.clone(), format!("{:?}", row.check.say));
        if row.check.pass && seen.contains(&key) {
            return;
        }
        seen.push(key);
        let same = page.rows.iter().filter(|other| {
            other.main()
                && self.reach.holds(&other.node.path)
                && (&other.check.test, &other.check.say) == (&row.check.test, &row.check.say)
        });
        let same: Vec<&Row<'d>> = same.collect();
        let kept = Page::kept(&same);
        let one = kept.iter().find(|one| one.0.check.pass == row.check.pass);
        let one = one.map_or((row, 1), |one| *one);
        let mut known = Vec::new();
        if let Some(sides) = one.0.sides.as_ref() {
            for text in [&sides.left, &sides.right] {
                if let Some(expr) = live(self.reach.graph, sides.node, text) {
                    known.extend(self.explained(&expr, sides.node));
                }
            }
            if let Some(line) = self.worked((&sides.left, &sides.value), sides.node) {
                let title = capital(&self.book.say("Value to check"));
                self.book.add(Piece::Step(Step {
                    title,
                    lines: line,
                    known: std::mem::take(&mut known),
                    ..Step::default()
                }));
            }
        }
        if !known.is_empty() {
            let known = std::mem::take(&mut known);
            self.book.add(Piece::Step(Step {
                known,
                ..Step::default()
            }));
        }
        let check = page.signed(self.reach, &self.signs, one);
        self.book.add(Piece::Check(check));
    }

    fn worked(&self, (text, result): (&str, &str), scope: &'d Node) -> Option<Vec<Math>> {
        let expr = live(self.reach.graph, scope, text)?;
        if matches!(expr.kind, ExprKind::Path(_) | ExprKind::Number { .. }) {
            return None;
        }
        let names = self.writer(scope, Words::Names).expr(&expr);
        let values = self.writer(scope, Words::Values).expr(&expr);
        Some(vec![names, values, shown(result)])
    }

    fn cited(&mut self, node: &'d Node) {
        if let Some(text) = node.fact("source").and_then(Value::text) {
            let told = self.book.source(text);
            if !told.is_empty() {
                let title = self.book.say("Method and source");
                self.book.add(Piece::Choice(Choice {
                    title,
                    by: Run::text(told),
                    rows: Vec::new(),
                }));
            }
        }
    }

    fn run(&mut self) {
        let mut checks = Vec::new();
        for item in &self.reach.items {
            if !matches!(item, Item::Take(_)) && !self.taken.is_empty()
                || !matches!(item, Item::Like(..)) && !self.like.is_empty()
            {
                self.settle();
            }
            match item {
                Item::Head(node) => {
                    let title = self.book.page.speech.title(node);
                    self.book.section(&title);
                    self.cited(node);
                }
                Item::Step(place) => self.step(*place),
                Item::Look(place) => self.look(*place),
                Item::Take(place) => self.taken.push(*place),
                Item::Say(place) => self.say(*place),
                Item::Fields(place) => self.spread(*place),
                Item::Tried(nodes) => {
                    let title = self.book.say("Candidates tried");
                    self.compare(title, nodes, None);
                }
                Item::Like(kid, first) => self.like.push((kid, first)),
                Item::Check(index) => self.tested(*index, &mut checks),
            }
        }
        self.settle();
    }
}

pub(super) fn chapter<'d>(
    book: &mut Book<'_, 'd>,
    head: &Head<'d>,
    inputs: &Inputs<'_>,
    level: Level,
) -> Vec<(String, String)> {
    let page = book.page;
    let others = page
        .heads
        .all
        .iter()
        .filter(|other| other.node.path != head.node.path)
        .flat_map(Head::nodes)
        .chain(head.twins.iter().copied())
        .chain(head.more.iter().copied())
        .map(|node| node.path.as_str())
        .filter(|path| inside(path, &head.node.path));
    let reach = Reach::new(
        page.graph,
        page.rows,
        head.node,
        others.collect(),
        &head.helpers,
    );
    let whole = !head.node.path.contains('.');
    let title = if whole {
        page.speech.say("The machine as a whole")
    } else {
        page.titles
            .get(head.node.path.as_str())
            .cloned()
            .unwrap_or_default()
    };
    match level {
        Level::Section => book.section(&title),
        Level::Chapter => book.open(&title),
    }
    if !head.twins.is_empty() {
        let same = std::iter::once(head.node)
            .chain(head.twins.iter().copied())
            .chain(head.more.iter().copied());
        let names = same.map(|node| page.speech.home(&node.name));
        let names = names.collect::<Vec<_>>().join(", ");
        let text = page
            .speech
            .fill("The same calculation holds for: {}.", &[&names]);
        book.text(&text);
    }
    let mut chapter = Chapter {
        book,
        reach: &reach,
        signs: Signs::default(),
        told: HashSet::new(),
        like: Vec::new(),
        taken: Vec::new(),
    };
    chapter.reserve();
    chapter.cited(head.node);
    chapter.inputs();
    chapter.run();
    if !head.more.is_empty() {
        let title = chapter.book.say("The other cases, worked the same way");
        chapter.compare(title, &head.more, Some(head.node));
    }
    for one in figure::figures(inputs.design, inputs.bodies, &head.node.path) {
        chapter.book.figure(one.title, one.drawing);
    }
    for one in head.nodes().skip(1) {
        if let Some(one) = figure::loaded(inputs.design, one) {
            chapter.book.figure(one.title, one.drawing);
        }
    }
    chapter.summary();
    reach.loops
}

#[cfg(test)]
#[path = "chapter.test.rs"]
mod tests;
