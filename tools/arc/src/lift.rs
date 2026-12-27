use std::io::Write as _;
use std::path::Path;

use arc_design::Design;
use arc_drawing::{Changes, Entry, Judged, Page, Probe, Review, Row, Sure, judge};
use arc_solid::Body;
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::Outcome;
use crate::show::look::{self, Look};
use crate::show::read::{Format, Pick, listed};

pub(crate) fn scanned(file: &str) -> bool {
    arc_scan::ScanFormat::from_path(Path::new(file)).is_some()
}

pub(crate) fn scan(file: &str, way: Way, out: Option<&str>) -> Outcome {
    let found = arc_scan::lift_scan_file(Path::new(file), &arc_scan::ScanOpts::default()).map_err(
        |err| format!("{file}: {err}\n    fix: provide a valid .stl, .obj, .ply, or .xyz scan\n"),
    )?;
    if way == Way::Json {
        let text = serde_json::to_string_pretty(&found).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{text}\n"), true));
    }
    let summary = found.summary();
    let text = match out {
        None => found.arcl,
        Some(target) => {
            arc_syntax::keep(target, found.arcl.as_bytes())
                .map_err(|err| format!("{target} cannot be written: {err}\n"))?;
            format!("{target}\n{summary}")
        }
    };
    if out.is_none() {
        std::io::stderr()
            .write_all(summary.as_bytes())
            .map_err(|err| format!("{err}\n"))?;
    }
    Ok((text, true))
}

fn ending(file: &str) -> String {
    Path::new(file)
        .extension()
        .and_then(|end| end.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(crate) fn simulated(file: &str) -> bool {
    arc_simulation::ENDS.contains(&ending(file).as_str())
}

pub(crate) fn simulation(file: &str, way: Way, out: Option<&str>) -> Outcome {
    let bytes = std::fs::read(file).map_err(|err| format!("{file}: {err}\n"))?;
    let found =
        arc_simulation::parse(&ending(file), &bytes).map_err(|err| format!("{file}: {err}\n"))?;
    let text = match way {
        Way::Json => {
            let mut text =
                serde_json::to_string_pretty(&found).map_err(|err| format!("{err}\n"))?;
            text.push('\n');
            text
        }
        Way::Text => found.told(),
    };
    let Some(target) = out else {
        return Ok((text, true));
    };
    arc_syntax::keep(target, text.as_bytes())
        .map_err(|err| format!("{target} cannot be written: {err}\n"))?;
    Ok((format!("{target}\n"), true))
}

const CLOSED: [&str; 19] = [
    "sldprt",
    "sldasm",
    "ipt",
    "iam",
    "prt",
    "asm",
    "catpart",
    "catproduct",
    "f3d",
    "3dm",
    "x_t",
    "x_b",
    "jt",
    "sat",
    "iges",
    "igs",
    "fcstd",
    "skp",
    "scad",
];

pub(crate) fn closed(file: &str) -> Option<String> {
    let end = ending(file);
    if end == "e57" {
        return Some(format!(
            "{file}: Arc does not read `.e57`\n    fix: save the points as `.xyz` or `.ply` in the scanner's program, then `arc scan lidar NEW.xyz`\n"
        ));
    }
    CLOSED.contains(&end.as_str()).then(|| {
        format!(
            "{file}: Arc does not read `.{end}`\n    fix: save it as STEP in the program that made it, then `arc read NEW.step`\n"
        )
    })
}

pub(crate) fn is_pcb(file: &str) -> bool {
    arc_circuit::is_pcb_file(Path::new(file))
}

pub(crate) fn read_pcb(file: &str, way: Way, out: Option<&str>) -> Outcome {
    let spec = arc_circuit::parse_pcb_file(Path::new(file)).map_err(|err| format!("{err}\n"))?;
    if way == Way::Json {
        let mut body = serde_json::to_string_pretty(&spec).map_err(|err| format!("{err}\n"))?;
        body.push('\n');
        return Ok((body, true));
    }
    let summary = arc_circuit::board_summary(&spec);
    let arcl = arc_circuit::generate_enclosure_arcl(&spec, &arc_circuit::EnclosureOpts::default());
    if let Some(dest) = out {
        arc_syntax::keep(dest, arcl.as_bytes())
            .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
        return Ok((format!("{summary}{dest}\n"), true));
    }
    std::io::stderr()
        .write_all(summary.as_bytes())
        .map_err(|err| format!("{err}\n"))?;
    Ok((arcl, true))
}

pub(crate) fn drawn(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|end| {
        end.eq_ignore_ascii_case("dxf")
            || end.eq_ignore_ascii_case("dwg")
            || end.eq_ignore_ascii_case("pdf")
    })
}

pub(crate) fn lift(file: &str, out: Option<&str>) -> Outcome {
    let found = arc_drawing::lift(Path::new(file)).map_err(|err| {
        format!("{err}\n    fix: give a sheet of one part, drawn full size, with its views in line; for any other, list what it shows with `arc read {file} views` and write the part yourself\n")
    })?;
    let mut said = String::new();
    for line in &found.said {
        said.line(format_args!("{line}"));
    }
    let part = out.unwrap_or("PART.arcl");
    if found.open {
        said.line(format_args!("next: give the thickness a value, then"));
    } else {
        said.line(format_args!("next:"));
    }
    said.line(format_args!("    arc verify {part} --against {file:?}"));
    if let Some(view) = found.missing {
        said.line(format_args!(
            "    arc render {part} --view {view} --into {file:?} -o NEW.dxf"
        ));
    }
    said.line(format_args!("    arc render {part} --to step -o PART.step"));
    let text = match out {
        None => found.text,
        Some(out) => {
            arc_syntax::keep(out, found.text.as_bytes())
                .map_err(|err| format!("{out} cannot be written: {err}\n"))?;
            format!("{out}\n")
        }
    };
    std::io::stderr()
        .write_all(said.as_bytes())
        .map_err(|err| format!("{err}\n"))?;
    Ok((text, true))
}

pub(crate) fn page(file: &str) -> Result<Page, String> {
    Page::open(Path::new(file))
        .map_err(|err| format!("{err}\n    fix: give a DXF, DWG or PDF drawing\n"))
}

const STANDARD: &str = "standard";
const CHANGED: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Text,
    Json,
}

