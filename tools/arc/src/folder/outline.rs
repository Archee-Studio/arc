use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use arc_design::{Design, Library, Node, beside};
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::Outcome;
use crate::ask::note::Note;
use crate::folder::project::{FsStore, LoadedProject, ProjectError, SolveMode};
use crate::verify::under;

const CALC: &str = "calc";
const PARTS: &str = "parts";
const LONE: &str =
    "no file uses it, so a change here moves nothing: `use` it where its numbers are needed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Job {
    Calculation,
    Part,
    Assembly,
    Broken,
    Rules,
}

impl Job {
    const fn text(self) -> &'static str {
        match self {
            Self::Calculation => "calculation",
            Self::Part => "part",
            Self::Assembly => "assembly",
            Self::Broken => "broken",
            Self::Rules => "rules",
        }
    }
}

#[derive(Debug, Serialize)]
struct Row {
    file: String,
    job: Job,
    uses: Vec<String>,
    held: usize,
    checks: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

fn shaped(node: &Node) -> bool {
    node.walk().any(|one| one.solid && !one.cut)
}

fn main_part(library: &Library, file: &str) -> Option<String> {
    let own = library.files.iter().find(|one| one.source.name == file)?;
    let part = own.file.parts.get(own.main()?)?;
    Some(part.name.text.clone())
}

fn seen<'d>(design: &'d Design, part: &str) -> Option<&'d Node> {
    design.root.walk().find(|node| node.of == part)
}

fn count(design: &Design, path: &str) -> (usize, usize) {
    let mine = || {
        design
            .checks
            .iter()
            .filter(|check| under(&check.path, path))
    };
    (mine().filter(|check| check.pass).count(), mine().count())
}

fn rows(project: &LoadedProject) -> Vec<Row> {
    let mut designs: BTreeMap<&str, Design> = BTreeMap::new();
    let mut wrong: BTreeMap<&str, String> = BTreeMap::new();
    for file in &project.files {
        match project.solve(file, None, &[], SolveMode::Light) {
            Ok((design, _)) => {
                designs.insert(file, design);
            }
            Err(reports) => {
                let message = reports.first().map(|one| one.message.clone());
                wrong.insert(file, message.unwrap_or_default());
            }
        }
    }
    let mut part_index: HashMap<&str, (&Design, &Node)> = HashMap::new();
    for design in designs.values() {
        for node in design.root.walk() {
            part_index.entry(node.of.as_str()).or_insert((design, node));
        }
    }
    let mut out: Vec<Row> = Vec::with_capacity(project.files.len());
    let mut shapes: HashMap<String, bool> = HashMap::with_capacity(project.files.len());
    for file in &project.files {
        let mut row = Row {
            file: file.clone(),
            job: Job::Broken,
            uses: Vec::new(),
            held: 0,
            checks: 0,
            problem: None,
        };
        let library = project.library(file).ok();
        let own = library
            .as_ref()
            .and_then(|all| all.files.iter().find(|one| one.source.name == *file));
        if let Some(own) = own {
            let near = own.file.uses.iter().map(|name| beside(file, &name.text));
            row.uses = near.filter(|name| !name.starts_with("std/")).collect();
        }
        let part = library.as_ref().and_then(|all| main_part(all, file));
        let alone = designs
            .get(file.as_str())
            .map(|design| (design, &design.root));
        let inside = part
            .as_deref()
            .and_then(|name| part_index.get(name).copied());
        if let Some((design, node)) = alone.or(inside) {
            let solid = shaped(node);
            shapes.insert(file.clone(), solid);
            row.job = if solid { Job::Part } else { Job::Calculation };
            (row.held, row.checks) = count(design, &node.path);
        } else {
            row.problem = wrong.remove(file.as_str());
        }
        out.push(row);
    }
    for row in &mut out {
        let joins = row
            .uses
            .iter()
            .any(|used| shapes.get(used).copied().unwrap_or(false));
        if row.job == Job::Part && joins {
            row.job = Job::Assembly;
        }
    }
    let shape = out
        .iter()
        .any(|row| matches!(row.job, Job::Part | Job::Assembly));
    let lone_flags: Vec<bool> = {
        let used: HashSet<&str> = out
            .iter()
            .flat_map(|row| row.uses.iter().map(String::as_str))
            .collect();
        out.iter()
            .map(|row| shape && row.job == Job::Calculation && !used.contains(row.file.as_str()))
            .collect()
    };
    for (row, lone) in out.iter_mut().zip(lone_flags) {
        row.problem = lone.then(|| LONE.to_owned()).or_else(|| row.problem.take());
    }
    let own = project
        .rules
        .iter()
        .filter(|rule| !rule.path.starts_with("std/"));
    out.extend(own.map(|rule| Row {
        file: rule.path.clone(),
        job: Job::Rules,
        uses: Vec::new(),
        held: 0,
        checks: 0,
        problem: None,
    }));
    out
}

