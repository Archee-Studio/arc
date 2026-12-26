use std::path::Path;

use arc_design::{Node, Value};

use super::book::Book;
use super::front::{self, Verdicts};
use super::judge::Row;
use super::piece::{Check, Math, Piece, Role, Run, Title};
use super::proof::cells;
use super::speech::{Speech, capital, plain};
use super::{Inputs, front::sheet_label};

const CLOSE: usize = 5;

fn mass_text(node: &Node, speech: Speech) -> String {
    for key in ["mass", "weight"] {
        if let Some(value) = node.fact(key).filter(|val| matches!(val, Value::Number(_))) {
            return speech.shown(value);
        }
    }
    String::new()
}

fn material_text(node: &Node) -> String {
    node.fact("material")
        .and_then(Value::text)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

fn sheet_number(node: &Node) -> Option<&str> {
    node.hint("cad", "title")?
        .field("number")?
        .text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn bom(book: &mut Book<'_, '_>, inputs: &Inputs<'_>) {
    let (design, speech) = (book.page.design, book.page.speech);
    let path = Path::new(inputs.file).with_extension("");
    let stem = path.file_name().unwrap_or_default().to_string_lossy();
    let root_number = sheet_number(&design.root);
    let mut rows = Vec::new();
    let mut has_mass = false;
    if inputs.sheets.made.is_empty() {
        let material = material_text(&design.root);
        let mass = mass_text(&design.root, speech);
        if !material.is_empty() || !mass.is_empty() {
            has_mass = !mass.is_empty();
            let sheet = sheet_label(Some(&design.root), root_number, 0, &stem, speech);
            rows.push((speech.title(&design.root), material, mass, sheet));
        }
    } else {
        for (idx, (name, mat)) in inputs.sheets.made.iter().enumerate() {
            let node = design.root.find(name);
            let title = node.map_or_else(
                || plain(name),
                |one| {
                    one.fact("name")
                        .and_then(Value::text)
                        .map_or_else(|| capital(&speech.name(&one.name)), |txt| speech.part(txt))
                },
            );
            let material = mat
                .as_deref()
                .map(str::to_owned)
                .unwrap_or_else(|| node.map_or_else(String::new, material_text));
            let mass = node.map_or_else(String::new, |one| mass_text(one, speech));
            has_mass |= !mass.is_empty();
            let sheet = sheet_label(node, root_number, idx + 1, name, speech);
            rows.push((title, material, mass, sheet));
        }
    }
    if rows.is_empty() && inputs.sheets.bought.is_empty() {
        return;
    }
    book.part("Bill of materials");
    if has_mass {
        let heads = book.heads(&["Part", "Material", "Mass", "Sheet"]);
        let table_rows = rows
            .into_iter()
            .map(|(part, material, mass, sheet)| {
                vec![
                    Run::text(part),
                    Run::text(material),
                    Run::text(mass),
                    Run::text(sheet),
                ]
            })
            .collect();
        let title = book.say("Bill of materials");
        book.table((Role::Summary, title), (&[4, 2, 2, 3], heads), table_rows);
    } else {
        let heads = book.heads(&["Part", "Material", "Sheet"]);
        let table_rows = rows
            .into_iter()
            .map(|(part, material, _, sheet)| {
                vec![Run::text(part), Run::text(material), Run::text(sheet)]
            })
            .collect();
        let title = book.say("Bill of materials");
        book.table((Role::Summary, title), (&[4, 3, 4], heads), table_rows);
    }
    if !inputs.sheets.bought.is_empty() {
        let bought = inputs
            .sheets
            .bought
            .iter()
            .map(|name| speech.name(name))
            .collect::<Vec<_>>()
            .join(", ");
        book.text(&speech.fill("Bought parts, without a sheet: {}.", &[&bought]));
    }
}

fn close_summary(book: &mut Book<'_, '_>, verdicts: &Verdicts) {
    let page = book.page;
    let speech = page.speech;
    book.part("Conclusion");
    verdicts.say(book);
    let close: Vec<Check> = front::close_rows(page)
        .into_iter()
        .take(CLOSE)
        .map(|row| page.check((row, 1)))
        .collect();
    if close.is_empty() {
        return;
    }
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

pub(super) fn brief(
    book: &mut Book<'_, '_>,
    verdicts: &Verdicts,
    inputs: &Inputs<'_>,
    before: Vec<Piece>,
) {
    front::overview(book, verdicts);
    let given = book.page.given();
    if !given.is_empty() || !before.is_empty() {
        book.part("Key specifications");
        let heads = book.heads(&["Value", "Is", "Where from"]);
        let title = book.say("Given");
        book.table((Role::Inputs, title), (&[3, 2, 4], heads), given);
        before.into_iter().for_each(|piece| book.add(piece));
    }
    bom(book, inputs);
    front::open(book, inputs.open);
    front::assumed(book);
    close_summary(book, verdicts);
}

fn provenance(book: &mut Book<'_, '_>, row: &Row<'_>) -> String {
    let page = book.page;
    if let Some((place, _)) = page.pointed(row) {
        let origin = place
            .fact
            .origin
            .as_ref()
            .or_else(|| page.graph.origin(place).fact.origin.as_ref());
        if let Some(origin) = origin {
            let basis = capital(&page.speech.say(origin.basis.text()));
            let cited = book.source(&origin.reason);
            return format!("{basis}: {cited}");
        }
    }
    if !row.check.file.is_empty() {
        let name = Path::new(&row.check.file)
            .file_name()
            .map_or(row.check.file.as_str(), |file| {
                file.to_str().unwrap_or(row.check.file.as_str())
            });
        if row.check.line > 0 {
            return format!("{name}:{}", row.check.line);
        }
        return name.to_owned();
    }
    if !row.check.rests.is_empty() {
        return page
            .speech
            .fill("{} checks", &[&row.check.rests.len().to_string()]);
    }
    page.speech.say("From the values of this design")
}

fn ledger(book: &mut Book<'_, '_>, inputs: &Inputs<'_>) {
    let page = book.page;
    let mut rows: Vec<&Row<'_>> = page.rows.iter().collect();
    rows.sort_by_key(|row| (row.check.pass, page.order(&row.node.path), row.check.line));
    let mut table_rows = Vec::new();
    for row in rows {
        let check = page.check((row, 1));
        let source = provenance(book, row);
        let mut line = cells(&check, Some(&check.place));
        line.insert(4, Run::text(source));
        table_rows.push(line);
    }
    let (studied, _) = front::studied(page, inputs.studies);
    for check in studied {
        let mut line = cells(&check, Some(&check.place));
        line.insert(4, Run::text(check.place));
        table_rows.push(line);
    }
    if table_rows.is_empty() {
        return;
    }
    book.part("Verification ledger");
    let heads = book.heads(&[
        "Step",
        "Guards against",
        "Result and limit",
        "Margin",
        "Provenance",
        "Verdict",
    ]);
    let title = book.say("Verification ledger");
    book.table(
        (Role::Plain, title),
        (&[3, 4, 4, 2, 3, 2], heads),
        table_rows,
    );
}

fn signoff(book: &mut Book<'_, '_>, title: &Title) {
    let speech = book.page.speech;
    let mut rows = Vec::new();
    let mut seen = Vec::new();
    for (role, name) in &title.people {
        seen.push(role.clone());
        rows.push(vec![
            Run::text(role.clone()),
            Run::text(name.clone()),
            Vec::new(),
            Vec::new(),
        ]);
    }
    for key in ["Designed by", "Checked by", "Approved by"] {
        let role = speech.say(key);
        if !seen.contains(&role) {
            rows.push(vec![Run::text(role), Vec::new(), Vec::new(), Vec::new()]);
        }
    }
    book.part("Review and approval");
    let heads = book.heads(&["Role", "Name", "Signature", "Date"]);
    let heading = book.say("Review and approval");
    book.table((Role::Plain, heading), (&[3, 3, 3, 2], heads), rows);
}

pub(super) fn compliance(
    book: &mut Book<'_, '_>,
    verdicts: &Verdicts,
    inputs: &Inputs<'_>,
    before: Vec<Piece>,
    title: &Title,
) {
    front::overview(book, verdicts);
    let given = book.page.given();
    if !given.is_empty() || !before.is_empty() {
        book.part("Requirements matrix");
        let heads = book.heads(&["Value", "Is", "Where from"]);
        let heading = book.say("Requirements matrix");
        book.table((Role::Inputs, heading), (&[3, 2, 4], heads), given);
        before.into_iter().for_each(|piece| book.add(piece));
    }
    ledger(book, inputs);
    front::open(book, inputs.open);
    front::assumed(book);
    front::fits(book);
    front::drawings(book, inputs);
    front::conclusion(book, verdicts);
    signoff(book, title);
}