fn counted(one: &str) -> bool {
    Probe::of(one.split_once('@').map_or(one, |(word, _)| word)).is_some()
}

fn probe(file: &str, one: &str) -> Option<Result<Vec<Entry>, String>> {
    arc_drawing::probe(Path::new(file), one)
}

pub(crate) fn asks(
    file: &str,
    about: &[String],
    view: Option<&str>,
    most: Option<usize>,
) -> Outcome {
    let mut looked = Look::new(file, view, most);
    if view.is_some()
        && let Some(one) = about.iter().find(|one| *one == STANDARD || counted(one))
    {
        return Err(format!(
            "--layout names the sheet that `views` and `sheet` show; `{one}` reads the whole file, and its rows name their layout\n    fix: `arc read {file} sheet --layout Model`\n"
        ));
    }
    if let [one] = about
        && one == STANDARD
    {
        return crate::gap::follow::shown(file);
    }
    let sheet = || match view {
        Some(view) => Page::leaf(Path::new(file), view),
        None => page(file),
    };
    if about.is_empty() {
        return ask(file, &sheet()?, None);
    }
    let viewed = about
        .iter()
        .any(|one| one != STANDARD && !counted(one) && !look::asked(one));
    let page = if viewed { Some(sheet()?) } else { None };
    let (mut out, mut answered) = (String::new(), false);
    for one in about {
        let found = if one == STANDARD {
            crate::gap::follow::shown(file)
        } else if look::asked(one) {
            looked.told(one).map(|text| (text, true))
        } else if let Some(rows) = probe(file, one) {
            rows.map(|rows| (said(&rows), true))
        } else if let Some(page) = &page {
            ask(file, page, Some(one))
        } else {
            Err(format!("{file} has no `{one}`\n"))
        };
        match found {
            Ok((text, _)) => {
                out.push_str(&text);
                answered = true;
            }
            Err(wrong) => out.push_str(&wrong),
        }
    }
    if !answered {
        return Err(out);
    }
    Ok((out, true))
}

fn said(rows: &[Entry]) -> String {
    let mut out = String::new();
    for row in rows {
        out.line(format_args!("{}", row.shown));
    }
    out
}

#[derive(Serialize)]
#[serde(untagged)]
enum Told {
    Row(Box<Row>),
    Entry(Box<Entry>),
    Lost {
        path: String,
        problem: String,
        fix: String,
    },
}

