use std::path::Path;

use arc_design::{Design, Library, Moved, Spot, bodies, moved};
use arc_solid::Body;
use arc_syntax::Lines as _;
use arc_syntax::Report;
use serde::Serialize;

use crate::ask::next;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, solve_library};
use crate::folder::record::{Cause, Problem};

pub(crate) fn shown(reports: &[Report]) -> String {
    let enriched = crate::suggest::enrich_reports(reports);
    let mut out: String = enriched.iter().map(Report::show).collect();
    let plural = if enriched.len() == 1 { "" } else { "s" };
    out.line(format_args!("{} problem{plural}", enriched.len()));
    if let Some(line) = next::after_fault(&enriched) {
        out.line(format_args!("{line}"));
    }
    out
}

pub(crate) enum Broken {
    Text(Vec<Report>),
    Plain(String),
}

impl From<Vec<Report>> for Broken {
    fn from(reports: Vec<Report>) -> Self {
        Self::Text(reports)
    }
}

impl From<String> for Broken {
    fn from(message: String) -> Self {
        Self::Plain(message)
    }
}

#[derive(Serialize)]
struct Told {
    pass: bool,
    problems: Vec<Problem>,
}

impl Broken {
    pub(crate) fn shown(self) -> String {
        match self {
            Self::Text(reports) => shown(&reports),
            Self::Plain(message) => message,
        }
    }

    fn told(self, file: &str) -> Told {
        let problems = match self {
            Self::Text(reports) => crate::suggest::enrich_reports(&reports)
                .into_iter()
                .map(Problem::from)
                .collect(),
            Self::Plain(message) => vec![Problem {
                cause: Cause::Text,
                file: file.to_owned(),
                line: 1,
                at: String::new(),
                message: message.trim().to_owned(),
                fix: "check the path and the command".to_owned(),
            }],
        };
        Told {
            pass: false,
            problems,
        }
    }

    pub(crate) fn json(self, file: &str) -> Result<String, String> {
        let text = serde_json::to_string_pretty(&self.told(file));
        text.map(|text| format!("{text}\n"))
            .map_err(|err| format!("{err}\n"))
    }

    pub(crate) fn row(self, file: &str) -> Result<String, String> {
        let text = serde_json::to_string(&self.told(file));
        text.map(|text| format!("{text}\n"))
            .map_err(|err| format!("{err}\n"))
    }
}

pub(crate) fn file(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

pub(crate) fn load(path: &str) -> Result<Library, Vec<Report>> {
    let project = LoadedProject::load(Path::new(path), &[], &FsStore).map_err(|err| match err {
        crate::folder::project::ProjectError::Reports(reports) => reports,
        other => {
            let source = arc_syntax::Source::new(path, "");
            vec![Report::new(
                &source,
                arc_syntax::Span::default(),
                other.to_string(),
                "check the project manifest and lockfile",
            )]
        }
    })?;
    project.library(path)
}

pub(crate) fn library(path: &str) -> Result<Library, String> {
    load(path).map_err(|reports| shown(&reports))
}

pub(crate) fn build(path: &str, part: Option<&str>) -> Result<(Design, Vec<Body>), String> {
    build_with(path, part, &[])
}

pub(crate) fn build_with(
    path: &str,
    part: Option<&str>,
    swaps: &[(Spot, f64)],
) -> Result<(Design, Vec<Body>), String> {
    let project = LoadedProject::load(Path::new(path), &[], &FsStore)
        .map_err(crate::folder::project::ProjectError::shown)?;
    let (mut found, bodies) = project
        .solve(path, part, swaps, SolveMode::Full)
        .map_err(|reports| shown(&reports))?;
    crate::gap::follow::followed(&mut found)?;
    Ok((found, bodies))
}

pub(crate) fn whole(library: &Library, part: Option<&str>) -> Option<Design> {
    let (head, _) = part?.split_once('.')?;
    let (whole, _) = solve_library(library, Some(head), &[], SolveMode::Light).ok()?;
    Some(whole)
}

pub(crate) fn item(library: &Library, part: Option<&str>) -> Option<usize> {
    let (head, rest) = part?.split_once('.')?;
    let (whole, bodies) = raw_with(library, Some(head), &[]).ok()?;
    crate::show::render::item(&whole.root, &bodies, rest)
}

pub(crate) fn raw_with(
    library: &Library,
    part: Option<&str>,
    swaps: &[(Spot, f64)],
) -> Result<(Design, Vec<Body>), String> {
    solve_library(library, part, swaps, SolveMode::Full).map_err(|reports| shown(&reports))
}

pub(crate) fn finish(
    whole: Option<&Design>,
    item: Option<usize>,
    part: &mut Design,
    bodies: &[Body],
) -> Result<(), String> {
    if let Some(whole) = whole {
        arc_cad::handed(whole, part);
        arc_cad::numbered(whole, part, || item);
    }
    crate::gap::follow::followed(part)?;
    if !bodies.is_empty() {
        let asked = ["quantity", "mass"];
        if asked.iter().any(|name| arc_cad::place(part, name)) {
            let mass = crate::show::weigh::mass(part, bodies);
            let copies = whole.map(|whole| whole.root.copies(&part.root));
            arc_cad::tallied(part, copies, mass);
        }
    }
    Ok(())
}

pub(crate) fn inner(
    whole: &Design,
    rest: &str,
    item: Option<usize>,
) -> Result<Option<(Design, Vec<Body>)>, String> {
    let Some(mut part) = whole.part(rest) else {
        return Ok(None);
    };
    let solids =
        bodies(&part.root).map_err(|(message, fix)| format!("{message}\n    fix: {fix}\n"))?;
    finish(Some(whole), item, &mut part, &solids)?;
    Ok(Some((part, solids)))
}

pub(crate) fn sheet_with(
    path: &str,
    part: Option<&str>,
    params: Option<&str>,
) -> Result<(Design, Vec<Body>), String> {
    let library = library(path)?;
    let swaps = match params {
        Some(source) => crate::tune::params::load(&library, part, source)?,
        None => Vec::new(),
    };
    if let Some(found) = dotted(&library, part, &swaps)? {
        return Ok(found);
    }
    let (mut found, bodies) = raw_with(&library, part, &swaps)?;
    finish(None, None, &mut found, &bodies)?;
    Ok((found, bodies))
}

pub(crate) fn dotted(
    library: &Library,
    part: Option<&str>,
    swaps: &[(Spot, f64)],
) -> Result<Option<(Design, Vec<Body>)>, String> {
    let Some((head, rest)) = part.and_then(|part| part.split_once('.')) else {
        return Ok(None);
    };
    let (whole, all) = raw_with(library, Some(head), swaps)?;
    let item = crate::show::render::item(&whole.root, &all, rest);
    inner(&whole, rest, item)
}

pub(crate) fn moves(design: &Design) -> Vec<Moved> {
    library(&design.file).map_or_else(|_| Vec::new(), |library| moved(&library, design))
}
