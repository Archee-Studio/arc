pub mod cadaver;
mod check;
mod emit;
pub mod engine;
mod error;
mod facts;
mod hatch;
mod ink;
mod layout;
pub mod lint_2d;
mod marks;
mod mass;
mod name;
pub mod native_2d;
mod part;
mod parts;
pub mod plain;
#[cfg(test)]
mod safety_tests;
mod root;
mod rules;
mod signs;
mod table;
mod view;
mod write;
pub mod zoom;

use arc_mesh::{Broken, Skin, skin_of};
use arc_paper_design::{Design, Library, Node, design as design_part};
use arc_paper_syntax::Report;
use arc_solid::Body;

pub use crate::cadaver::CadaverEngine;
use crate::emit::emit;
pub use crate::engine::{
    BuiltinCadEngine, DRAWING_BACKEND_ENV, DrawingAudit, DrawingBackend, DrawingDiff,
    DrawingEngine, DrawingFormat, DrawingParity, resolve_backend, select_drawing_engine,
};
pub use crate::error::PaperError;
pub use crate::facts::Known;
pub use crate::lint_2d::{
    Lint2dFinding, Lint2dKind, Lint2dPolicy, Lint2dReport, Lint2dSeverity,
};
pub use crate::native_2d::{LineInk, NativeSheet2D};
pub use crate::parts::{GearToothHint, SolidPart};
pub(crate) use crate::ink::paper::Sheet;
pub(crate) use crate::layout::sheet::{compose, tallied};
pub(crate) use crate::rules::standard::place;
pub(crate) use crate::write::outfile::dxf;
pub(crate) use crate::write::print::{TALL, pdf, png};
pub(crate) use crate::write::svg::svg;

const LIBRARY: [&str; 2] = ["std.paper.", "std.mcad.shape."];

fn beside(path: &str) -> bool {
    path.split_once('.')
        .is_some_and(|(_, names)| names.starts_with('{'))
}

#[must_use]
pub fn drawable(source: &str) -> bool {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("use "))
        .map(str::trim_start)
        .any(|path| LIBRARY.iter().any(|home| path.starts_with(home)) || beside(path))
}

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Debug)]
pub struct Drawing {
    sheet: Sheet,
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub struct Model {
    design: Design,
    bodies: Vec<Body>,
    warned: Vec<String>,
}

fn held_sheet(design: &Design) -> Option<String> {
    let has_sheet = |node: &Node| node.hint("cad", "sheet").is_some();
    if has_sheet(&design.root) {
        return None;
    }
    let mut held = design
        .root
        .walk()
        .filter(|node| node.path.matches('.').count() == 1 && has_sheet(node));
    match (held.next(), held.next()) {
        (Some(only), None) => Some(only.path.clone()),
        _ => None,
    }
}

fn warnings(design: &Design) -> Vec<String> {
    let text = |node: &Node| Some(node.fact("warning")?.text()?.to_owned());
    let mut said: Vec<String> = design.root.walk().filter_map(text).collect();
    said.retain(|text| !text.is_empty());
    said
}

fn told(reports: &[Report]) -> PaperError {
    let line = |report: &Report| format!("{}: {}", report.file, report.message);
    PaperError::Design(reports.iter().map(line).collect::<Vec<_>>().join("\n"))
}

pub fn model(path: &str, read: Reader<'_>) -> Result<Model, PaperError> {
    let part = root::evaluate(path, read)?;
    let text = emit(&part)?;
    let shelf = |file: &str| (file == emit::FILE).then(|| text.body.clone());
    let library = Library::load(emit::FILE, &shelf).map_err(|reports| told(&reports))?;
    let make = |held: Option<&str>| {
        let (mut design, bodies) = design_part(&library, held).map_err(|reports| told(&reports))?;
        emit::rename(&mut design.root, &text.kinds);
        Ok::<_, PaperError>((design, bodies))
    };
    let (design, bodies) = make(None)?;
    let warned = warnings(&design);
    let (design, bodies) = match held_sheet(&design) {
        Some(held) => make(Some(&held))?,
        None => (design, bodies),
    };
    if bodies.is_empty() {
        return Err(PaperError::Empty(path.to_owned()));
    }
    Ok(Model {
        design,
        bodies,
        warned,
    })
}

impl Model {
    #[must_use]
    pub fn facts(&self) -> Vec<(String, Known)> {
        facts::all(&self.design.root)
    }