impl Told {
    fn lost(path: &str, wrong: &str) -> Self {
        let (problem, fix) = wrong
            .trim_end()
            .split_once("\n    fix: ")
            .unwrap_or((wrong.trim_end(), ""));
        Self::Lost {
            path: path.to_owned(),
            problem: problem.to_owned(),
            fix: fix.to_owned(),
        }
    }

    fn shown(&self) -> String {
        match self {
            Self::Row(own) => format!("{}\n", own.shown),
            Self::Entry(own) => format!("{}\n", own.shown),
            Self::Lost { problem, fix, .. } => format!("{problem}\n    fix: {fix}\n"),
        }
    }
}

pub(crate) fn told(file: &str, about: &[String], pick: Pick<'_>) -> Outcome {
    if about.iter().any(|one| one == STANDARD) {
        return Err(format!(
            "`{STANDARD}` is a block of design text, so it has no JSON\n    fix: `arc read {file} {STANDARD}`\n"
        ));
    }
    if let Some(one) = about.iter().find(|one| look::asked(one)) {
        return Err(format!(
            "`{one}` is a text for reading, so it has no rows\n    fix: `arc read {file} {one}`\n"
        ));
    }
    let viewed = about.is_empty() || about.iter().any(|one| !counted(one));
    let page = if viewed { Some(page(file)?) } else { None };
    let mut rows: Vec<Told> = match (&page, about.is_empty()) {
        (Some(page), true) => page
            .all()
            .into_iter()
            .map(|row| Told::Row(Box::new(row)))
            .collect(),
        _ => Vec::new(),
    };
    for one in about {
        if let Some(found) = probe(file, one) {
            match found {
                Ok(found) => rows.extend(found.into_iter().map(|row| Told::Entry(Box::new(row)))),
                Err(wrong) => rows.push(Told::lost(one, &wrong)),
            }
            continue;
        }
        let Some(page) = &page else { continue };
        match page.ask(one) {
            Ok(found) => rows.extend(found.into_iter().map(|row| Told::Row(Box::new(row)))),
            Err(wrong) => rows.push(Told::lost(one, &wrong)),
        }
    }
    if pick.format != Format::Plain || !pick.fields.is_empty() {
        return listed(&rows, pick);
    }
    let mut out = String::new();
    let mut answered = false;
    let words = pick.words();
    for row in &rows {
        let value = serde_json::to_value(row).map_err(|err| format!("{err}\n"))?;
        let serde_json::Value::Object(map) = value else {
            continue;
        };
        if pick.kept(&words, &map) {
            answered |= !matches!(row, Told::Lost { .. });
            out.push_str(&row.shown());
        }
    }
    if answered {
        Ok((out, true))
    } else {
        listed(&rows, pick)
    }
}

fn ask(file: &str, page: &Page, about: Option<&str>) -> Outcome {
    let rows = match about {
        Some(about) => page.ask(about)?,
        None => page.all(),
    };
    let mut out = String::new();
    for row in &rows {
        out.line(format_args!("{}", row.shown));
    }
    if about == Some("views") {
        if let [first, ..] = page.leaves() {
            out.line(format_args!(
                "sheets in the file: {}; `arc read {file} views --layout {first:?}` reads one alone",
                page.leaves().join(", ")
            ));
        }
        out.line(format_args!("next: `arc verify {file}` finds its mistakes; for a part you rebuild from it, `arc verify part.arcl --against {file}` names each line that differs"));
        out.line(format_args!("{}", crate::ask::next::THEIRS));
    }
    Ok((out, true))
}

