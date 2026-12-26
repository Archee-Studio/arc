use arc_design::{Node, Sign, Value};

use super::book::Book;
use super::judge::{Row, Sides, Weight};
use super::page::Page;
use super::piece::{Check, Math, Piece, Role, Run, Title};
use super::proof::cells;
use super::rule::Way;
use super::speech::{Speech, capital, plain};
use super::{Inputs, Open, Study};

const TINY: f64 = 1e-6;
const CLOSE: usize = 5;

fn measured(value: f64, unit: &str, speech: Speech) -> Math {
    let small = value != 0.0 && value.abs() < TINY;
    let digits = if small {
        format!("{value:.0e}")
    } else {
        arc_design::Quantity::plain(value).shown().0
    };
    Math::Amount(speech.digits(&digits), speech.unit(unit))
}

pub(super) fn studied(page: &Page<'_, '_>, studies: &[Study]) -> (Vec<Check>, Vec<String>) {
    let speech = page.speech;
    let (mut found, mut open) = (Vec::new(), Vec::new());
    for study in studies {
        let name = speech.say(study.name);
        let answer = match &study.result {
            Ok(answer) => answer,
            Err(fault) => {
                open.push(format!("{name}: {}; {}", fault.message, fault.fix));
                continue;
            }
        };
        found.extend(answer.findings.iter().map(|one| {
            let way = match one.sign {
                Sign::Most => Way::AtMost,
                Sign::Least => Way::AtLeast,
            };
            let room = (one.limit != 0.0).then(|| way.room(one.value, one.limit));
            let limit = measured(one.limit, one.unit, speech);
            Check {
                place: capital(&name),
                say: capital(&[speech.name(&one.check), one.say.clone()].join(": ")),
                left: measured(one.value, one.unit, speech),
                right: Math::row(vec![Math::Mark(way.mark()), limit]),
                margin: page.margin(room, one.pass.into()),
                verdict: page.verdict(one.pass.into()),
                pass: one.pass,
            }
        }));
        open.extend(answer.skipped.iter().cloned());
    }
    (found, open)
}