pub(crate) fn bare(folder: &str) -> String {
    let drawn = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry.path().extension().is_some_and(|end| {
                end.eq_ignore_ascii_case("dxf") || end.eq_ignore_ascii_case("dwg")
            })
        });
    if drawn {
        return format!(
            "`{folder}` holds drawings and no .arcl file\n    fix: check a drawing by its name: `arc verify {folder}/NAME.dxf`\n"
        );
    }
    format!(
        "`{folder}` holds no .arcl file\n    fix: `arc init --kind bracket` writes a starter; `arc init --list` names the others\n"
    )
}

fn load(folder: &str) -> Result<LoadedProject, String> {
    let project =
        LoadedProject::load(Path::new(folder), &[], &FsStore).map_err(ProjectError::shown)?;
    if project.files.is_empty() {
        return Err(bare(folder));
    }
    Ok(project)
}

fn state(row: &Row) -> String {
    let held = (row.checks > 0).then(|| format!("{} of {} checks hold", row.held, row.checks));
    let told: Vec<String> = held.into_iter().chain(row.problem.clone()).collect();
    told.join("; ")
}

pub(crate) fn text(folder: &str) -> Outcome {
    let rows = rows(&load(folder)?);
    let wide = rows.iter().map(|row| row.file.len()).max().unwrap_or(0);
    let mut out = String::new();
    for row in &rows {
        let uses = if row.uses.is_empty() {
            String::new()
        } else {
            format!("uses {}", row.uses.join(", "))
        };
        let told: Vec<String> = [state(row), uses]
            .into_iter()
            .filter(|one| !one.is_empty())
            .collect();
        let line = format!(
            "{:<wide$}  {:<11}  {}",
            row.file,
            row.job.text(),
            told.join("; ")
        );
        out.line(format_args!("{}", line.trim_end()));
    }
    out.line(format_args!(
        "next: `arc verify {folder}` for every check, `arc read FILE` for the values"
    ));
    Ok((out, true))
}

pub(crate) fn json(folder: &str) -> Outcome {
    let text = serde_json::to_string(&rows(&load(folder)?)).map_err(|err| format!("{err}\n"))?;
    Ok((format!("{text}\n"), true))
}

pub(crate) fn misplaced(project: &LoadedProject, designs: &BTreeMap<String, Design>) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    let mut noted: HashSet<String> = HashSet::new();
    for (name, design) in designs {
        let Ok(library) = project.library(name) else {
            continue;
        };
        for file in library.files.iter().map(|one| one.source.name.as_str()) {
            let home = file.rsplit('/').nth(1).unwrap_or("");
            if ![CALC, PARTS].contains(&home) || noted.contains(file) {
                continue;
            }
            let part = main_part(&library, file);
            let Some(node) = part.and_then(|part| seen(design, &part)) else {
                continue;
            };
            let (message, fix) = match (home, shaped(node)) {
                (CALC, true) => (
                    "this file has a body, and `calc/` holds sums without one",
                    "move the shape to `parts/` and let it `use ../calc/NAME`",
                ),
                (PARTS, false) => (
                    "this file has no body, and `parts/` holds bodies",
                    "move it to `calc/`, then the parts can `use ../calc/NAME`",
                ),
                _ => continue,
            };
            noted.insert(file.to_owned());
            out.push(Note {
                file: file.to_owned(),
                line: 1,
                at: node.of.clone(),
                message: message.to_owned(),
                fix,
            });
        }
    }
    out
}