pub(crate) struct Scored {
    pub(crate) text: String,
    pub(crate) judged: Judged,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Score {
    Plain,
    Shown,
}

pub(crate) fn against_built(
    design: &Design,
    bodies: &[Body],
    sheet: &str,
    score: Score,
) -> Result<Scored, String> {
    let page = page(sheet)?;
    let mut judged = judge(&page, design, bodies);
    for name in page.leaves() {
        let own = judge(&Page::leaf(Path::new(sheet), name)?, design, bodies);
        if (own.pass, own.score) > (judged.pass, judged.score) {
            judged = own;
        }
    }
    let mut out = String::new();
    let word = if judged.pass { "agrees" } else { "differs" };
    if score == Score::Shown {
        out.line(format_args!("{sheet} {word} (score {:.4})", judged.score));
        for view in &judged.views {
            out.line(format_args!(
                "  view {} ({}): score {:.4}, recall {:.4}, precision {:.4}, missing {:.2} mm, extra {:.2} mm",
                view.view,
                view.camera,
                view.score,
                view.recall,
                view.precision,
                view.missing_mm,
                view.extra_mm
            ));
        }
    } else {
        out.line(format_args!("{sheet} {word}"));
    }
    for line in &judged.lines {
        out.line(format_args!("{line}"));
    }
    if !judged.pass {
        out.line(format_args!(
            "    places are mm from the lower left corner of the view; `arc read {sheet} view1` lists what it shows"
        ));
    }
    Ok(Scored { text: out, judged })
}

pub(crate) fn merge_against(
    verify_json: &str,
    design: &Design,
    bodies: &[Body],
    sheet: &str,
    score: Score,
) -> Result<(String, bool), String> {
    let scored = against_built(design, bodies, sheet, score)?;
    let mut value: serde_json::Value =
        serde_json::from_str(verify_json).map_err(|err| format!("{err}\n"))?;
    let agrees = scored.judged.pass;
    let against = serde_json::to_value(&scored.judged).map_err(|err| format!("{err}\n"))?;
    if let serde_json::Value::Object(map) = &mut value {
        let prev = map
            .get("pass")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        map.insert("pass".to_owned(), serde_json::Value::Bool(prev && agrees));
        map.insert("against".to_owned(), against);
    }
    let text = serde_json::to_string_pretty(&value).map_err(|err| format!("{err}\n"))?;
    Ok((format!("{text}\n"), agrees))
}

fn changed(since: &Changes) -> String {
    let mut out = String::new();
    if since.changes.is_empty() {
        return out;
    }
    let count = since.changes.len();
    let word = if count == 1 { "text" } else { "texts" };
    let of = since.source.as_deref().unwrap_or("its source");
    out.line(format_args!(
        "changed by hand since Arc drew {of}: {count} {word}"
    ));
    for one in since.changes.iter().take(CHANGED) {
        out.line(format_args!("  {}", one.say()));
        out.line(format_args!("    fix: {}", one.fix));
    }
    if count > CHANGED {
        out.line(format_args!(
            "  and {} more; `--json` lists all of them",
            count - CHANGED
        ));
    }
    out
}

pub fn sheet_review(file: &Path) -> Result<Review, String> {
    arc_drawing::review(file).map_err(|err| {
        format!("{err}\n    fix: give a DXF or DWG drawing with views in its model space\n")
    })
}

pub(crate) fn review(file: &str, way: Way) -> Outcome {
    let found = sheet_review(Path::new(file))?;
    let measured = found
        .findings
        .iter()
        .filter(|own| own.sure == Sure::Measured);
    let (all, sure) = (found.findings.len(), measured.count());
    if way == Way::Json {
        let text = serde_json::to_string_pretty(&found).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{text}\n"), sure == 0));
    }
    let mut out = String::new();
    if let Some(since) = &found.since {
        out.push_str(&changed(since));
    }
    for (index, own) in found.findings.iter().enumerate() {
        let likely = if own.sure == Sure::Likely {
            " (likely)"
        } else {
            ""
        };
        out.line(format_args!(
            "{}. {}{likely}, {}: {}",
            index + 1,
            own.kind,
            own.place(),
            own.say
        ));
        out.line(format_args!("    fix: {}", own.fix));
    }
    let word = if sure == 0 { "pass" } else { "fail" };
    out.line(format_args!(
        "{word}: {sure} measured, {} likely",
        all - sure
    ));
    out.line(format_args!("checked: {}", found.checked.join(", ")));
    out.line(format_args!("not checked: {}", found.unchecked.join("; ")));
    let inside = found
        .findings
        .iter()
        .find_map(|own| own.at.filter(|_| own.view != "sheet").map(|at| (own, at)));
    if let Some((own, [x, y])) = inside {
        let sheet = if own.sheet.is_empty() {
            String::new()
        } else {
            format!(" --layout {:?}", own.sheet)
        };
        out.line(format_args!("next: `arc read {file} {}@{x},{y}{sheet}` lists what is drawn there; places are mm from the lower left corner of the view", own.view));
    }
    Ok((out, sure == 0))
}