    #[must_use]
    pub fn poses(&self) -> Vec<(String, Vec<[f64; 9]>)> {
        facts::poses(&self.design.root)
    }

    pub fn skins(&self) -> Result<Vec<(String, Skin)>, PaperError> {
        let made = self
            .bodies
            .iter()
            .map(|body| Ok((body.path.clone(), skin_of(body)?)));
        made.collect::<Result<_, Broken>>()
            .map_err(|err| PaperError::Write(format!("{err:?}")))
    }

    pub fn solid_parts(&self) -> Result<Vec<SolidPart>, PaperError> {
        parts::solid_parts(&self.design.root, &self.bodies)
    }

    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warned
    }

    #[must_use]
    pub fn draw(mut self) -> Drawing {
        mass::fill(&mut self.design, &self.bodies);
        let (sheet, notes) = compose(&self.design, &self.bodies, &Vec::new);
        let clash = self
            .design
            .overlaps
            .iter()
            .map(|(a, b)| format!("{a} and {b} take the same space"));
        Drawing {
            sheet,
            notes: self
                .warned
                .iter()
                .map(|text| format!("warning: {text}"))
                .chain(notes.into_iter().map(|note| note.0))
                .chain(clash)
                .collect(),
        }
    }
}

impl Drawing {
    pub fn dxf(&self) -> Result<Vec<u8>, PaperError> {
        dxf(&self.sheet).map_err(|err| PaperError::Write(err.to_string()))
    }

    pub fn dxf_with_engine(&self, backend: DrawingBackend) -> Result<Vec<u8>, PaperError> {
        let raw = self.dxf()?;
        match backend {
            DrawingBackend::Builtin => Ok(raw),
            DrawingBackend::Cadaver => {
                let engine = select_drawing_engine(DrawingBackend::Cadaver)?;
                engine.transcode_dxf_bytes(&raw, DrawingFormat::Dxf)
            }
            DrawingBackend::Auto => match DrawingBackend::from_env() {
                DrawingBackend::Cadaver => {
                    let engine = select_drawing_engine(DrawingBackend::Cadaver)?;
                    engine.transcode_dxf_bytes(&raw, DrawingFormat::Dxf)
                }
                DrawingBackend::Builtin | DrawingBackend::Auto => Ok(raw),
            },
        }
    }

    pub fn dwg(&self, format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        self.dwg_with_engine(format, DrawingBackend::Auto)
    }

    pub fn dwg_with_engine(
        &self,
        format: DrawingFormat,
        backend: DrawingBackend,
    ) -> Result<Vec<u8>, PaperError> {
        match resolve_backend(backend) {
            DrawingBackend::Builtin => {
                let version = format.dxf_version().ok_or_else(|| {
                    PaperError::Write(format!(
                        "format `{}` is not supported by builtin engine; use `--drawing-backend cadaver`",
                        format.as_cli_arg()
                    ))
                })?;
                crate::write::outfile::dwg(&self.sheet, version)
                    .map_err(PaperError::Write)
            }
            DrawingBackend::Cadaver => {
                let dxf_bytes = self.dxf()?;
                let engine = select_drawing_engine(DrawingBackend::Cadaver)?;
                engine.transcode_dxf_bytes(&dxf_bytes, format)
            }
            DrawingBackend::Auto => {
                let dxf_bytes = self.dxf()?;
                let engine = select_drawing_engine(DrawingBackend::Auto)?;
                engine.transcode_dxf_bytes(&dxf_bytes, format)
            }
        }
    }

    #[must_use]
    pub fn lint_2d(&self, policy: &Lint2dPolicy) -> Lint2dReport {
        lint_2d::audit_sheet_2d(&self.sheet, policy)
    }

    pub fn pdf(&self) -> Result<Vec<u8>, PaperError> {
        pdf(&self.sheet).map_err(|err| PaperError::Write(err.to_string()))
    }

    pub fn png(&self) -> Result<Vec<u8>, PaperError> {
        png(&self.sheet).map_err(|err| PaperError::Write(err.to_string()))
    }

    #[must_use]
    pub fn svg(&self) -> String {
        svg(&self.sheet)
    }
}