fn headline<'r, 'd>(page: &'r Page<'_, 'd>) -> Vec<(&'r Row<'d>, usize)> {
    let mut seen: Vec<(&str, String)> = Vec::new();
    let mut steps: Vec<(String, Vec<&Row<'_>>)> = Vec::new();
    let mut rows: Vec<&Row<'_>> = page.rows.iter().collect();
    rows.sort_by_key(|row| page.order(&row.node.path));
    for row in rows {
        if row.check.pass && (!row.headline() || row.identity()) {
            continue;
        }
        if let Some((node, name)) = page.left(row) {
            let text = row.sides.as_ref().map_or_else(String::new, Sides::text);
            let key = (node, format!("{name} {text}"));
            if row.check.pass && seen.contains(&key) {
                continue;
            }
            seen.push(key);
        }
        let step = page.step(&row.node.path);
        match steps.iter_mut().find(|(known, _)| *known == step) {
            Some((_, rows)) => rows.push(row),
            None => steps.push((step, vec![row])),
        }
    }
    steps
        .iter()
        .flat_map(|(_, rows)| Page::kept(rows))
        .collect()
}

pub(super) struct Verdicts {
    pub(super) all: Vec<Check>,
    pub(super) open: Vec<String>,
    faults: Vec<String>,
    total: usize,
    failed: usize,
    rest: usize,
}

impl Verdicts {
    pub(super) fn of(page: &Page<'_, '_>, inputs: &Inputs<'_>) -> Self {
        let (found, mut open) = studied(page, inputs.studies);
        let checks = &page.design.checks;
        let total = checks.len() + found.len();
        let failed = checks.iter().filter(|check| !check.pass).count();
        let failed = failed + found.iter().filter(|one| !one.pass).count();
        let heads = headline(page);
        let shown: usize = heads.iter().map(|one| one.1).sum();
        let mut all: Vec<Check> = heads.into_iter().map(|one| page.check(one)).collect();
        all.extend(found);
        let mut names: Vec<String> = Vec::new();
        for one in inputs.open {
            let name = page.speech.say(&one.name);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        open.splice(0..0, names);
        let mut faults: Vec<String> = Vec::new();
        for fault in inputs.faults {
            let text = page.speech.quoted(&fault.message);
            if !faults.contains(&text) {
                faults.push(text);
            }
        }
        Self {
            all,
            open,
            faults,
            total,
            failed,
            rest: checks.len().saturating_sub(shown),
        }
    }

    pub(super) fn say(&self, book: &mut Book<'_, '_>) {
        let speech = book.page.speech;
        for fault in &self.faults {
            let text = speech.fill("The design does not hold: {}.", &[fault]);
            book.add(Piece::Text(vec![Run::Alarm(text)]));
        }
        book.add(Piece::Text(vec![self.said(speech)]));
        if !self.open.is_empty() {
            let text = "Not proven in this report: {}.";
            let text = speech.fill(text, &[&self.open.join("; ")]);
            book.add(Piece::Gap(text));
        }
    }

    fn said(&self, speech: Speech) -> Run {
        let (total, failed) = (self.total.to_string(), self.failed.to_string());
        match (self.total, self.failed) {
            (0, _) => Run::Alarm(speech.say("No check is written in this design.")),
            _ if self.failed == 0 && !self.faults.is_empty() => {
                Run::Text(speech.fill("The {} checks written in it hold.", &[&total]))
            }
            (1, 0) => Run::Strong(speech.say("Its one check holds.")),
            (_, 0) => Run::Strong(speech.fill("All {} checks hold.", &[&total])),
            _ => Run::Alarm(speech.fill("{} of {} checks fail.", &[&failed, &total])),
        }
    }
}

pub(super) fn overview(book: &mut Book<'_, '_>, verdicts: &Verdicts) {
    let page = book.page;
    let speech = page.speech;
    book.part("Overview");
    verdicts.say(book);
    let main = page.main();
    let title = book.say("Main values");
    let heads = book.heads(&["Value", "Is", "Value", "Is"]);
    book.table((Role::Summary, title), (&[3, 2, 3, 2], heads), main);
    if verdicts.all.is_empty() {
        return;
    }
    let mut before = String::new();
    let rows = verdicts.all.iter().map(|one| {
        let place = if one.place == before { "" } else { &one.place };
        before.clone_from(&one.place);
        cells(one, Some(place))
    });
    let rows = rows.collect();
    let heads = [
        "Step",
        "Guards against",
        "Result and limit",
        "Margin",
        "Verdict",
    ];
    let heads = book.heads(&heads);
    let title = book.say("Checks that decide");
    book.table((Role::Summary, title), (&[4, 4, 5, 2, 2], heads), rows);
    if verdicts.rest > 0 {
        let rest = verdicts.rest.to_string();
        let text = "{} more checks hold: sizes, fits and ranges of the methods.";
        book.text(&speech.fill(text, &[&rest]));
    }
}

pub(super) fn brief(book: &mut Book<'_, '_>, before: Vec<Piece>) {
    let page = book.page;
    let given = page.given();
    if given.is_empty() && before.is_empty() {
        return;
    }
    book.part("What was asked");
    let heads = book.heads(&["Value", "Is", "Where from"]);
    let title = book.say("Given");
    book.table((Role::Inputs, title), (&[3, 2, 4], heads), given);
    before.into_iter().for_each(|piece| book.add(piece));
}

pub(super) fn closing(book: &mut Book<'_, '_>, inputs: &Inputs<'_>) {
    if !book.folded {
        open(book, inputs.open);
        fits(book);
        assumed(book);
        drawings(book, inputs);
        return;
    }
    fits(book);
    let title = book.say("Assumptions, open questions and drawings");
    book.gather(&title);
    let bare = book.pieces.len();
    open(book, inputs.open);
    assumed(book);
    drawings(book, inputs);
    if book.pieces.len() == bare {
        book.pieces.pop();
    }
}

pub(super) fn open(book: &mut Book<'_, '_>, open: &[Open]) {
    if open.is_empty() {
        return;
    }
    let title = book.say("What is not calculated yet");
    book.open(&title);
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for one in open {
        let name = capital(&book.say(&one.name));
        let text = format!("{}.", capital(&book.page.speech.quoted(&one.why)));
        match grouped.iter_mut().find(|(known, _)| *known == name) {
            Some((_, items)) => {
                if !items.contains(&text) {
                    items.push(text);
                }
            }
            None => grouped.push((name, vec![text])),
        }
    }
    let mut rows = Vec::new();
    for (name, items) in grouped {
        for (at, text) in items.into_iter().enumerate() {
            let topic = if at == 0 {
                Run::text(name.clone())
            } else {
                Vec::new()
            };
            rows.push(vec![topic, Run::text(text)]);
        }
    }
    let heads = book.heads(&["Topic", "Scope / Assumption"]);
    book.table((Role::Plain, title), (&[3, 7], heads), rows);
}

pub(super) fn fits(book: &mut Book<'_, '_>) {
    let page = book.page;
    let rows = page.rows.iter().filter(|row| {
        let loose = page.heads.home(&row.node.path).is_none() && row.node.path.contains('.');
        row.weight == Weight::Fit || loose && row.main()
    });
    let rows: Vec<&Row<'_>> = rows.collect();
    let sizes = page.sizes();
    if rows.is_empty() && sizes.is_empty() && page.toleranced().is_empty() {
        return;
    }
    let title = book.say("Sizes and fits");
    book.open(&title);
    let heads = book.heads(&["What", "Sizes", "Count"]);
    book.table((Role::Plain, title), (&[3, 6, 1], heads), sizes);
    let checks = page.folded(&rows);
    let rows = checks.iter().map(|check| cells(check, None)).collect();
    let heads = book.heads(&["Guards against", "Result and limit", "Margin", "Verdict"]);
    let title = book.say("Checks of the sizes");
    book.table((Role::Plain, title), (&[4, 5, 2, 2], heads), rows);
    let heads = book.heads(&["Part", "Size and tolerance", "Count"]);
    let title = book.say("Toleranced sizes");
    book.table((Role::Plain, title), (&[4, 3, 1], heads), page.toleranced());
}

pub(super) fn assumed(book: &mut Book<'_, '_>) {
    let rows = book.page.assumed();
    if rows.is_empty() {
        return;
    }
    let title = book.say("Assumed values");
    book.open(&title);
    let text = book.say("The design rests on these values until they are confirmed. Change one and every result after it is worked out again.");
    book.text(&text);
    let heads = book.heads(&["Value", "Is", "Because", "Used in", "Checks on it"]);
    book.table((Role::Plain, title), (&[3, 2, 4, 3, 2], heads), rows);
}

fn numbered(whole: &str, item: usize) -> String {
    let head = whole.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail = whole.get(head.len()..).unwrap_or("");
    if !tail.is_empty() && tail.bytes().all(|digit| digit == b'0') {
        return format!("{head}{item:0width$}", width = tail.len());
    }
    let mark = whole.chars().rev().find(|c| !c.is_alphanumeric());
    format!("{whole}{}{item:02}", mark.unwrap_or('-'))
}

fn sheet_number(node: &Node) -> Option<&str> {
    node.hint("cad", "title")?
        .field("number")?
        .text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub(super) fn sheet_label(
    node: Option<&Node>,
    root_number: Option<&str>,
    item: usize,
    path: &str,
    speech: Speech,
) -> String {
    if let Some(number) = node.and_then(sheet_number) {
        return number.to_owned();
    }
    if item > 0
        && let Some(number) = root_number
    {
        return numbered(number, item);
    }
    capital(&speech.path(path))
}

pub(super) fn drawings(book: &mut Book<'_, '_>, inputs: &Inputs<'_>) {
    let (design, speech) = (book.page.design, book.page.speech);
    if inputs.bodies.is_empty() {
        return;
    }
    let path = std::path::Path::new(inputs.file).with_extension("");
    let stem = path.file_name().unwrap_or_default().to_string_lossy();
    let root_number = sheet_number(&design.root);
    let title = |path: &str| {
        let Some(node) = design.root.find(path) else {
            return plain(path);
        };
        let named = node.fact("name").and_then(Value::text);
        named.map_or_else(
            || capital(&speech.name(&node.name)),
            |name| speech.part(name),
        )
    };
    let row = |name: String, material: &str, sheet: String| {
        vec![Run::text(name), Run::text(material), Run::text(sheet)]
    };
    let whole = (
        speech.title(&design.root),
        String::new(),
        sheet_label(Some(&design.root), root_number, 0, &stem, speech),
        stem.to_string(),
    );
    let parts = inputs
        .sheets
        .made
        .iter()
        .enumerate()
        .map(|(idx, (name, material))| {
            let material = material.as_deref().unwrap_or_default().to_owned();
            let node = design.root.find(name);
            let sheet = sheet_label(node, root_number, idx + 1, name, speech);
            (title(name), material, sheet, name.clone())
        });
    let items: Vec<(String, String, String, String)> =
        std::iter::once(whole).chain(parts).collect();
    let labels: Vec<String> = items.iter().map(|(name, ..)| name.clone()).collect();
    let labels = disambiguate(&labels, &items, speech);
    let rows = labels
        .into_iter()
        .zip(items)
        .map(|(label, (_, material, sheet, _))| row(label, &material, sheet))
        .collect();
    let name = book.say("Drawings");
    book.open(&name);
    let heads = book.heads(&["Part", "Material", "Sheet"]);
    book.table((Role::Plain, name), (&[3, 2, 4], heads), rows);
    if !inputs.sheets.bought.is_empty() {
        let bought = inputs.sheets.bought.iter().map(|name| speech.name(name));
        let bought = bought.collect::<Vec<_>>().join(", ");
        book.text(&speech.fill("Bought parts, without a sheet: {}.", &[&bought]));
    }
}

fn disambiguate(
    labels: &[String],
    items: &[(String, String, String, String)],
    speech: Speech,
) -> Vec<String> {
    let mut out = Vec::with_capacity(labels.len());
    for (idx, label) in labels.iter().enumerate() {
        let dup = labels
            .iter()
            .enumerate()
            .any(|(other, name)| other != idx && name == label);
        if !dup {
            out.push(label.clone());
            continue;
        }
        let id = items.get(idx).map_or("", |one| one.3.as_str());
        let nice = speech.home(id);
        let clashes = items.iter().enumerate().any(|(other, one)| {
            other != idx && labels.get(other) == Some(label) && speech.home(&one.3) == nice
        });
        let tag = if clashes || nice.is_empty() {
            plain(id)
        } else {
            nice
        };
        out.push(format!("{label} ({tag})"));
    }
    out
}

pub(super) fn close_rows<'r, 'd>(page: &'r Page<'_, 'd>) -> Vec<&'r Row<'d>> {
    let mut rows: Vec<&Row<'_>> = page
        .rows
        .iter()
        .filter(|row| (!row.check.pass || row.headline()) && !row.identity())
        .collect();
    let margin = |row: &Row<'_>| row.sides.as_ref().map_or(f64::MAX, |sides| sides.margin);
    rows.sort_by(|a, b| margin(a).total_cmp(&margin(b)));
    let mut seen: Vec<String> = Vec::new();
    rows.retain(|row| {
        let key = row.sides.as_ref().map(Sides::text).unwrap_or_default();
        let fresh = row.sides.is_some() && !seen.contains(&key);
        seen.push(key);
        fresh
    });
    rows
}

pub(super) fn conclusion(book: &mut Book<'_, '_>, verdicts: &Verdicts) {
    let page = book.page;
    let speech = page.speech;
    book.part("Conclusion");
    verdicts.say(book);
    let close: Vec<Check> = close_rows(page)
        .into_iter()
        .take(CLOSE)
        .map(|row| page.check((row, 1)))
        .collect();
    if !close.is_empty() {
        book.text(&speech.say("The smallest margins, where a change is felt first:"));
        let points = close.iter().map(|one| {
            let result = Math::row(vec![one.left.clone(), one.right.clone()]);
            vec![
                Run::Text(format!("{}, {}: ", one.place, one.say)),
                Run::Math(result),
                Run::Text(format!(" ({})", one.margin)),
            ]
        });
        book.add(Piece::Points(points.collect()));
    }
    let mut weights = page.design.assumptions(&[]);
    weights.sort_by_key(|one| std::cmp::Reverse(one.checks));
    weights.retain(|one| one.checks > 0);
    if !weights.is_empty() {
        book.text(
            &speech.say("The assumed values that the most checks rest on, to confirm first:"),
        );
        let points = weights.iter().take(CLOSE).map(|one| {
            let path = one.paths.first().map_or("", String::as_str);
            let (home, name) = path.rsplit_once('.').unwrap_or(("", path));
            let node = page.graph.node(home).unwrap_or(&page.design.root);
            let label = capital(&speech.label(node, name, &one.value));
            let checks = speech.fill("{} checks", &[&one.checks.to_string()]);
            Run::text(format!("{label} = {} ({checks})", speech.shown(&one.value)))
        });
        book.add(Piece::Points(points.collect()));
    }
}

pub(super) fn flattened(value: &Value) -> String {
    match value {
        Value::Text(text) => text.trim().to_owned(),
        Value::List(items) => items
            .iter()
            .map(flattened)
            .filter(|one| !one.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

pub(super) fn title(
    root: &Node,
    speech: Speech,
    name: String,
    meta: &super::layout::ReportMeta,
) -> Title {
    let text = |key: &str| {
        let value = root.hint("cad", "title")?.field(key)?;
        Some(flattened(value))
    };
    let held = |key: &str| text(key).unwrap_or_default();
    let roles = [
        ("drawn", "Designed by", meta.author.as_deref()),
        ("guided", "Guided by", None),
        ("checked", "Checked by", meta.reviewer.as_deref()),
        ("approved", "Approved by", None),
    ];
    let people = roles.into_iter().filter_map(|(key, role, preferred)| {
        let found = preferred
            .map(str::to_owned)
            .or_else(|| text(key).filter(|name| !name.is_empty()))?;
        Some((speech.say(role), found))
    });
    let about = root.fact("about").and_then(Value::text).unwrap_or_default();
    Title {
        about: if about == name {
            String::new()
        } else {
            capital(about)
        },
        name,
        project: held("project"),
        number: meta.document_id.clone().unwrap_or_else(|| held("number")),
        revision: meta.revision.clone().unwrap_or_default(),
        date: meta.date.clone().unwrap_or_default(),
        organisation: meta
            .organization
            .clone()
            .unwrap_or_else(|| held("organisation")),
        department: meta.department.clone().unwrap_or_default(),
        people: people.collect(),
    }
}

#[cfg(test)]
#[path = "front.test.rs"]
mod tests;
