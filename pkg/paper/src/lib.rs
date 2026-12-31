pub mod codec;
mod error;
pub mod flip;
mod form;
mod ink;
pub mod layout;
mod pages;
pub mod plain;
pub mod project;
#[cfg(test)]
mod safety_tests;

use arc_compiler::air::{AirPacket, SolvedPhase};
use arc_compiler::emit::BomLine;
use arc_kernel::mesh::{Broken, Skin, skin_of};
use arc_kernel::solid::Body;
use arc_machine::{Design, Machine, Node, Reader, machine};

pub use crate::codec::acadrust::AcadrustCodec;
pub use crate::codec::cadaver::CadaverCodec;
pub use crate::codec::{
    CadCodec, DRAWING_BACKEND_ENV, DrawingAudit, DrawingBackend, DrawingDiff, DrawingParity,
    Release, resolve_backend, select_codec,
};
pub use crate::codec::formats::{FORMATS, FlatSheet, Sheets, sheets};
pub use crate::error::PaperError;
pub use crate::ink::paper::Sheet;
pub use crate::layout::lint_2d::{
    Lint2dFinding, Lint2dKind, Lint2dPolicy, Lint2dReport, Lint2dSeverity,
};
pub use crate::layout::native_2d::{LineInk, NativeSheet2D};
pub use crate::layout::{lint_2d, native_2d, zoom};
pub use crate::project::facts::Known;
pub use crate::project::parts::{BevelToothHint, GearToothHint, SolidPart};

pub(crate) use crate::codec::print::TALL;
use crate::layout::check::verdict::verdict;
use crate::layout::zoom::ZoomRegion;
pub(crate) use crate::layout::rules::standard::place;
pub(crate) use crate::layout::sheet::compose;

const LIBRARY: [&str; 2] = ["std.paper.", "std.mcad.shape."];

fn beside(path: &str) -> bool {
    path.split_once('.')
        .is_some_and(|(_, names)| names.starts_with('{'))
}

#[must_use]
pub fn parts_list(machine: &Machine) -> Vec<BomLine> {
    crate::layout::table::block::parts(&machine.design.root, &machine.bodies)
}

#[must_use]
pub fn run_into(machine: &Machine) -> Vec<String> {
    project::parts::run_into(&machine.design, &machine.bodies)
}

#[must_use]
pub fn drawable(source: &str) -> bool {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("use "))
        .map(str::trim_start)
        .any(|path| LIBRARY.iter().any(|home| path.starts_with(home)) || beside(path))
}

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

fn warnings(design: &Design) -> Vec<String> {
    let text = |node: &Node| Some(node.fact("warning")?.text()?.to_owned());
    let mut said: Vec<String> = design.root.walk().filter_map(text).collect();
    said.retain(|text| !text.is_empty());
    said
}

fn held(design: &Design) -> Option<Design> {
    let has_sheet = |node: &Node| node.hint("cad", "sheet").is_some();
    if has_sheet(&design.root) {
        return None;
    }
    let mut held = design.root.nodes.iter().filter(|node| has_sheet(node));
    match (held.next(), held.next()) {
        (Some(only), None) => design.part(&only.name),
        _ => None,
    }
}

pub fn model(path: &str, read: Reader<'_>) -> Result<Model, PaperError> {
    drawn(machine(path, read, None)?)
}

pub fn model_with_solved_air(
    path: &str,
    read: Reader<'_>,
    solved: &AirPacket<SolvedPhase>,
) -> Result<Model, PaperError> {
    drawn(machine(path, read, Some(solved))?)
}

pub fn drawn(machine: Machine) -> Result<Model, PaperError> {
    let Machine {
        mut design,
        mut bodies,
        ..
    } = machine;
    form::papers(&mut design.root)?;
    if let Some(only) = held(&design) {
        design = only;
        bodies = design.bodies()?;
    }
    project::view::planes::settle(&mut design.root, &bodies).map_err(PaperError::Design)?;
    let warned = warnings(&design);
    Ok(Model {
        design,
        bodies,
        warned,
    })
}

impl Model {
    #[must_use]
    pub fn facts(&self) -> Vec<(String, Known)> {
        project::facts::all(&self.design.root)
    }

    #[must_use]
    pub fn poses(&self) -> Vec<(String, Vec<[f64; 9]>)> {
        project::facts::poses(&self.design.root)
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
        project::parts::solid_parts(&self.design.root, &self.bodies)
    }

    #[must_use]
    pub fn shared(&self) -> Vec<Vec<String>> {
        self.design.stated(&self.bodies)
    }

    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warned
    }

    pub fn pages(&self) -> Result<Vec<(String, Self)>, PaperError> {
        pages::pages(self)
    }

    #[must_use]
    pub fn draw(self) -> Drawing {
        let wants_mass = place(&self.design, "mass");
        let (tx, rx) = std::sync::mpsc::channel();
        let ((sheet, notes), clash) = std::thread::scope(|scope| {
            let bg = scope.spawn(|| {
                let skins = project::mass::skins_of(&self.bodies).ok();
                if wants_mass {
                    let mass = skins
                        .as_deref()
                        .and_then(|s| project::mass::total(&self.design, &self.bodies, s));
                    let _sent = tx.send(mass);
                }
                project::parts::run_into_with_skins(
                    &self.design,
                    &self.bodies,
                    skins.as_deref(),
                )
            });
            let cached_mass = std::cell::OnceCell::new();
            let fetch = || *cached_mass.get_or_init(|| rx.recv().ok().flatten());
            let fetch_ref: Option<&dyn Fn() -> Option<f64>> = wants_mass.then_some(&fetch);
            let drawn = compose(&self.design, &self.bodies, &Vec::new, fetch_ref);
            let clash = bg
                .join()
                .unwrap_or_else(|_| project::parts::run_into(&self.design, &self.bodies));
            (drawn, clash)
        });
        let shared = self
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
                .chain(shared)
                .chain(clash)
                .collect(),
        }
    }
}

impl Drawing {
    pub fn dxf(&self) -> Result<Vec<u8>, PaperError> {
        AcadrustCodec::new().encode(&self.sheet, Release::DXF)
    }

    pub fn cad(&self, release: Release, backend: DrawingBackend) -> Result<Vec<u8>, PaperError> {
        select_codec(backend)?.encode(&self.sheet, release)
    }

    #[must_use]
    pub fn lint_2d(&self, policy: &Lint2dPolicy) -> Lint2dReport {
        lint_2d::audit_sheet_2d(&self.sheet, policy)
    }

    #[must_use]
    pub fn faults(&self) -> Vec<String> {
        let lint = self.lint_2d(&Lint2dPolicy {
            check_leader_crossings: false,
            ..Lint2dPolicy::default()
        });
        let found = lint.findings.into_iter().map(|finding| finding.message);
        verdict(&self.sheet).into_iter().chain(found).collect()
    }

    #[must_use]
    pub fn region(&self, query: &str) -> Option<ZoomRegion> {
        zoom::part_region(&self.sheet, query)
    }

    pub fn pdf_with(&self, more: &[&Self]) -> Result<Vec<u8>, PaperError> {
        let sheets: Vec<&Sheet> = std::iter::once(self)
            .chain(more.iter().copied())
            .map(|drawing| &drawing.sheet)
            .collect();
        codec::print::pdf(&sheets).map_err(PaperError::Write)
    }

    pub fn png(&self) -> Result<Vec<u8>, PaperError> {
        AcadrustCodec::new().encode_png(&self.sheet)
    }

    #[must_use]
    pub fn svg(&self) -> String {
        AcadrustCodec::new().encode_svg(&self.sheet)
    }
}
